//! 专辑详情。

use super::{Album, Track};
use serde::{Deserialize, Serialize};

/// 专辑详情：搜索命中的精简 `Album` + 简介、发行信息与曲目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlbumDetail {
    pub album: Album,
    pub aliases: Vec<String>,
    pub description: Option<String>,
    /// 发行时间（毫秒时间戳）。
    pub publish_time_ms: Option<u64>,
    pub company: Option<String>,
    pub tracks: Vec<Track>,
}
