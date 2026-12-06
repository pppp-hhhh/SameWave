//! 换源调度：探测目标、匹配其他平台候选、再探测并取流。
//!
//! 返回结果是纯数据，不包含终端输出；CLI 与 TUI 各自决定如何展示过程记录。

use music_adapter::PlatformMap;
use music_core::{Availability, PlatformError, PlatformId, PlayUrl, Quality, Track};
use music_matcher::{self as matcher, MatchScore};
use std::collections::HashSet;
use thiserror::Error;

/// 一次探测记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeRecord {
    pub track: Track,
    pub score: Option<MatchScore>,
    pub result: Result<Availability, String>,
}

impl ProbeRecord {
    pub fn availability(&self) -> Option<&Availability> {
        self.result.as_ref().ok()
    }

    pub fn error(&self) -> Option<&str> {
        self.result.as_ref().err().map(String::as_str)
    }
}

/// 最终选中的曲目、直链与完整换源过程。
#[derive(Debug, Clone)]
pub struct PlaybackResolution {
    pub target: Track,
    pub target_availability: Availability,
    pub track: Track,
    pub play_url: PlayUrl,
    pub availability: Availability,
    pub switched_from: Option<PlatformId>,
    pub score: Option<MatchScore>,
    pub probes: Vec<ProbeRecord>,
}

impl PlaybackResolution {
    pub fn is_preview(&self) -> bool {
        matches!(self.availability, Availability::Preview { .. })
    }

    pub fn switch_note(&self) -> Option<String> {
        let mut notes = Vec::new();
        if let (Some(from), Some(score)) = (self.switched_from, self.score) {
            notes.push(matcher::describe_switch(from, self.track.source, score));
        }
        if self.is_preview() {
            notes.push(self.availability.describe());
        }
        (!notes.is_empty()).then(|| notes.join("；"))
    }
}

#[derive(Debug, Error)]
pub enum SwitchError {
    #[error("{} 缺少适配器", platform.display_name())]
    MissingPlatform { platform: PlatformId },

    #[error("没有平台能播放「{title}」")]
    NoPlayableSource { title: String },

    #[error("{} 取流失败: {error}", platform.display_name())]
    PlayUrl {
        platform: PlatformId,
        #[source]
        error: PlatformError,
    },
}

/// 解析一首歌在当前平台注册表下的可播来源，并在选中后立即取流。
///
/// - 完整可播优先；
/// - 没有完整源时保留第一个试听源；
/// - 换源候选按匹配分降序探测，匹配分低于阈值的候选不会进入换源列表。
pub async fn resolve_playable(
    platforms: &PlatformMap,
    target: &Track,
    candidates: &[Track],
    quality: Quality,
) -> Result<PlaybackResolution, SwitchError> {
    let target_record = ProbeRecord {
        track: target.clone(),
        score: None,
        result: probe(platforms, target).await,
    };
    let target_availability =
        target_record
            .availability()
            .cloned()
            .unwrap_or_else(|| Availability::Unavailable {
                reason: target_record.error().unwrap_or("探测失败").to_string(),
            });

    let mut probes = vec![target_record];
    let mut chosen: Option<(Track, Availability, Option<MatchScore>)> = None;
    let mut preview: Option<(Track, Availability, Option<MatchScore>)> = None;

    if target_availability.is_playable() {
        chosen = Some((target.clone(), target_availability.clone(), None));
    } else if matches!(target_availability, Availability::Preview { .. }) {
        preview = Some((target.clone(), target_availability.clone(), None));
    }

    if chosen.is_none() {
        let mut scored = scored_candidates(target, candidates);

        for (candidate, score) in scored.drain(..) {
            let record = ProbeRecord {
                track: candidate.clone(),
                score: Some(score),
                result: probe(platforms, &candidate).await,
            };
            let availability = record.availability().cloned();
            probes.push(record);

            let Some(availability) = availability else {
                continue;
            };
            if availability.is_playable() {
                chosen = Some((candidate, availability, Some(score)));
                break;
            }
            if matches!(availability, Availability::Preview { .. }) && preview.is_none() {
                preview = Some((candidate, availability, Some(score)));
            }
        }
    }

    let (track, availability, score) =
        chosen
            .or(preview)
            .ok_or_else(|| SwitchError::NoPlayableSource {
                title: target.title.clone(),
            })?;
    let platform = platforms
        .get(&track.source)
        .ok_or(SwitchError::MissingPlatform {
            platform: track.source,
        })?;
    let play_url =
        platform
            .play_url(&track, quality)
            .await
            .map_err(|error| SwitchError::PlayUrl {
                platform: track.source,
                error,
            })?;

    let switched_from = (track.key() != target.key()).then_some(target.source);
    Ok(PlaybackResolution {
        target: target.clone(),
        target_availability,
        track,
        play_url,
        availability,
        switched_from,
        score,
        probes,
    })
}

