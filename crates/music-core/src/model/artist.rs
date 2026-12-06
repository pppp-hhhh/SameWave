//! 歌手详情。

use super::{Album, ArtistItem, Track};
use serde::{Deserialize, Serialize};

/// 歌手详情：搜索命中的精简 `ArtistItem` + 简介、统计、热门歌曲与专辑。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistDetail {
    pub artist: ArtistItem,
    pub aliases: Vec<String>,
    pub description: Option<String>,
    pub followed: bool,
    pub music_count: Option<u32>,
    pub album_count: Option<u32>,
    pub mv_count: Option<u32>,
    /// 热门歌曲；网页接口最多返回 50 首。
    pub hot_songs: Vec<Track>,
    /// 热门歌曲是否被上游截断。
    pub hot_songs_more: bool,
    /// 热门专辑，按网页接口返回顺序。
    pub albums: Vec<Album>,
    /// 专辑列表是否还有下一页。
    pub albums_more: bool,
}
