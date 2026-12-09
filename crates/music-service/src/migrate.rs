//! 歌单迁移：读取源平台全量曲目，逐首在目标平台匹配，再按需写入新歌单。
//!
//! 写入永远新建目标歌单；`dry_run = true` 时只生成报告，不调用任何写接口。

use music_adapter::PlatformMap;
use music_core::{
    PlatformError, PlatformId, Playlist, SearchCategory, SearchHit, SearchQuery, Track,
};
use thiserror::Error;

use crate::matcher::{self, MatchScore};

/// 迁移选项。
#[derive(Debug, Clone)]
pub struct MigrationOptions {
    pub target_platform: PlatformId,
    /// 不填时使用「源歌单名（迁移）」。
    pub playlist_name: Option<String>,
    pub private: bool,
    pub dry_run: bool,
    /// 每首源曲目在目标平台的搜索条数。
    pub search_limit: usize,
    /// 调用目标平台加歌接口时的批大小。
    pub write_batch_size: usize,
}

impl MigrationOptions {
    pub fn new(target_platform: PlatformId) -> Self {
        Self {
            target_platform,
            playlist_name: None,
            private: false,
            dry_run: true,
            search_limit: 5,
            write_batch_size: 50,
        }
    }
}

/// 单首曲目的迁移结论。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigrationItemStatus {
    /// 匹配分达到阈值，可在正式执行时写入。
    Matched,
    /// 找到了相似曲目但分数不足，只供人工确认。
    LowConfidence,
    /// 目标平台没有相似曲目。
    Missing,
    /// 搜索请求失败。
    SearchFailed,
}

/// 单首曲目的迁移记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationItem {
    pub source: Track,
    pub candidate: Option<Track>,
    pub score: Option<MatchScore>,
    pub status: MigrationItemStatus,
    pub error: Option<String>,
}

impl MigrationItem {
    pub fn is_writable(&self) -> bool {
        self.status == MigrationItemStatus::Matched
    }
}

/// 迁移报告。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationReport {
    pub source_playlist: Playlist,
    pub target_platform: PlatformId,
    pub dry_run: bool,
    pub items: Vec<MigrationItem>,
    pub target_playlist: Option<Playlist>,
    pub added_tracks: usize,
    pub warnings: Vec<String>,
}

impl MigrationReport {
    pub fn matched(&self) -> usize {
        self.items
            .iter()
            .filter(|item| item.status == MigrationItemStatus::Matched)
            .count()
    }

    pub fn low_confidence(&self) -> usize {
        self.items
            .iter()
            .filter(|item| item.status == MigrationItemStatus::LowConfidence)
            .count()
    }

    pub fn missing(&self) -> usize {
        self.items
            .iter()
            .filter(|item| item.status == MigrationItemStatus::Missing)
            .count()
    }

    pub fn failed(&self) -> usize {
        self.items
            .iter()
            .filter(|item| item.status == MigrationItemStatus::SearchFailed)
            .count()
    }
}

#[derive(Debug, Error)]
pub enum MigrationError {
    #[error("{} 缺少适配器", platform.display_name())]
    MissingPlatform { platform: PlatformId },

    #[error("{} {action}失败: {error}", platform.display_name())]
    Platform {
        platform: PlatformId,
        action: &'static str,
        #[source]
        error: PlatformError,
    },

    #[error("{} 不支持歌单写入，不能执行迁移", platform.display_name())]
    WriteUnsupported { platform: PlatformId },
}