async fn probe(platforms: &PlatformMap, track: &Track) -> Result<Availability, String> {
    let Some(platform) = platforms.get(&track.source) else {
        return Err(format!("{} 适配器缺失", track.source.display_name()));
    };
    platform
        .probe(track)
        .await
        .map_err(|error| error.to_string())
}

fn scored_candidates(target: &Track, candidates: &[Track]) -> Vec<(Track, MatchScore)> {
    let mut scored: Vec<(Track, MatchScore)> = candidates
        .iter()
        .filter(|candidate| candidate.source != target.source)
        .filter_map(|candidate| {
            matcher::compare(target, candidate).map(|score| (candidate.clone(), score))
        })
        .filter(|(_, score)| score.is_accept())
        .collect();
    scored.sort_by(|left, right| {
        right
            .1
            .cmp(&left.1)
            .then_with(|| left.0.key().cmp(&right.0.key()))
    });

    let mut seen = HashSet::new();
    scored.retain(|(track, _)| seen.insert(track.key()));
    scored
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use music_adapter::build_platforms_with_overrides;
    use music_core::{
        Artist, Platform, PlatformCategorySupport, PlatformStatus, SearchHit, SearchQuery,
    };
    use std::collections::HashMap;

    #[derive(Clone)]
    struct FakePlatform {
        id: PlatformId,
        availability: Availability,
    }

    #[async_trait]
    impl Platform for FakePlatform {
        fn id(&self) -> PlatformId {
            self.id
        }

        fn category_support(&self) -> Vec<PlatformCategorySupport> {
            Vec::new()
        }

        async fn status(&self) -> Result<PlatformStatus, PlatformError> {
            Ok(PlatformStatus::LoggedOut)
        }

        async fn search(&self, _query: &SearchQuery) -> Result<Vec<SearchHit>, PlatformError> {
            Ok(Vec::new())
        }

        async fn probe(&self, _track: &Track) -> Result<Availability, PlatformError> {
            Ok(self.availability.clone())
        }

        async fn play_url(
            &self,
            track: &Track,
            quality: Quality,
        ) -> Result<PlayUrl, PlatformError> {
            Ok(PlayUrl {
                url: format!("https://cdn.example.com/{}/{}", self.id, track.source_id),
                quality,
                expires_in: Some(600),
                referer: None,
                user_agent: None,
            })
        }
    }

    fn track(source: PlatformId, title: &str, artist: &str, duration: u32) -> Track {
        Track {
            source,
            source_id: format!("{source}-{title}"),
            title: title.into(),
            artists: vec![Artist::new(artist)],
            album: Some("同一专辑".into()),
            duration_secs: duration,
            cover_url: None,
            credits: Default::default(),
        }
    }

    fn platforms(availability: &[(PlatformId, Availability)]) -> PlatformMap {
        let map: HashMap<PlatformId, Availability> = availability.iter().cloned().collect();
        build_platforms_with_overrides(
            Some(Box::new(FakePlatform {
                id: PlatformId::Netease,
                availability: map.get(&PlatformId::Netease).cloned().unwrap_or(
                    Availability::Unavailable {
                        reason: "未配置".into(),
                    },
                ),
            })),
            Some(Box::new(FakePlatform {
                id: PlatformId::QQ,
                availability: map.get(&PlatformId::QQ).cloned().unwrap_or(
                    Availability::Unavailable {
                        reason: "未配置".into(),
                    },
                ),
            })),
            Some(Box::new(FakePlatform {
                id: PlatformId::Kugou,
                availability: map.get(&PlatformId::Kugou).cloned().unwrap_or(
                    Availability::Unavailable {
                        reason: "未配置".into(),
                    },
                ),
            })),
        )
    }

    #[tokio::test]
    async fn keeps_target_when_playable() {
        let platforms = platforms(&[
            (PlatformId::Netease, Availability::Playable),
            (PlatformId::Kugou, Availability::Playable),
        ]);
        let target = track(PlatformId::Netease, "晴天", "周杰伦", 269);
        let candidates = vec![track(PlatformId::Kugou, "晴天", "周杰伦", 269)];
        let resolution = resolve_playable(&platforms, &target, &candidates, Quality::High320)
            .await
            .expect("应成功");
        assert_eq!(resolution.track.source, PlatformId::Netease);
        assert!(resolution.switched_from.is_none());
        assert_eq!(resolution.probes.len(), 1);
    }

    #[tokio::test]
    async fn switches_to_highest_scoring_full_source() {
        let platforms = platforms(&[
            (
                PlatformId::Netease,
                Availability::Unavailable {
                    reason: "无版权".into(),
                },
            ),
            (PlatformId::Kugou, Availability::Preview { seconds: 30 }),
            (PlatformId::QQ, Availability::Playable),
        ]);
        let target = track(PlatformId::Netease, "晴天", "周杰伦", 269);
        let candidates = vec![
            track(PlatformId::QQ, "晴天", "周杰伦", 270),
            track(PlatformId::Kugou, "晴天", "周杰伦", 269),
            track(PlatformId::Kugou, "晴天", "翻唱歌手", 269),
        ];
        let resolution = resolve_playable(&platforms, &target, &candidates, Quality::Flac)
            .await
            .expect("应换源");
        assert_eq!(resolution.track.source, PlatformId::QQ);
        assert_eq!(resolution.switched_from, Some(PlatformId::Netease));
        assert_eq!(resolution.track.source, PlatformId::QQ);
        assert!(resolution.score.is_some());
        assert_eq!(resolution.probes.len(), 3);
        assert_eq!(resolution.play_url.quality, Quality::Flac);
    }

    #[tokio::test]
    async fn falls_back_to_target_preview_when_no_full_source_exists() {
        let platforms = platforms(&[
            (PlatformId::Netease, Availability::Preview { seconds: 30 }),
            (PlatformId::Kugou, Availability::Preview { seconds: 15 }),
        ]);
        let target = track(PlatformId::Netease, "夜曲", "周杰伦", 229);
        let candidates = vec![track(PlatformId::Kugou, "夜曲", "周杰伦", 229)];
        let resolution = resolve_playable(&platforms, &target, &candidates, Quality::High320)
            .await
            .expect("应回退试听");
        assert_eq!(resolution.track.source, PlatformId::Netease);
        assert!(resolution.is_preview());
        assert!(resolution.switch_note().is_some());
    }

    #[tokio::test]
    async fn no_playable_source_is_an_error() {
        let platforms = platforms(&[
            (
                PlatformId::Netease,
                Availability::Unavailable {
                    reason: "无版权".into(),
                },
            ),
            (
                PlatformId::Kugou,
                Availability::Unavailable {
                    reason: "无版权".into(),
                },
            ),
        ]);
        let target = track(PlatformId::Netease, "不存在", "周杰伦", 100);
        let error = resolve_playable(&platforms, &target, &[], Quality::High320)
            .await
            .expect_err("应无可用源");
        assert!(matches!(error, SwitchError::NoPlayableSource { .. }));
    }
}
