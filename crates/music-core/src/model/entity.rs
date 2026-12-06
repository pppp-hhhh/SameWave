//! 专辑 / 歌手 / 歌单 / MV / 歌词命中。

use super::{track::Track, Artist, PlatformId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Album {
    pub source: PlatformId,
    pub album_id: String,
    pub title: String,
    pub artists: Vec<Artist>,
    pub cover_url: Option<String>,
    pub song_count: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistItem {
    pub source: PlatformId,
    pub artist_id: String,
    pub name: String,
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    pub source: PlatformId,
    pub playlist_id: String,
    pub title: String,
    pub creator: Option<String>,
    pub cover_url: Option<String>,
    pub track_count: Option<u32>,
}

/// 歌单详情。
///
/// `tracks` 只是详情接口附带的预览（网易云网页版通常为前 10 首）；
/// 完整顺序以 `track_ids` 为准，上层需要全量曲目时应按它分批取详情。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistDetail {
    pub playlist: Playlist,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub subscribed: bool,
    pub is_private: bool,
    pub creator_id: Option<String>,
    pub play_count: Option<u64>,
    pub track_ids: Vec<String>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MvItem {
    pub source: PlatformId,
    pub mv_id: String,
    pub title: String,
    pub artists: Vec<Artist>,
    pub cover_url: Option<String>,
    pub duration_secs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricHit {
    pub source: PlatformId,
    pub song_id: String,
    pub title: String,
    pub artists: Vec<Artist>,
    /// 命中的歌词片段；平台未返回时为空。
    pub snippet: Option<String>,
}
