//! 本地音乐库的扫描、检索、播放与播放列表导入导出。

use super::super::require_keyword;
use crate::{render, LocalCommand};
use anyhow::{anyhow, Result};
use music_player::play::{AudioPlayer, PlaybackState};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn open_local_library(index: Option<PathBuf>) -> Result<music_local::LocalLibrary> {
    let path = index
        .or_else(music_local::default_index_path)
        .ok_or_else(|| anyhow!("无法确定本地库索引路径（HOME/USERPROFILE 未设置）"))?;
    music_local::LocalLibrary::load(&path)
}

fn local_track_from_file(path: &Path) -> Result<music_local::LocalTrack> {
    let canonical = std::fs::canonicalize(path)
        .map_err(|error| anyhow!("音频文件不可读 {}: {error}", path.display()))?;
    let stamp = music_local::scan::file_stamp(&canonical)
        .map_err(|error| anyhow!("读取文件元数据失败: {error}"))?;
    let metadata =
        music_local::tag::read(&canonical).map_err(|error| anyhow!("读取音频标签失败: {error}"))?;
    Ok(music_local::LocalTrack::new(canonical, stamp, metadata))
}

fn render_local_tracks(tracks: &[&music_local::LocalTrack]) {
    if tracks.is_empty() {
        render::note("（没有匹配的本地曲目）");
        return;
    }
    for (index, track) in tracks.iter().enumerate() {
        let album = track
            .album()
            .map(|album| format!(" · {album}"))
            .unwrap_or_default();
        println!(
            "  {:>3}. {} - {}  [{}]{}",
            index + 1,
            track.display_artist(),
            track.title(),
            render::format_duration(track.duration_secs()),
            album
        );
        println!("       {}", track.path.display());
    }
}

