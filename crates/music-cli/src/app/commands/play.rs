//! 搜索、探测、自动换源与单曲取流。

use super::super::{
    ensure_platform_enabled, parse_platform, parse_quality, platform_order, platforms_for,
    require_keyword, search_all, Platforms,
};
use crate::render;
use anyhow::{anyhow, Result};
use music_core::{Availability, SearchCategory, SearchHit, SearchQuery, Track};
use music_matcher as matcher;

pub async fn cmd_play(
    keyword: &str,
    quality: &str,
    only: Option<&str>,
    from: Option<&str>,
    kugou_live: bool,
) -> Result<()> {
    let keyword = require_keyword(keyword)?;
    let quality = parse_quality(quality)?;
    let only = only.map(parse_platform).transpose()?;
    let preferred = from.map(parse_platform).transpose()?;
    let order = platform_order(only, preferred)?;

    let platforms = platforms_for(kugou_live)?;
    if let Some(id) = only {
        ensure_platform_enabled(&platforms, id)?;
    }
    if let Some(id) = preferred {
        ensure_platform_enabled(&platforms, id)?;
    }
    let song_query = SearchQuery::new(keyword, SearchCategory::Song, 5);

    render::header(&format!("播放: {keyword}  (音质 {quality})"));
    if let Some(only) = only {
        render::note(&format!("仅搜索: {}", only.display_name()));
    }

    // 1) 按「单曲」分类并发搜索
    let results = search_all(&platforms, &order, &song_query).await;
    let mut pool: Vec<Track> = Vec::new();
    let mut primary: Option<Track> = None;

    for (id, r) in &results {
        match r {
            Ok(hits) if !hits.is_empty() => {
                let tracks: Vec<Track> = hits
                    .iter()
                    .filter_map(|h| match h {
                        SearchHit::Track(t) => Some(t.clone()),
                        _ => None,
                    })
                    .collect();
                if primary.is_none() {
                    primary = tracks.first().cloned();
                }
                pool.extend(tracks);
            }
            Ok(_) => render::note(&format!("{} 无结果", id.display_name())),
            Err(e) => {
                if only.is_some() || preferred == Some(*id) {
                    return Err(anyhow!("{} 搜索失败: {e}", id.display_name()));
                }
                render::warn(&format!("{} 搜索失败: {e}", id.display_name()));
            }
        }
    }

    let target = primary.ok_or_else(|| match only {
        Some(only) => anyhow!("{} 未搜到: {keyword}", only.display_name()),
        None => anyhow!("三平台均未搜到: {keyword}"),
    })?;

    println!();
    println!(
        "  目标曲目: {} - {}  [{}]",
        target.title,
        target.artist_names(),
        render::format_duration(target.duration_secs)
    );
    println!("  所属平台: {}", target.source.display_name());

    // 2) 探测版权
    println!();
    render::note("探测版权...");

    let target_avail = probe(&platforms, &target).await;
    render::availability_line(
        target.source,
        &target.title,
        &target.artist_names(),
        &target_avail,
    );

    let mut picker = PlaybackPicker::default();
    picker.offer(target.clone(), target_avail.clone());
    if let Availability::Preview { seconds } = target_avail {
        render::note(&format!("目标源仅 {seconds}s 试听，继续查找完整版本"));
    }

    // 3) 不可用则换源
    if picker.full.is_none() {
        render::note("该源不可用，开始换源...");

        let mut scored: Vec<(Track, matcher::MatchScore)> = pool
            .iter()
            .filter(|t| t.source != target.source)
            .filter_map(|c| matcher::compare(&target, c).map(|s| (c.clone(), s)))
            .filter(|(_, s)| s.is_accept())
            .collect();
        scored.sort_by(|a, b| b.1.cmp(&a.1));

        if scored.is_empty() {
            render::warn("未找到可换源的同一首歌");
        }

        for (cand, score) in scored {
            render::note(&matcher::describe_switch(target.source, cand.source, score));
            let avail = probe(&platforms, &cand).await;
            render::availability_line(cand.source, &cand.title, &cand.artist_names(), &avail);

            let preview_secs = match &avail {
                Availability::Preview { seconds } => Some(*seconds),
                _ => None,
            };
            let full = picker.offer(cand, avail);
            if let Some(seconds) = preview_secs {
                render::note(&format!("  仅 {seconds}s 试听，继续查找完整版本"));
            }
            if full {
                break;
            }
        }
    }

    // 4) 取流
    println!();
    let (track, availability, is_preview) = picker
        .finish()
        .ok_or_else(|| anyhow!("没有任何平台能播放这首歌"))?;
    if is_preview {
        render::note(&format!(
            "没有完整可播源，回退到{}",
            availability.describe()
        ));
    }

    let p = platforms
        .get(&track.source)
        .ok_or_else(|| anyhow!("平台适配器缺失"))?;

    match p.play_url(&track, quality).await {
        Ok(url) => {
            render::note(&format!("已从 {} 取流成功", track.source.display_name()));
            if url.quality != quality {
                render::warn(&format!(
                    "请求音质 {quality}，平台实际返回 {}（已按返回值标注）",
                    url.quality
                ));
            }
            println!();
            println!("  {}", url.url);
            println!();
            if let Some(secs) = url.expires_in {
                render::note(&format!("直链有效期约 {secs}s，不可缓存复用"));
            }
            render::note("CLI 阶段仅输出直链；音频播放交由后续 GUI 播放内核。");
            println!();
            Ok(())
        }
        Err(e) => Err(anyhow!(e.to_string())),
    }
}

async fn probe(platforms: &Platforms, track: &Track) -> Availability {
    match platforms.get(&track.source) {
        Some(p) => p
            .probe(track)
            .await
            .unwrap_or_else(|e| Availability::Unavailable {
                reason: e.to_string(),
            }),
        None => Availability::Unavailable {
            reason: "适配器缺失".into(),
        },
    }
}

#[derive(Default)]
pub(crate) struct PlaybackPicker {
    full: Option<(Track, Availability)>,
    preview: Option<(Track, Availability)>,
}

impl PlaybackPicker {
    /// 完整可播优先；没有完整源时保留第一个试听候选。
    pub(crate) fn offer(&mut self, track: Track, availability: Availability) -> bool {
        if availability.is_playable() {
            self.full = Some((track, availability));
            true
        } else {
            if matches!(availability, Availability::Preview { .. }) && self.preview.is_none() {
                self.preview = Some((track, availability));
            }
            false
        }
    }

    pub(crate) fn finish(self) -> Option<(Track, Availability, bool)> {
        self.full
            .map(|(track, availability)| (track, availability, false))
            .or_else(|| {
                self.preview
                    .map(|(track, availability)| (track, availability, true))
            })
    }
}
