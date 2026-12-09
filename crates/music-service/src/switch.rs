//! 换源调度：探测目标、匹配其他平台候选、再探测并取流。
//!
//! 返回结果是纯数据，不包含终端输出；CLI 与 TUI 各自决定如何展示过程记录。

use music_adapter::PlatformMap;
use music_core::{Availability, PlatformError, PlatformId, PlayUrl, Quality, Track};
use std::collections::{HashMap, HashSet};
use thiserror::Error;

use crate::matcher::{self, MatchScore};

const MAX_SWITCH_CANDIDATES: usize = 8;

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
/// - 按目标音质从高到低尝试，高音质源优先于低音质源；
/// - 同一档位内按匹配分降序选择，目标曲目始终排在最前；
/// - 平台静默降级时先记为兜底，继续寻找同档位的其他源；
/// - 所有平台都降级时才逐级回退，最终可回退到试听片段。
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
    let mut ordered = Vec::with_capacity(candidates.len() + 1);
    ordered.push(Candidate {
        track: target.clone(),
        score: None,
    });
    for (track, score) in scored_candidates(target, candidates)
        .into_iter()
        .take(MAX_SWITCH_CANDIDATES)
    {
        ordered.push(Candidate {
            track,
            score: Some(score),
        });
    }

    let mut availability_by_key = HashMap::new();
    availability_by_key.insert(target.key(), target_availability.clone());

    let mut previews = Vec::new();
    if matches!(target_availability, Availability::Preview { .. }) {
        previews.push((ordered[0].clone(), target_availability.clone()));
    }

    let mut fallback_by_key: HashMap<String, PlayUrl> = HashMap::new();
    let mut play_errors: Vec<(PlatformId, PlatformError)> = Vec::new();

    for tier in quality_ladder(quality) {
        for candidate in &ordered {
            let availability = match availability_by_key.get(&candidate.track.key()) {
                Some(availability) => availability.clone(),
                None => {
                    let record = ProbeRecord {
                        track: candidate.track.clone(),
                        score: candidate.score,
                        result: probe(platforms, &candidate.track).await,
                    };
                    let availability = record.availability().cloned();
                    probes.push(record);
                    let Some(availability) = availability else {
                        continue;
                    };
                    availability_by_key.insert(candidate.track.key(), availability.clone());
                    availability
                }
            };

            match availability {
                Availability::Playable => {}
                Availability::Preview { .. } => {
                    if !previews
                        .iter()
                        .any(|(known, _)| known.track.key() == candidate.track.key())
                    {
                        previews.push((candidate.clone(), availability));
                    }
                    continue;
                }
                _ => continue,
            }

            if let Some(play_url) = fallback_by_key.get(&candidate.track.key()) {
                if play_url.quality >= tier {
                    return Ok(resolution(
                        target,
                        target_availability,
                        candidate,
                        availability,
                        play_url.clone(),
                        probes,
                    ));
                }
                continue;
            }

            let Some(platform) = platforms.get(&candidate.track.source) else {
                continue;
            };

            match platform.play_url(&candidate.track, tier).await {
                Ok(play_url) if play_url.quality >= tier => {
                    return Ok(resolution(
                        target,
                        target_availability,
                        candidate,
                        availability,
                        play_url,
                        probes,
                    ));
                }
                Ok(play_url) => {
                    let replace = fallback_by_key
                        .get(&candidate.track.key())
                        .map_or(true, |known| play_url.quality > known.quality);
                    if replace {
                        fallback_by_key.insert(candidate.track.key(), play_url);
                    }
                }
                Err(error) => {
                    let retry_lower = matches!(
                        error,
                        PlatformError::Unavailable { .. } | PlatformError::Unauthorized { .. }
                    );
                    play_errors.push((candidate.track.source, error));
                    if !retry_lower {
                        availability_by_key.insert(
                            candidate.track.key(),
                            Availability::Unavailable {
                                reason: "取流失败，已跳过该平台".into(),
                            },
                        );
                    }
                }
            }
        }
    }

    let mut preview_error = None;
    for (candidate, availability) in previews {
        let Some(platform) = platforms.get(&candidate.track.source) else {
            continue;
        };
        let preview_quality = quality.min(Quality::Low128);
        match platform.play_url(&candidate.track, preview_quality).await {
            Ok(play_url) => {
                return Ok(resolution(
                    target,
                    target_availability,
                    &candidate,
                    availability,
                    play_url,
                    probes,
                ));
            }
            Err(error) => {
                if preview_error.is_none() {
                    preview_error = Some((candidate.track.source, error));
                }
            }
        }
    }

    if let Some((platform, error)) = preview_error.or_else(|| play_errors.into_iter().last()) {
        return Err(SwitchError::PlayUrl { platform, error });
    }

    Err(SwitchError::NoPlayableSource {
        title: target.title.clone(),
    })
}

#[derive(Debug, Clone)]
struct Candidate {
    track: Track,
    score: Option<MatchScore>,
}

