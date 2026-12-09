use std::sync::Arc;

use gpui_kit::{Context, Window};
use music_core::PlatformId;

use crate::app::DesktopApp;
use crate::model::{Page, PlaylistEditor, PlaylistEditorMode};

impl DesktopApp {
    pub fn open_edit_playlist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(summary) = self.state.playlist_view.summary.clone() else {
            return;
        };
        let detail = self.state.playlist_view.detail.clone();
        let desc = detail
            .as_ref()
            .and_then(|detail| detail.description.clone())
            .unwrap_or_default();
        let tags = detail
            .as_ref()
            .map(|detail| detail.tags.join(", "))
            .unwrap_or_default();
        self.state.playlist_editor = Some(PlaylistEditor {
            mode: PlaylistEditorMode::Edit,
            platform: summary.source,
            playlist_id: Some(summary.playlist_id.clone()),
            playlist_title: summary.title.clone(),
            private: detail.as_ref().is_some_and(|detail| detail.is_private),
            subscribed: detail.as_ref().is_some_and(|detail| detail.subscribed),
            busy: false,
            error: None,
        });
        self.playlist_name_input
            .update(cx, |state, cx| state.set_value(summary.title, window, cx));
        self.playlist_tags_input
            .update(cx, |state, cx| state.set_value(tags, window, cx));
        self.playlist_desc_input
            .update(cx, |state, cx| state.set_value(desc, window, cx));
        cx.notify();
    }

    pub fn open_delete_playlist(&mut self, cx: &mut Context<Self>) {
        let Some(summary) = self.state.playlist_view.summary.clone() else {
            return;
        };
        self.state.playlist_editor = Some(PlaylistEditor {
            mode: PlaylistEditorMode::Delete,
            platform: summary.source,
            playlist_id: Some(summary.playlist_id.clone()),
            playlist_title: summary.title,
            private: false,
            subscribed: false,
            busy: false,
            error: None,
        });
        cx.notify();
    }

    pub fn close_playlist_editor(&mut self, cx: &mut Context<Self>) {
        if self
            .state
            .playlist_editor
            .as_ref()
            .is_some_and(|editor| editor.busy)
        {
            return;
        }
        self.state.playlist_editor = None;
        cx.notify();
    }

    pub fn save_playlist_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut editor) = self.state.playlist_editor.clone() else {
            return;
        };
        if editor.busy {
            return;
        }
        let name = self.playlist_name_input.read(cx).value().to_string();
        let desc = self.playlist_desc_input.read(cx).value().to_string();
        let tags = self
            .playlist_tags_input
            .read(cx)
            .value()
            .split(['，', ','])
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();
        if matches!(
            editor.mode,
            PlaylistEditorMode::Create | PlaylistEditorMode::Edit
        ) && name.trim().is_empty()
        {
            editor.error = Some("歌单名称不能为空".into());
            self.state.playlist_editor = Some(editor);
            cx.notify();
            return;
        }
        let Some(platform) = self.platforms.get(&editor.platform) else {
            editor.error = Some("歌单所属平台适配器缺失".into());
            self.state.playlist_editor = Some(editor);
            cx.notify();
            return;
        };
        if !platform.capabilities().playlist_write {
            editor.error = Some(format!(
                "{} 当前没有歌单写入能力",
                editor.platform.display_name()
            ));
            self.state.playlist_editor = Some(editor);
            cx.notify();
            return;
        }
        editor.busy = true;
        editor.error = None;
        self.state.playlist_editor = Some(editor.clone());
        cx.notify();

        let platforms = Arc::clone(&self.platforms);
        let mode = editor.mode;
        let platform_id = editor.platform;
        let playlist_id = editor.playlist_id.clone();
        let playlist_title = editor.playlist_title.clone();
        let private = editor.private;
        let subscribed = editor.subscribed;
        let detail_subscribed = self
            .state
            .playlist_view
            .detail
            .as_ref()
            .is_some_and(|detail| detail.subscribed);
        let handle = self.spawn_network(async move {
            let Some(platform) = platforms.get(&platform_id) else {
                return Err("歌单所属平台适配器缺失".to_string());
            };
            match mode {
                PlaylistEditorMode::Create => platform
                    .create_playlist(name.trim(), private)
                    .await
                    .map(|_| ())
                    .map_err(|error| error.to_string()),
                PlaylistEditorMode::Edit => {
                    let Some(id) = playlist_id else {
                        return Err("缺少歌单 id".into());
                    };
                    if name.trim() != playlist_title {
                        platform
                            .rename_playlist(&id, name.trim())
                            .await
                            .map_err(|error| error.to_string())?;
                    }
                    platform
                        .set_playlist_desc(&id, desc.trim())
                        .await
                        .map_err(|error| error.to_string())?;
                    platform
                        .set_playlist_tags(&id, &tags)
                        .await
                        .map_err(|error| error.to_string())?;
                    if subscribed != detail_subscribed {
                        platform
                            .set_playlist_subscribed(&id, subscribed)
                            .await
                            .map_err(|error| error.to_string())?;
                    }
                    Ok(())
                }
                PlaylistEditorMode::Delete => {
                    let Some(id) = playlist_id else {
                        return Err("缺少歌单 id".into());
                    };
                    platform
                        .remove_playlist(&id)
                        .await
                        .map_err(|error| error.to_string())
                }
            }
        });
        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("歌单写入任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                if let Some(editor) = app.state.playlist_editor.as_mut() {
                    editor.busy = false;
                    if let Err(error) = &result {
                        editor.error = Some(error.clone());
                    }
                }
                match result {
                    Ok(()) => {
                        app.state.playlist_editor = None;
                        app.state.notice = Some(match mode {
                            PlaylistEditorMode::Create => "歌单已创建".into(),
                            PlaylistEditorMode::Edit => "歌单信息已更新".into(),
                            PlaylistEditorMode::Delete => "歌单已删除".into(),
                        });
                        app.refresh_library(cx);
                        if mode == PlaylistEditorMode::Delete {
                            app.navigate(Page::Library);
                        } else if mode == PlaylistEditorMode::Edit {
                            if let Some(summary) = app.state.playlist_view.summary.clone() {
                                app.load_playlist(summary, cx);
                            }
                        }
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
        let _ = window;
    }

    pub fn toggle_playlist_editor_private(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.state.playlist_editor.as_mut() {
            editor.private = !editor.private;
            cx.notify();
        }
    }

    pub fn toggle_playlist_editor_subscribed(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.state.playlist_editor.as_mut() {
            editor.subscribed = !editor.subscribed;
            cx.notify();
        }
    }

    pub fn set_playlist_editor_platform(&mut self, platform: PlatformId, cx: &mut Context<Self>) {
        if let Some(editor) = self.state.playlist_editor.as_mut() {
            editor.platform = platform;
            editor.error = None;
            cx.notify();
        }
    }
}