/// 把源平台歌单迁移到目标平台。
///
/// 搜索/探测失败会记录在单首曲目上，不中断整张歌单；读取源歌单和创建目标
/// 歌单失败属于全局失败。加歌阶段若中途失败，已成功的批次会保留在报告中。
pub async fn migrate_playlist(
    platforms: &PlatformMap,
    source_platform: PlatformId,
    source_playlist_id: &str,
    options: &MigrationOptions,
) -> Result<MigrationReport, MigrationError> {
    let source = platforms
        .get(&source_platform)
        .ok_or(MigrationError::MissingPlatform {
            platform: source_platform,
        })?;
    let target =
        platforms
            .get(&options.target_platform)
            .ok_or(MigrationError::MissingPlatform {
                platform: options.target_platform,
            })?;

    if !options.dry_run && !target.capabilities().playlist_write {
        return Err(MigrationError::WriteUnsupported {
            platform: options.target_platform,
        });
    }

    let (detail, source_tracks) = source
        .playlist_detail_with_tracks(source_playlist_id)
        .await
        .map_err(|error| MigrationError::Platform {
            platform: source_platform,
            action: "读取歌单",
            error,
        })?;

    let mut items = Vec::with_capacity(source_tracks.len());
    for source_track in source_tracks {
        items.push(match_target(target.as_ref(), options.search_limit, &source_track).await);
    }

    let mut report = MigrationReport {
        source_playlist: detail.playlist.clone(),
        target_platform: options.target_platform,
        dry_run: options.dry_run,
        items,
        target_playlist: None,
        added_tracks: 0,
        warnings: Vec::new(),
    };
    if options.dry_run {
        return Ok(report);
    }

    let track_ids: Vec<String> = report
        .items
        .iter()
        .filter(|item| item.is_writable())
        .filter_map(|item| item.candidate.as_ref())
        .map(|track| track.source_id.clone())
        .collect();
    if track_ids.is_empty() {
        report
            .warnings
            .push("没有达到匹配阈值的曲目，未创建空歌单".into());
        return Ok(report);
    }

    let name = options
        .playlist_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}（迁移）", detail.playlist.title));
    let created = target
        .create_playlist(&name, options.private)
        .await
        .map_err(|error| MigrationError::Platform {
            platform: options.target_platform,
            action: "创建歌单",
            error,
        })?;
    report.target_playlist = Some(created.clone());

    let batch_size = options.write_batch_size.max(1);
    for chunk in track_ids.chunks(batch_size) {
        match target
            .add_playlist_tracks(&created.playlist_id, chunk)
            .await
        {
            Ok(()) => report.added_tracks += chunk.len(),
            Err(error) => {
                report.warnings.push(format!(
                    "向{}添加曲目失败（已写入 {} 首）: {error}",
                    created.title, report.added_tracks
                ));
                break;
            }
        }
    }
    Ok(report)
}

