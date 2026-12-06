//! 歌单迁移命令：读取源歌单、逐首匹配目标平台，按需写入新歌单。
//!
//! 默认 `dry_run = true`。只有显式 `--execute` 才会调用目标平台的写接口。

use super::super::{parse_platform, platforms_for};
use crate::render;
use anyhow::{anyhow, Result};
use music_service::migrate::{
    migrate_playlist, MigrationItemStatus, MigrationOptions, MigrationReport,
};

#[allow(clippy::too_many_arguments)]
pub async fn cmd_migrate(
    source_platform: &str,
    source_playlist_id: &str,
    target_platform: &str,
    name: Option<&str>,
    execute: bool,
    private: bool,
    search_limit: usize,
    batch_size: usize,
    kugou_live: bool,
) -> Result<()> {
    let source = parse_platform(source_platform)?;
    let target = parse_platform(target_platform)?;
    let source_playlist_id = source_playlist_id.trim();
    if source_playlist_id.is_empty() {
        return Err(anyhow!("源歌单 ID 不能为空"));
    }
    if search_limit == 0 {
        return Err(anyhow!("--search-limit 必须大于 0"));
    }
    if batch_size == 0 {
        return Err(anyhow!("--batch-size 必须大于 0"));
    }

    let platforms = platforms_for(kugou_live)?;
    let mut options = MigrationOptions::new(target);
    options.playlist_name = name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string);
    options.private = private;
    options.dry_run = !execute;
    options.search_limit = search_limit;
    options.write_batch_size = batch_size;

    render::header(&format!(
        "歌单迁移: {} → {}",
        source.display_name(),
        target.display_name()
    ));
    if !execute {
        render::note("dry-run：只匹配并输出报告，不会创建歌单或写入曲目。");
    }

    let report = migrate_playlist(&platforms, source, source_playlist_id, &options)
        .await
        .map_err(|error| anyhow!("迁移失败: {error}"))?;
    render_report(&report);
    Ok(())
}

fn render_report(report: &MigrationReport) {
    println!(
        "  源歌单: {}  id={}  共 {} 首",
        report.source_playlist.title,
        report.source_playlist.playlist_id,
        report.items.len()
    );
    println!("  目标平台: {}", report.target_platform.display_name());
    println!(
        "  匹配结果: 可写入 {} / 低置信 {} / 缺失 {} / 搜索失败 {}",
        report.matched(),
        report.low_confidence(),
        report.missing(),
        report.failed()
    );
    println!();

    for (index, item) in report.items.iter().enumerate() {
        let status = match item.status {
            MigrationItemStatus::Matched => "可写入",
            MigrationItemStatus::LowConfidence => "低置信",
            MigrationItemStatus::Missing => "缺失",
            MigrationItemStatus::SearchFailed => "失败",
        };
        println!(
            "  {:>3}. [{}] {} - {}",
            index + 1,
            status,
            item.source.title,
            item.source.artist_names()
        );
        if let Some(candidate) = &item.candidate {
            let score = item
                .score
                .map(|score| score.0.to_string())
                .unwrap_or_else(|| "-".into());
            println!(
                "       -> {} - {}  (分数 {score})",
                candidate.title,
                candidate.artist_names()
            );
        }
        if let Some(error) = &item.error {
            println!("       -> 搜索失败: {error}");
        }
    }
    println!();

    if report.dry_run {
        render::note("未写入。确认匹配结果后加 --execute 再执行一次。");
    } else if let Some(playlist) = &report.target_playlist {
        println!(
            "  已创建目标歌单: {}  id={}  写入 {} 首",
            playlist.title, playlist.playlist_id, report.added_tracks
        );
    } else {
        render::note("没有创建歌单（见下方提示）。");
    }

    for warning in &report.warnings {
        render::warn(warning);
    }
    println!();
}
