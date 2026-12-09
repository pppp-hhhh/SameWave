//! 跨平台「同一首歌」匹配 —— 换源的核心。
//!
//! 国内平台普遍不暴露 ISRC，所以走模糊匹配：
//! 1. 归一化标题：去空格与标点、转小写；
//! 2. 歌手串拆分后排序重组，解决「周杰伦/费玉清」与「费玉清/周杰伦」顺序差异；
//! 3. 时长容差 ±5 秒（翻唱/现场版靠这个排除）；
//! 4. 分级打分：标题完全命中 > 歌手完全命中 > 专辑命中。
//!
//! 这套逻辑参照 LX Music 的实现思路，是「标题 + 歌手 + 时长」的工业级做法。

use music_core::{PlatformId, Track};

/// 时长容差（秒）。超过这个差值视为不同版本。
pub const DURATION_TOLERANCE_SECS: u32 = 5;

/// 匹配得分，越大越可信。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MatchScore(pub u32);

impl MatchScore {
    /// 低于此分不认为匹配成功。
    pub const THRESHOLD: u32 = 40;

    pub fn is_accept(self) -> bool {
        self.0 >= Self::THRESHOLD
    }
}

/// 归一化：去掉空白与常见标点，转小写。
///
/// 只做字符级处理，不做同义词/繁简转换（那需要外部数据，先不引入）。
pub fn normalize(input: &str) -> String {
    input
        .chars()
        .filter(|c| {
            !matches!(
                c,
                ' ' | '\t' | '\n' | '\r'
                    | '\u{60}'      // 反引号
                    | '.' | ',' | '，' | '&' | '"' | '、'
                    | '(' | ')' | '（' | '）' | '~' | '-' | '<'
                    | '>' | '|' | '/' | ']' | '[' | '!' | '！' | '？'
                    | '?' | '：' | ':' | '；' | ';' | '·' | '《' | '》'
            )
        })
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// 把歌手串拆成集合后排序重组。
///
/// 例如「周杰伦/费玉清」与「费玉清、周杰伦」都归一化成排序后的同一组 token。
pub fn artist_tokens(raw: &str) -> Vec<String> {
    let mut tokens: Vec<String> = raw
        .split(['/', '&', '、', ',', '，', ';', '；', '|', '+'])
        .map(normalize)
        .filter(|s| !s.is_empty())
        .collect();
    tokens.sort();
    tokens.dedup();
    tokens
}

/// 比较两条曲目是否为同一首歌。
///
/// 返回 None 表示明确不是（时长差过大 / 标题或歌手不沾边）；返回 Some(score) 表示可信度。
pub fn compare(target: &Track, candidate: &Track) -> Option<MatchScore> {
    // 时长硬门槛：差太多直接否掉，避免把翻唱/另一个版本当成同一首。
    let dur_diff = target.duration_secs.abs_diff(candidate.duration_secs);
    if dur_diff > DURATION_TOLERANCE_SECS {
        return None;
    }

    let t_title = normalize(&target.title);
    let c_title = normalize(&candidate.title);
    if t_title.is_empty() || c_title.is_empty() {
        return None;
    }

    let t_artists = artist_tokens(&target.artist_names());
    let c_artists = artist_tokens(&candidate.artist_names());
    if t_artists.is_empty() || c_artists.is_empty() {
        return None;
    }

    let title_exact = t_title == c_title;
    let title_contains = t_title.contains(&c_title) || c_title.contains(&t_title);
    let artist_exact = t_artists == c_artists;
    let artist_overlap = t_artists.iter().any(|a| c_artists.contains(a));

    let album_exact = match (&target.album, &candidate.album) {
        (Some(a), Some(b)) => normalize(a) == normalize(b),
        _ => false,
    };

    let mut score = 0u32;
    if title_exact {
        score += 50;
    } else if title_contains {
        score += 25;
    } else {
        // 标题都不沾边，没必要继续。
        return None;
    }

    if artist_exact {
        score += 35;
    } else if artist_overlap {
        score += 20;
    } else {
        // 歌手完全不重叠，风险太高。
        return None;
    }

    if album_exact {
        score += 15;
    }

    // 时长越接近加分越多（0s 差 +10，5s 差 +0）。
    score += (DURATION_TOLERANCE_SECS - dur_diff) * 2;

    Some(MatchScore(score))
}

/// 在候选列表里找最佳匹配，返回它和得分。
pub fn best_match(target: &Track, candidates: &[Track]) -> Option<(Track, MatchScore)> {
    let mut best: Option<(Track, MatchScore)> = None;

    for c in candidates {
        if c.source == target.source {
            continue; // 同平台不算换源
        }
        let Some(score) = compare(target, c) else {
            continue;
        };
        if !score.is_accept() {
            continue;
        }
        match &best {
            Some((_, bs)) if *bs >= score => {}
            _ => best = Some((c.clone(), score)),
        }
    }

    best
}

/// 构造换源用的搜索关键词：标题 + 主歌手。
pub fn search_query(target: &Track) -> String {
    let artist = target
        .artists
        .first()
        .map(|a| a.name.clone())
        .unwrap_or_default();
    if artist.is_empty() {
        target.title.clone()
    } else {
        format!("{} {}", target.title, artist)
    }
}

/// 给用户看的换源说明。
pub fn describe_switch(from: PlatformId, to: PlatformId, score: MatchScore) -> String {
    format!(
        "{} 不可用 -> 已换源到 {}（匹配分 {}）",
        from.display_name(),
        to.display_name(),
        score.0
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_core::{Artist, Quality};

    fn track(source: PlatformId, title: &str, artists: &[&str], album: &str, dur: u32) -> Track {
        Track {
            source,
            source_id: format!("{}:{}", source, title),
            title: title.to_string(),
            artists: artists.iter().map(|a| Artist::new(*a)).collect(),
            album: Some(album.to_string()),
            album_id: None,
            duration_secs: dur,
            cover_url: None,
            credits: Default::default(),
        }
    }

    #[test]
    fn normalize_strips_punct_and_case() {
        assert_eq!(normalize("Hello, World!"), "helloworld");
        assert_eq!(normalize("《晴天》"), "晴天");
        assert_eq!(normalize(" 夜 曲 "), "夜曲");
    }

    #[test]
    fn artist_order_does_not_matter() {
        assert_eq!(
            artist_tokens("周杰伦/费玉清"),
            artist_tokens("费玉清、周杰伦")
        );
        assert_eq!(artist_tokens("A & B"), artist_tokens("B/A"));
    }

    #[test]
    fn same_song_across_platforms_matches() {
        let a = track(PlatformId::Netease, "晴天", &["周杰伦"], "叶惠美", 269);
        let b = track(PlatformId::Kugou, "晴天", &["周杰伦"], "叶惠美", 269);
        let score = compare(&a, &b).expect("应匹配");
        assert!(score.is_accept(), "score={}", score.0);
    }

    #[test]
    fn duration_gap_rejects() {
        let a = track(PlatformId::Netease, "晴天", &["周杰伦"], "叶惠美", 269);
        let b = track(PlatformId::Kugou, "晴天", &["周杰伦"], "叶惠美", 280);
        assert!(compare(&a, &b).is_none(), "时长差 11s 应被拒");
    }

    #[test]
    fn different_artist_rejects() {
        let a = track(PlatformId::Netease, "晴天", &["周杰伦"], "叶惠美", 269);
        let b = track(PlatformId::Kugou, "晴天", &["某翻唱歌手"], "翻唱集", 269);
        assert!(compare(&a, &b).is_none(), "歌手不重叠应被拒");
    }

    #[test]
    fn best_match_skips_same_platform() {
        let target = track(PlatformId::Netease, "晴天", &["周杰伦"], "叶惠美", 269);
        let candidates = vec![
            track(PlatformId::Netease, "晴天", &["周杰伦"], "叶惠美", 269),
            track(PlatformId::QQ, "晴天", &["周杰伦"], "叶惠美", 269),
        ];
        let (found, _) = best_match(&target, &candidates).expect("应找到跨平台匹配");
        assert_eq!(found.source, PlatformId::QQ);
    }

    #[test]
    fn quality_ordering_is_sane() {
        let mut set: Vec<Quality> = Quality::all().to_vec();
        set.sort();
        assert_eq!(set[0], Quality::Low128);
        assert!(
            set[set.len() - 1] >= Quality::HiRes,
            "最高档位不应低于 HiRes"
        );
        let mut dedup = set.clone();
        dedup.dedup();
        assert_eq!(dedup.len(), set.len(), "音质档位不应重复");
    }
}
