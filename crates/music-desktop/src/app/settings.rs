use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::{Context, Window};
use music_core::{Quality, Track};
use music_local::LocalTrack;
use music_store::config::Theme;

use crate::app::DesktopApp;
use crate::model::LoadStatus;
use crate::theme;

impl DesktopApp {
    pub fn scan_local(&mut self, cx: &mut Context<Self>) {
        let roots = if self.local.roots().is_empty() {
            let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
                self.state.local_view.message = Some("无法确定用户主目录".into());
                cx.notify();
                return;
            };
            vec![home.join("Music")]
        } else {
            self.local.roots().to_vec()
        };
        if roots.is_empty() {
            self.state.local_view.message = Some("没有可扫描目录".into());
            cx.notify();
            return;
        }
        self.state.local_view.status = LoadStatus::Loading;
        self.state.local_view.message = Some(format!(
            "正在扫描 {}",
            roots
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join("、")
        ));
        cx.notify();

        let mut library = self.local.clone();
        let scan_roots = roots.clone();
        let background = cx.background_spawn(async move {
            let result = library.scan(&scan_roots);
            (library, result)
        });
        let task = cx.spawn(async move |this, cx| {
            let (library, result) = background.await;
            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(report) => {
                        app.local = library;
                        let _ = app.local.save();
                        app.state.local_view.status = LoadStatus::Ready;
                        app.state.local_view.message = Some(format!(
                            "扫描 {} 个文件，新增 {}，更新 {}，未变 {}，移除 {}",
                            report.scanned,
                            report.added,
                            report.updated,
                            report.unchanged,
                            report.removed
                        ));
                    }
                    Err(error) => {
                        app.state.local_view.status = LoadStatus::Failed;
                        app.state.local_view.message = Some(format!("本地扫描失败: {error}"));
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    pub fn play_local_track(
        &mut self,
        local: LocalTrack,
        all: Arc<[LocalTrack]>,
        cx: &mut Context<Self>,
    ) {
        let tracks: Vec<Track> = all.iter().map(|item| item.track.clone()).collect();
        self.rebuild_queue(tracks.clone(), &local.track);
        self.start_track(local.track, tracks, cx);
    }

    pub fn set_quality(&mut self, quality: Quality, cx: &mut Context<Self>) {
        if self.config.default_quality != quality {
            self.config.default_quality = quality;
            self.persist_config(cx);
        } else {
            cx.notify();
        }
    }

    pub fn set_theme(&mut self, theme: Theme, window: &mut Window, cx: &mut Context<Self>) {
        if self.config.theme == theme {
            self.apply_theme(window, cx);
            return;
        }
        self.config.theme = theme;
        self.apply_theme(window, cx);
        self.persist_config(cx);
    }

    pub fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = if self.state.effective_light {
            Theme::Dark
        } else {
            Theme::Light
        };
        self.set_theme(next, window, cx);
    }

    fn apply_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let light = resolve_theme_light(self.config.theme, window);
        self.state.effective_light = light;
        theme::set_light_mode(light);
        gpui_kit::component::Theme::change(
            if light {
                gpui_kit::component::ThemeMode::Light
            } else {
                gpui_kit::component::ThemeMode::Dark
            },
            None,
            cx,
        );
        cx.notify();
    }

    pub fn set_cache_limit(&mut self, limit_mb: u64, cx: &mut Context<Self>) {
        if self.config.cache_limit_mb != limit_mb {
            self.config.cache_limit_mb = limit_mb;
            self.persist_config(cx);
        } else {
            cx.notify();
        }
    }

    /// 弹出系统目录选择器，修改缓存位置。
    ///
    /// 已缓存的封面与音频会搬到新目录；选择器取消或失败时保持原样。
    pub fn choose_cache_dir(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择缓存目录".into()),
        });
        let task = cx.spawn(async move |this, cx| {
            // oneshot 接收端是轻量 future：放到后台线程轮询，不阻塞 UI。
            let picked = cx
                .background_executor()
                .spawn(async move { futures::executor::block_on(receiver) })
                .await;
            let _ = this.update(cx, |app, cx| match picked {
                Ok(Ok(Some(paths))) => {
                    let Some(path) = paths.into_iter().next() else {
                        return;
                    };
                    let path = path.display().to_string();
                    if app.config.cache_dir.as_deref() == Some(path.as_str()) {
                        return;
                    }
                    let previous = app.cache_root();
                    app.config.cache_dir = Some(path.clone());
                    let next = app.cache_root();
                    app.migrate_cache(&previous, &next);
                    app.persist_config(cx);
                    app.state.notice = Some(format!("缓存目录已改为 {path}，下次启动生效"));
                }
                Ok(Ok(None)) => {}
                Ok(Err(error)) => {
                    app.state.notice = Some(format!("选择缓存目录失败: {error}"));
                }
                Err(_) => {}
            });
        });
        self.tasks.push(task);
    }

    /// 恢复默认缓存位置（配置目录下）。
    pub fn reset_cache_dir(&mut self, cx: &mut Context<Self>) {
        if self.config.cache_dir.is_none() {
            return;
        }
        let previous = self.cache_root();
        self.config.cache_dir = None;
        let next = self.cache_root();
        self.migrate_cache(&previous, &next);
        self.persist_config(cx);
        self.state.notice = Some(format!("缓存目录已恢复默认：{}", next.display()));
    }

    /// 生效中的缓存根目录：用户设置优先，否则用配置目录下的默认位置。
    pub fn cache_root(&self) -> PathBuf {
        self.config
            .cache_dir
            .as_deref()
            .map(str::trim)
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .or_else(|| music_store::config::config_dir().map(|dir| dir.join("cache")))
            .unwrap_or_else(|| std::env::temp_dir().join("samewave-cache"))
    }

    /// 把封面与音频缓存从旧目录搬到新目录；同目录或失败时静默跳过。
    fn migrate_cache(&self, from: &Path, to: &Path) {
        if from == to {
            return;
        }
        for name in ["cover-cache", "audio-cache"] {
            let _ = std::fs::create_dir_all(to.join(name));
            move_dir_entries(&from.join(name), &to.join(name));
        }
    }
}