pub async fn cmd_local(index: Option<PathBuf>, action: LocalCommand) -> Result<()> {
    match action {
        LocalCommand::Scan { paths } => {
            let mut library = open_local_library(index)?;
            render::header("本地库扫描");
            if let Some(path) = library.index_path() {
                render::note(&format!("索引: {}", path.display()));
            }

            let report = library.scan(&paths)?;
            library.save()?;

            render::note(&format!("发现 {} 个音频文件", report.scanned));
            render::note(&format!(
                "新增 {} / 更新 {} / 未变 {} / 移除 {}",
                report.added, report.updated, report.unchanged, report.removed
            ));
            for error in report.errors.iter().take(10) {
                render::warn(&format!("{}: {}", error.path.display(), error.message));
            }
            if report.errors.len() > 10 {
                render::warn(&format!(
                    "另有 {} 个文件解析失败，已使用文件名兜底",
                    report.errors.len() - 10
                ));
            }
            println!();
            Ok(())
        }

        LocalCommand::List { keyword, limit } => {
            let library = open_local_library(index)?;
            let tracks = library.search(keyword.as_deref().unwrap_or(""), limit);
            render::header("本地曲目");
            if let Some(path) = library.index_path() {
                render::note(&format!("索引: {}", path.display()));
            }
            render_local_tracks(&tracks);
            println!();
            Ok(())
        }

        LocalCommand::Search { keyword, limit } => {
            let keyword = require_keyword(&keyword)?;
            let library = open_local_library(index)?;
            let tracks = library.search(keyword, limit);
            render::header(&format!("本地搜索: {keyword}"));
            render_local_tracks(&tracks);
            println!();
            Ok(())
        }

        LocalCommand::Play { target, volume } => {
            let track = if Path::new(&target).is_file() {
                local_track_from_file(Path::new(&target))?
            } else {
                let library = open_local_library(index)?;
                let found = library.search(target.trim(), 20);
                found
                    .first()
                    .map(|track| (**track).clone())
                    .ok_or_else(|| anyhow!("本地库中没有找到: {target}"))?
            };

            render::header("本地播放");
            render::note(&format!(
                "{} - {}  [{}]",
                track.display_artist(),
                track.title(),
                render::format_duration(track.duration_secs())
            ));
            render::note(&format!("文件: {}", track.path.display()));
            render::note("按 Ctrl+C 停止播放");

            let player = AudioPlayer::new();
            player.set_volume(volume.clamp(0.0, 1.0));
            player.load_file(
                track.key(),
                track.path.clone(),
                Duration::from_secs(u64::from(track.duration_secs())),
            );

            let mut warned_simulated = false;
            loop {
                let snapshot = player.snapshot();
                if snapshot.simulated && !warned_simulated {
                    render::warn(
                        snapshot
                            .warning
                            .as_deref()
                            .unwrap_or("没有音频设备，使用降级时间轴"),
                    );
                    warned_simulated = true;
                }
                match snapshot.state {
                    PlaybackState::Error => {
                        return Err(anyhow!(
                            "播放失败: {}",
                            snapshot.error.unwrap_or_else(|| "未知错误".into())
                        ));
                    }
                    PlaybackState::Finished => {
                        render::note(&format!(
                            "播放结束: {}",
                            render::format_duration(snapshot.position.as_secs() as u32)
                        ));
                        println!();
                        return Ok(());
                    }
                    _ => std::thread::sleep(Duration::from_millis(100)),
                }
            }
        }

        LocalCommand::Import { file } => {
            let imported =
                music_local::import(&file).map_err(|error| anyhow!("导入播放列表失败: {error}"))?;
            let library = open_local_library(index)?;
            let resolved = music_local::resolve(&imported, &library);

            render::header("导入播放列表");
            render::note(&format!(
                "格式: {} · 记录 {} 条",
                imported.format.label(),
                imported.entries.len()
            ));
            for warning in imported.warnings.iter().take(10) {
                render::warn(warning);
            }
            render::note(&format!(
                "匹配 {} 条，未匹配 {} 条",
                resolved.tracks.len(),
                resolved.missing.len()
            ));
            for track in &resolved.tracks {
                println!("  ✓ {} - {}", track.display_artist(), track.title());
            }
            for entry in resolved.missing.iter().take(10) {
                let label = entry
                    .path
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .or_else(|| {
                        let title = entry.title.as_deref().unwrap_or("未知曲目");
                        entry
                            .artist
                            .as_deref()
                            .map(|artist| format!("{artist} - {title}"))
                            .or_else(|| Some(title.to_string()))
                    })
                    .unwrap_or_else(|| "未知记录".to_string());
                println!("  ✗ {label}");
            }
            if resolved.missing.len() > 10 {
                render::note(&format!("另有 {} 条未匹配", resolved.missing.len() - 10));
            }
            println!();
            Ok(())
        }

        LocalCommand::Export { file, query, limit } => {
            let library = open_local_library(index)?;
            let keyword = query
                .as_deref()
                .map(require_keyword)
                .transpose()?
                .unwrap_or("");
            let selected = library.search(keyword, limit);
            if selected.is_empty() {
                return Err(anyhow!("没有可导出的本地曲目"));
            }
            let tracks = selected
                .iter()
                .map(|track| track.track.clone())
                .collect::<Vec<_>>();
            let report = music_local::export(&file, &tracks)?;
            render::header("导出播放列表");
            render::note(&format!("文件: {}", file.display()));
            render::note(&format!("导出 {} 条", report.written));
            if report.skipped > 0 {
                render::warn(&format!("跳过 {} 条非本地曲目", report.skipped));
            }
            println!();
            Ok(())
        }

        LocalCommand::Status => {
            let library = open_local_library(index)?;
            render::header("本地库状态");
            if let Some(path) = library.index_path() {
                render::note(&format!("索引: {}", path.display()));
            }
            render::note(&format!("扫描根目录: {} 个", library.roots().len()));
            for root in library.roots() {
                println!("       {}", root.display());
            }
            render::note(&format!(
                "曲目: {} · 专辑: {} · 歌手: {}",
                library.len(),
                library.grouped_by_album().len(),
                library.grouped_by_artist().len()
            ));
            println!();
            Ok(())
        }
    }
}
