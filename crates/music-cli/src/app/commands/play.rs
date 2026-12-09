//! 搜索、探测、自动换源与单曲取流。

use super::super::{
    ensure_platform_enabled, parse_platform, parse_quality, platform_order, platforms_for,
    require_keyword,
};
use crate::render;
use anyhow::{anyhow, Result};
use music_core::{Availability, SearchCategory, SearchHit, SearchQuery, Track};
use music_service::matcher;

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
    let results = music_service::aggregate::search_all(&platforms, &order, &song_query).await;
    let mut pool: Vec<Track> = Vec::new();

    for result in &results {
        let id = result.platform;
        match &result.result {
            Ok(hits) if !hits.is_empty() => {
                let tracks: Vec<Track> = hits
                    .iter()
                    .filter_map(|h| match h {
                        SearchHit::Track(t) => Some(t.clone()),
                        _ => None,
                    })
                    .collect();
                pool.extend(tracks);
            }
            Ok(_) => render::note(&format!("{} 无结果", id.display_name())),
            Err(e) => {
                if only.is_some() || preferred == Some(id) {
                    return Err(anyhow!("{} 搜索失败: {e}", id.display_name()));
                }
                render::warn(&format!("{} 搜索失败: {e}", id.display_name()));
            }
        }
    }

    let target = select_primary_track(keyword, &pool).ok_or_else(|| match only {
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

    let resolution =
        match music_service::switch::resolve_playable(&platforms, &target, &pool, quality).await {
            Ok(resolution) => resolution,
            Err(error) => {
                render::warn(&error.to_string());
                // 换源解析在失败时不会返回探测记录，这里只补探目标源，保留
                // “需账号/会员、设备验证”等真实原因，避免只报笼统的无源错误。
                if let Some(platform) = platforms.get(&target.source) {
                    match platform.probe(&target).await {
                        Ok(availability) => render::availability_line(
                            target.source,
                            &target.title,
                            &target.artist_names(),
                            &availability,
                        ),
                        Err(probe_error) => render::warn(&format!(
                            "{} 探测失败: {probe_error}",
                            target.source.display_name()
                        )),
                    }
                }
                render::note("可检查登录/会员状态或运行设备注册；不会绕过平台验证。");
                return Err(anyhow!(error.to_string()));
            }
        };
    let target_avail = &resolution.target_availability;
    render::availability_line(
        target.source,
        &target.title,
        &target.artist_names(),
        target_avail,
    );

    if let Availability::Preview { seconds } = target_avail {
        render::note(&format!("目标源仅 {seconds}s 试听，继续查找完整版本"));
    }

    // 3) 换源过程
    if resolution.switched_from.is_some() || !target_avail.is_playable() {
        render::note(if target_avail.is_playable() {
            "目标源音质不足，按音质优先换源..."
        } else {
            "该源不可用，开始换源..."
        });
        let attempts: Vec<_> = resolution
            .probes
            .iter()
            .skip(1)
            .filter_map(|probe| probe.score.map(|score| (probe, score)))
            .collect();
        if attempts.is_empty() {
            render::warn("未找到可换源的同一首歌");
        }
        for (probe, score) in attempts {
            render::note(&matcher::describe_switch(
                target.source,
                probe.track.source,
                score,
            ));
            match &probe.result {
                Ok(availability) => render::availability_line(
                    probe.track.source,
                    &probe.track.title,
                    &probe.track.artist_names(),
                    availability,
                ),
                Err(error) => render::warn(&format!(
                    "{} 探测失败: {error}",
                    probe.track.source.display_name()
                )),
            }
            if let Ok(Availability::Preview { seconds }) = &probe.result {
                render::note(&format!("  仅 {seconds}s 试听，继续查找完整版本"));
            }
        }
    }

    // 4) 取流结果
    println!();
    if resolution.is_preview() {
        render::note(&format!(
            "没有完整可播源，回退到{}",
            resolution.availability.describe()
        ));
    }
    let track = &resolution.track;
    let url = &resolution.play_url;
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

/// 从跨平台搜索结果中选出最像用户所点歌曲的主结果。
///
/// 统一模型没有热度字段，因此只使用可验证信号：标题精确度、查询里的歌手、
/// 翻唱/Live/Remix 等版本词、专辑与时长完整度。同分时保留搜索顺序。
fn select_primary_track(keyword: &str, tracks: &[Track]) -> Option<Track> {
    let mut seen_by_source = std::collections::HashMap::new();
    let ranks = tracks
        .iter()
        .map(|track| {
            let rank = seen_by_source.entry(track.source).or_insert(0usize);
            let current = *rank;
            *rank += 1;
            current
        })
        .collect::<Vec<_>>();
    let mut best: Option<(&Track, i64)> = None;
    for (index, track) in tracks.iter().enumerate() {
        let consensus = tracks
            .iter()
            .filter(|other| same_identity(track, other))
            .map(|other| other.source)
            .collect::<std::collections::HashSet<_>>()
            .len();
        let mut score = relevance_score(keyword, track);
        if consensus > 1 {
            score += (consensus as i64 - 1) * 25;
        }
        if ranks[index] == 0 {
            score += 15;
        }
        if best.map_or(true, |(_, best_score)| score > best_score) {
            best = Some((track, score));
        }
    }
    best.map(|(track, _)| track.clone())
}

fn same_identity(left: &Track, right: &Track) -> bool {
    matcher::normalize(&left.title) == matcher::normalize(&right.title)
        && matcher::artist_tokens(&left.artist_names())
            == matcher::artist_tokens(&right.artist_names())
}

fn relevance_score(keyword: &str, track: &Track) -> i64 {
    const VERSION_MARKERS: &[&str] = &[
        "翻唱",
        "cover",
        "原唱",
        "live",
        "现场",
        "dj",
        "remix",
        "伴奏",
        "纯音乐",
        "instrumental",
        "降调",
        "升调",
        "女声",
        "男声",
        "钢琴",
        "吉他",
        "合唱",
        "片段",
        "铃声",
        "demo",
        "09x",
        "08x",
    ];

    let query = matcher::normalize(keyword);
    if query.is_empty() {
        return 0;
    }
    let title = matcher::normalize(&track.title);
    let query_tokens = keyword
        .split(|ch: char| ch.is_whitespace() || "-_/、,，;；".contains(ch))
        .map(matcher::normalize)
        .filter(|token| !token.is_empty())
        .collect::<Vec<_>>();

    let mut score = 0i64;
    if query == title || query_tokens.iter().any(|token| token == &title) {
        score += 50;
    } else if query.chars().count() >= 2 && (title.contains(&query) || query.contains(&title)) {
        score += 20;
    } else if query_tokens
        .iter()
        .any(|token| token.chars().count() >= 2 && title.contains(token))
    {
        score += 10;
    }

    for artist in &track.artists {
        let artist = matcher::normalize(&artist.name);
        if artist.is_empty() {
            continue;
        }
        let artist_in_query = query_tokens.iter().any(|token| {
            token == &artist || (artist.chars().count() >= 2 && token.contains(artist.as_str()))
        }) || (artist.chars().count() >= 2
            && query.contains(artist.as_str()));
        if artist_in_query {
            score += 30;
            break;
        }
    }

    let version_text = matcher::normalize(&format!("{} {}", track.title, track.artist_names()));
    let version_hits = VERSION_MARKERS
        .iter()
        .filter(|marker| version_text.contains(*marker))
        .count();
    score -= (version_hits as i64) * 35;

    if track.album.is_some() {
        score += 2;
    }
    if track.duration_secs > 0 {
        score += 2;
    }
    if track.cover_url.is_some() {
        score += 1;
    }
    score
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_core::{Artist, PlatformId};

    fn track(source: PlatformId, id: &str, title: &str, artist: &str, duration_secs: u32) -> Track {
        Track {
            source,
            source_id: id.into(),
            title: title.into(),
            artists: vec![Artist::new(artist)],
            album: Some("叶惠美".into()),
            album_id: None,
            duration_secs,
            cover_url: None,
            credits: Default::default(),
        }
    }

    #[test]
    fn primary_prefers_exact_title_over_cover_marker() {
        let covers = [
            track(
                PlatformId::Netease,
                "ne-cover",
                "晴天 (原唱 周杰伦)",
                "RyaVocal",
                270,
            ),
            track(PlatformId::Kugou, "kg-original", "晴天", "周杰伦", 269),
        ];
        let chosen = select_primary_track("晴天", &covers).expect("应选中一首");
        assert_eq!(chosen.source_id, "kg-original");
    }

    #[test]
    fn primary_uses_artist_from_query() {
        let tracks = [
            track(PlatformId::Netease, "ne-cover", "晴天", "翻唱歌手", 269),
            track(PlatformId::QQ, "qq-original", "晴天", "周杰伦", 269),
        ];
        let chosen = select_primary_track("晴天 周杰伦", &tracks).expect("应选中一首");
        assert_eq!(chosen.source_id, "qq-original");
    }

    #[test]
    fn primary_keeps_search_order_on_same_score() {
        let tracks = [
            track(PlatformId::Netease, "ne-1", "晴天", "周杰伦", 269),
            track(PlatformId::Kugou, "kg-1", "晴天", "周杰伦", 269),
        ];
        let chosen = select_primary_track("晴天", &tracks).expect("应选中一首");
        assert_eq!(chosen.source_id, "ne-1");
    }

    #[test]
    fn primary_prefers_track_shared_by_multiple_platforms() {
        let tracks = [
            track(PlatformId::Netease, "ne-cover", "晴天", "Lucky小爱", 278),
            track(PlatformId::Kugou, "kg-original", "晴天", "周杰伦", 269),
            track(PlatformId::QQ, "qq-original", "晴天", "周杰伦", 269),
        ];
        let chosen = select_primary_track("晴天", &tracks).expect("应选中一首");
        assert_eq!(chosen.source_id, "kg-original");
    }
}