/// 逐个移动目录条目；目标已存在同名文件时跳过，跨磁盘失败也跳过。
fn move_dir_entries(from: &Path, to: &Path) {
    let Ok(entries) = std::fs::read_dir(from) else {
        return;
    };
    for entry in entries.flatten() {
        let target = to.join(entry.file_name());
        if target.exists() {
            continue;
        }
        let _ = std::fs::rename(entry.path(), target);
    }
}

#[cfg(test)]
mod cache_tests {
    use super::move_dir_entries;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("samewave-migrate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn move_dir_entries_moves_files_and_keeps_existing_targets() {
        let root = temp_dir("entries");
        let from = root.join("old");
        let to = root.join("new");
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(from.join("a.audio"), b"a").unwrap();
        std::fs::write(from.join("b.audio"), b"b").unwrap();
        // 目标已有同名文件时保留目标、不覆盖。
        std::fs::write(to.join("b.audio"), b"keep").unwrap();

        move_dir_entries(&from, &to);

        assert_eq!(std::fs::read(to.join("a.audio")).unwrap(), b"a");
        assert_eq!(std::fs::read(to.join("b.audio")).unwrap(), b"keep");
        assert!(!from.join("a.audio").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn move_dir_entries_ignores_missing_source() {
        let root = temp_dir("missing");
        // 源目录不存在时不 panic。
        move_dir_entries(&root.join("nope"), &root.join("target"));
        let _ = std::fs::remove_dir_all(root);
    }
}

pub(super) fn resolve_theme_light(theme: Theme, window: &Window) -> bool {
    match theme {
        Theme::Light => true,
        Theme::Dark => false,
        Theme::System => matches!(
            window.appearance(),
            gpui_kit::WindowAppearance::Light | gpui_kit::WindowAppearance::VibrantLight
        ),
    }
}