/// 从请求档位开始逐级向下回退，最高档为请求值，最低档固定为 128k。
fn quality_ladder(requested: Quality) -> Vec<Quality> {
    let all = Quality::all();
    let position = all
        .iter()
        .position(|quality| *quality == requested)
        .unwrap_or(0);
    all[..=position].iter().rev().copied().collect()
}

fn resolution(
    target: &Track,
    target_availability: Availability,
    candidate: &Candidate,
    availability: Availability,
    play_url: PlayUrl,
    probes: Vec<ProbeRecord>,
) -> PlaybackResolution {
    let switched_from = (candidate.track.key() != target.key()).then_some(target.source);
    PlaybackResolution {
        target: target.clone(),
        target_availability,
        track: candidate.track.clone(),
        play_url,
        availability,
        switched_from,
        score: candidate.score,
        probes,
    }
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
        max_quality: Quality,
        fail_above: bool,
    }

    impl FakePlatform {
        fn new(id: PlatformId, availability: Availability) -> Self {
            Self {
                id,
                availability,
                max_quality: Quality::Dsd,
                fail_above: false,
            }
        }

        fn capped(
            id: PlatformId,
            availability: Availability,
            max_quality: Quality,
            fail_above: bool,
        ) -> Self {
            Self {
                id,
                availability,
                max_quality,
                fail_above,
            }
        }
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
            let actual = if quality > self.max_quality {
                if self.fail_above {
                    return Err(PlatformError::unavailable(
                        self.id,
                        format!("不支持 {quality}"),
                    ));
                }
                self.max_quality
            } else {
                quality
            };
            Ok(PlayUrl {
                url: format!("https://cdn.example.com/{}/{}", self.id, track.source_id),
                quality: actual,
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
            album_id: None,
            duration_secs: duration,
            cover_url: None,
            credits: Default::default(),
        }
    }

    fn platforms(availability: &[(PlatformId, Availability)]) -> PlatformMap {
        let map: HashMap<PlatformId, Availability> = availability.iter().cloned().collect();
        let netease = FakePlatform::new(
            PlatformId::Netease,
            map.get(&PlatformId::Netease)
                .cloned()
                .unwrap_or(Availability::Unavailable {
                    reason: "未配置".into(),
                }),
        );
        let qq = FakePlatform::new(
            PlatformId::QQ,
            map.get(&PlatformId::QQ)
                .cloned()
                .unwrap_or(Availability::Unavailable {
                    reason: "未配置".into(),
                }),
        );
        let kugou = FakePlatform::new(
            PlatformId::Kugou,
            map.get(&PlatformId::Kugou)
                .cloned()
                .unwrap_or(Availability::Unavailable {
                    reason: "未配置".into(),
                }),
        );
        platforms_with(netease, qq, kugou)
    }

    fn platforms_with(netease: FakePlatform, qq: FakePlatform, kugou: FakePlatform) -> PlatformMap {
        build_platforms_with_overrides(
            Some(Box::new(netease)),
            Some(Box::new(qq)),
            Some(Box::new(kugou)),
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
    async fn prefers_higher_quality_source_over_target_downgrade() {
        let platforms = platforms_with(
            FakePlatform::capped(
                PlatformId::Netease,
                Availability::Playable,
                Quality::High320,
                false,
            ),
            FakePlatform::capped(PlatformId::QQ, Availability::Playable, Quality::Flac, false),
            FakePlatform::new(
                PlatformId::Kugou,
                Availability::Unavailable {
                    reason: "未配置".into(),
                },
            ),
        );
        let target = track(PlatformId::Netease, "晴天", "周杰伦", 269);
        let candidates = vec![track(PlatformId::QQ, "晴天", "周杰伦", 269)];

        let resolution = resolve_playable(&platforms, &target, &candidates, Quality::Flac)
            .await
            .expect("应换到无损源");

        assert_eq!(resolution.track.source, PlatformId::QQ);
        assert_eq!(resolution.switched_from, Some(PlatformId::Netease));
        assert_eq!(resolution.play_url.quality, Quality::Flac);
    }

    #[tokio::test]
    async fn downgrades_to_the_next_available_tier() {
        let platforms = platforms_with(
            FakePlatform::capped(
                PlatformId::Netease,
                Availability::Playable,
                Quality::High320,
                false,
            ),
            FakePlatform::capped(
                PlatformId::QQ,
                Availability::Playable,
                Quality::High320,
                true,
            ),
            FakePlatform::new(
                PlatformId::Kugou,
                Availability::Unavailable {
                    reason: "未配置".into(),
                },
            ),
        );
        let target = track(PlatformId::Netease, "晴天", "周杰伦", 269);
        let candidates = vec![track(PlatformId::QQ, "晴天", "周杰伦", 269)];

        let resolution = resolve_playable(&platforms, &target, &candidates, Quality::Flac)
            .await
            .expect("应降级到 320k");

        assert_eq!(resolution.track.source, PlatformId::Netease);
        assert_eq!(resolution.play_url.quality, Quality::High320);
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