async fn match_target(
    target: &dyn music_core::Platform,
    search_limit: usize,
    source: &Track,
) -> MigrationItem {
    let query = SearchQuery::new(
        matcher::search_query(source),
        SearchCategory::Song,
        search_limit.max(3),
    );
    match target.search(&query).await {
        Ok(hits) => {
            let candidates: Vec<Track> = hits
                .into_iter()
                .filter_map(|hit| match hit {
                    SearchHit::Track(track) => Some(track),
                    _ => None,
                })
                .collect();
            let best = candidates
                .iter()
                .filter_map(|candidate| {
                    matcher::compare(source, candidate).map(|score| (candidate.clone(), score))
                })
                .max_by(|left, right| {
                    left.1
                        .cmp(&right.1)
                        .then_with(|| right.0.key().cmp(&left.0.key()))
                });

            match best {
                Some((candidate, score)) if score.is_accept() => MigrationItem {
                    source: source.clone(),
                    candidate: Some(candidate),
                    score: Some(score),
                    status: MigrationItemStatus::Matched,
                    error: None,
                },
                Some((candidate, score)) => MigrationItem {
                    source: source.clone(),
                    candidate: Some(candidate),
                    score: Some(score),
                    status: MigrationItemStatus::LowConfidence,
                    error: None,
                },
                None => MigrationItem {
                    source: source.clone(),
                    candidate: None,
                    score: None,
                    status: MigrationItemStatus::Missing,
                    error: None,
                },
            }
        }
        Err(error) => MigrationItem {
            source: source.clone(),
            candidate: None,
            score: None,
            status: MigrationItemStatus::SearchFailed,
            error: Some(error.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use music_adapter::build_platforms_with_overrides;
    use music_core::{
        Artist, Availability, Platform, PlatformCapabilities, PlatformCategorySupport,
        PlatformStatus, PlayUrl, PlaylistDetail, Quality,
    };
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Writes {
        created: usize,
        added: Vec<String>,
    }

    struct FakePlatform {
        id: PlatformId,
        detail: Option<PlaylistDetail>,
        tracks: Vec<Track>,
        search_hits: Vec<Track>,
        writable: bool,
        writes: Arc<Mutex<Writes>>,
    }

    #[async_trait]
    impl Platform for FakePlatform {
        fn id(&self) -> PlatformId {
            self.id
        }

        fn category_support(&self) -> Vec<PlatformCategorySupport> {
            Vec::new()
        }

        fn capabilities(&self) -> PlatformCapabilities {
            PlatformCapabilities {
                playlist_write: self.writable,
                ..PlatformCapabilities::default()
            }
        }

        async fn status(&self) -> Result<PlatformStatus, PlatformError> {
            Ok(PlatformStatus::LoggedIn {
                account: "测试账号".into(),
                vip: true,
            })
        }

        async fn search(&self, _query: &SearchQuery) -> Result<Vec<SearchHit>, PlatformError> {
            Ok(self
                .search_hits
                .iter()
                .cloned()
                .map(SearchHit::Track)
                .collect())
        }

        async fn probe(&self, _track: &Track) -> Result<Availability, PlatformError> {
            Ok(Availability::Playable)
        }

        async fn play_url(
            &self,
            _track: &Track,
            quality: Quality,
        ) -> Result<PlayUrl, PlatformError> {
            Ok(PlayUrl {
                url: "https://example.com/audio".into(),
                quality,
                expires_in: None,
                referer: None,
                user_agent: None,
            })
        }

        async fn playlist_detail_with_tracks(
            &self,
            _playlist_id: &str,
        ) -> Result<(PlaylistDetail, Vec<Track>), PlatformError> {
            let detail = self
                .detail
                .clone()
                .ok_or_else(|| PlatformError::bad_response(self.id, "测试平台没有歌单"))?;
            Ok((detail, self.tracks.clone()))
        }

        async fn create_playlist(
            &self,
            name: &str,
            _private: bool,
        ) -> Result<Playlist, PlatformError> {
            {
                let mut writes = self.writes.lock().expect("锁应可用");
                writes.created += 1;
            }
            Ok(Playlist {
                source: self.id,
                playlist_id: "target-playlist".into(),
                title: name.into(),
                creator: Some("测试账号".into()),
                cover_url: None,
                track_count: None,
            })
        }

        async fn add_playlist_tracks(
            &self,
            _playlist_id: &str,
            track_ids: &[String],
        ) -> Result<(), PlatformError> {
            let mut writes = self.writes.lock().expect("锁应可用");
            writes.added.extend(track_ids.iter().cloned());
            Ok(())
        }
    }

    fn track(source: PlatformId, id: &str, title: &str, artist: &str) -> Track {
        Track {
            source,
            source_id: id.into(),
            title: title.into(),
            artists: vec![Artist::new(artist)],
            album: Some("专辑".into()),
            album_id: None,
            duration_secs: 200,
            cover_url: None,
            credits: Default::default(),
        }
    }

    fn source_playlist() -> PlaylistDetail {
        PlaylistDetail {
            playlist: Playlist {
                source: PlatformId::Netease,
                playlist_id: "source".into(),
                title: "通勤".into(),
                creator: Some("我".into()),
                cover_url: None,
                track_count: Some(2),
            },
            description: None,
            tags: Vec::new(),
            subscribed: false,
            is_private: true,
            creator_id: None,
            play_count: None,
            track_ids: vec!["1".into(), "2".into()],
            tracks: Vec::new(),
        }
    }

    fn platforms(writable: bool, writes: Arc<Mutex<Writes>>) -> PlatformMap {
        let source: Box<dyn Platform> = Box::new(FakePlatform {
            id: PlatformId::Netease,
            detail: Some(source_playlist()),
            tracks: vec![
                track(PlatformId::Netease, "1", "晴天", "周杰伦"),
                track(PlatformId::Netease, "2", "不存在", "周杰伦"),
            ],
            search_hits: Vec::new(),
            writable: false,
            writes: Arc::new(Mutex::new(Writes::default())),
        });
        let target: Box<dyn Platform> = Box::new(FakePlatform {
            id: PlatformId::QQ,
            detail: None,
            tracks: Vec::new(),
            search_hits: vec![track(PlatformId::QQ, "qq-1", "晴天", "周杰伦")],
            writable,
            writes,
        });
        build_platforms_with_overrides(Some(source), Some(target), None)
    }

    #[tokio::test]
    async fn dry_run_reports_without_writing() {
        let writes = Arc::new(Mutex::new(Writes::default()));
        let platforms = platforms(true, Arc::clone(&writes));
        let options = MigrationOptions {
            dry_run: true,
            ..MigrationOptions::new(PlatformId::QQ)
        };
        let report = migrate_playlist(&platforms, PlatformId::Netease, "source", &options)
            .await
            .expect("dry-run 应成功");
        assert!(report.dry_run);
        assert_eq!(report.items.len(), 2);
        assert_eq!(report.matched(), 1);
        assert_eq!(report.missing(), 1);
        assert!(report.target_playlist.is_none());
        let writes = writes.lock().expect("锁应可用");
        assert_eq!(writes.created, 0);
        assert!(writes.added.is_empty());
    }

    #[tokio::test]
    async fn write_creates_new_playlist_and_adds_only_matched_tracks() {
        let writes = Arc::new(Mutex::new(Writes::default()));
        let platforms = platforms(true, Arc::clone(&writes));
        let options = MigrationOptions {
            dry_run: false,
            playlist_name: Some("迁移测试".into()),
            ..MigrationOptions::new(PlatformId::QQ)
        };
        let report = migrate_playlist(&platforms, PlatformId::Netease, "source", &options)
            .await
            .expect("迁移应成功");
        assert_eq!(report.matched(), 1);
        assert_eq!(report.missing(), 1);
        assert_eq!(report.added_tracks, 1);
        assert_eq!(
            report
                .target_playlist
                .as_ref()
                .map(|playlist| playlist.title.as_str()),
            Some("迁移测试")
        );
        let writes = writes.lock().expect("锁应可用");
        assert_eq!(writes.created, 1);
        assert_eq!(writes.added, vec!["qq-1".to_string()]);
    }

    #[tokio::test]
    async fn write_requires_target_capability() {
        let platforms = platforms(false, Arc::new(Mutex::new(Writes::default())));
        let options = MigrationOptions {
            dry_run: false,
            ..MigrationOptions::new(PlatformId::QQ)
        };
        let error = migrate_playlist(&platforms, PlatformId::Netease, "source", &options)
            .await
            .expect_err("只读目标应拒绝写入");
        assert!(matches!(error, MigrationError::WriteUnsupported { .. }));
    }

    #[test]
    fn report_helpers_count_statuses() {
        let source = track(PlatformId::Netease, "1", "晴天", "周杰伦");
        let report = MigrationReport {
            source_playlist: source_playlist().playlist,
            target_platform: PlatformId::QQ,
            dry_run: true,
            items: vec![
                MigrationItem {
                    source: source.clone(),
                    candidate: Some(source.clone()),
                    score: Some(MatchScore(90)),
                    status: MigrationItemStatus::Matched,
                    error: None,
                },
                MigrationItem {
                    source,
                    candidate: None,
                    score: None,
                    status: MigrationItemStatus::SearchFailed,
                    error: Some("离线".into()),
                },
            ],
            target_playlist: None,
            added_tracks: 0,
            warnings: Vec::new(),
        };
        assert_eq!(report.matched(), 1);
        assert_eq!(report.failed(), 1);
        assert_eq!(report.low_confidence(), 0);
    }
}
