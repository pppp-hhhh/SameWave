//! 并发聚合搜索。
//!
//! 按调用方给出的平台顺序并发搜索；单个平台失败只记录在该平台的结果里，
//! 不丢弃其他平台的结果。每个平台内部的重复条目会被去掉。

use futures::future::join_all;
use music_adapter::PlatformMap;
use music_core::{PlatformError, PlatformId, SearchHit, SearchQuery};
use std::collections::HashSet;

/// 一个平台的搜索结果。
#[derive(Debug)]
pub struct PlatformSearchResult {
    pub platform: PlatformId,
    pub result: Result<Vec<SearchHit>, PlatformError>,
}

impl PlatformSearchResult {
    pub fn hits(&self) -> Option<&[SearchHit]> {
        self.result.as_ref().ok().map(Vec::as_slice)
    }

    pub fn error(&self) -> Option<&PlatformError> {
        self.result.as_ref().err()
    }
}

/// 并发搜索多个平台，保持传入顺序，且同一平台只查询一次。
pub async fn search_all(
    platforms: &PlatformMap,
    order: &[PlatformId],
    query: &SearchQuery,
) -> Vec<PlatformSearchResult> {
    let mut seen = HashSet::new();
    let futures = order.iter().filter_map(|id| {
        if !seen.insert(*id) {
            return None;
        }
        platforms.get(id).map(|platform| async move {
            let result = platform.search(query).await.map(dedupe_hits);
            PlatformSearchResult {
                platform: *id,
                result,
            }
        })
    });

    join_all(futures).await
}

fn dedupe_hits(hits: Vec<SearchHit>) -> Vec<SearchHit> {
    let mut seen = HashSet::new();
    hits.into_iter()
        .filter(|hit| seen.insert(hit_key(hit)))
        .collect()
}

fn hit_key(hit: &SearchHit) -> String {
    match hit {
        SearchHit::Track(track) => format!("track:{}", track.key()),
        SearchHit::Album(album) => format!("album:{}:{}", album.source, album.album_id),
        SearchHit::Artist(artist) => format!("artist:{}:{}", artist.source, artist.artist_id),
        SearchHit::Playlist(playlist) => {
            format!("playlist:{}:{}", playlist.source, playlist.playlist_id)
        }
        SearchHit::Mv(mv) => format!("mv:{}:{}", mv.source, mv.mv_id),
        SearchHit::Lyric(lyric) => format!("lyric:{}:{}", lyric.source, lyric.song_id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use music_adapter::build_platforms_with_overrides;
    use music_core::{
        Artist, Platform, PlatformCategorySupport, PlatformStatus, SearchCategory, Track,
    };
    use std::collections::HashMap;

    struct FakePlatform {
        id: PlatformId,
        hits: Result<Vec<SearchHit>, PlatformError>,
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
            match &self.hits {
                Ok(hits) => Ok(hits.clone()),
                Err(error) => Err(match error {
                    PlatformError::Network { platform, message } => PlatformError::Network {
                        platform: *platform,
                        message: message.clone(),
                    },
                    _ => PlatformError::bad_response(self.id, "fake error"),
                }),
            }
        }

        async fn probe(&self, _track: &Track) -> Result<music_core::Availability, PlatformError> {
            Ok(music_core::Availability::Playable)
        }

        async fn play_url(
            &self,
            _track: &Track,
            _quality: music_core::Quality,
        ) -> Result<music_core::PlayUrl, PlatformError> {
            Err(PlatformError::NotImplemented {
                platform: self.id,
                feature: "测试取流",
            })
        }
    }

    fn track(source: PlatformId, id: &str) -> Track {
        Track {
            source,
            source_id: id.into(),
            title: id.into(),
            artists: vec![Artist::new("测试歌手")],
            album: None,
            album_id: None,
            duration_secs: 180,
            cover_url: None,
            credits: Default::default(),
        }
    }

    fn platforms() -> PlatformMap {
        let netease: Box<dyn Platform> = Box::new(FakePlatform {
            id: PlatformId::Netease,
            hits: Ok(vec![
                SearchHit::Track(track(PlatformId::Netease, "same")),
                SearchHit::Track(track(PlatformId::Netease, "same")),
                SearchHit::Track(track(PlatformId::Netease, "other")),
            ]),
        });
        let kugou: Box<dyn Platform> = Box::new(FakePlatform {
            id: PlatformId::Kugou,
            hits: Err(PlatformError::network(PlatformId::Kugou, "离线")),
        });
        let qq: Box<dyn Platform> = Box::new(FakePlatform {
            id: PlatformId::QQ,
            hits: Ok(vec![SearchHit::Track(track(PlatformId::QQ, "qq"))]),
        });
        build_platforms_with_overrides(Some(netease), Some(qq), Some(kugou))
    }

    #[tokio::test]
    async fn keeps_order_and_failures_do_not_drop_other_results() {
        let platforms = platforms();
        let query = SearchQuery::new("测试", SearchCategory::Song, 5);
        let results = search_all(
            &platforms,
            &[PlatformId::Kugou, PlatformId::Netease, PlatformId::QQ],
            &query,
        )
        .await;

        assert_eq!(results.len(), 3);
        assert_eq!(results[0].platform, PlatformId::Kugou);
        assert!(results[0].error().is_some());
        assert_eq!(results[1].platform, PlatformId::Netease);
        assert_eq!(results[1].hits().expect("网易云应成功").len(), 2);
        assert_eq!(results[2].platform, PlatformId::QQ);
        assert_eq!(results[2].hits().expect("QQ 应成功").len(), 1);
    }

    #[tokio::test]
    async fn duplicate_order_entries_are_queried_once() {
        let platforms = platforms();
        let query = SearchQuery::new("测试", SearchCategory::Song, 5);
        let results = search_all(
            &platforms,
            &[PlatformId::Netease, PlatformId::Netease],
            &query,
        )
        .await;
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].platform, PlatformId::Netease);
    }

    #[tokio::test]
    async fn missing_platform_is_skipped() {
        let platforms = build_platforms_with_overrides(None, None, None);
        let query = SearchQuery::new("测试", SearchCategory::Song, 5);
        assert!(search_all(&platforms, &PlatformId::all(), &query)
            .await
            .is_empty());
    }

    #[test]
    fn dedupe_preserves_first_item() {
        let hits = vec![
            SearchHit::Track(track(PlatformId::Netease, "1")),
            SearchHit::Track(track(PlatformId::Netease, "1")),
            SearchHit::Track(track(PlatformId::Netease, "2")),
        ];
        assert_eq!(dedupe_hits(hits).len(), 2);
    }

    #[test]
    fn empty_map_has_no_platforms() {
        let platforms: HashMap<PlatformId, Box<dyn Platform>> = HashMap::new();
        assert!(platforms.is_empty());
    }
}
