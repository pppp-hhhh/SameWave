//! MV 详情与播放直链。

use super::MvItem;
use serde::{Deserialize, Serialize};

/// MV 详情：搜索命中的精简 `MvItem` + 简介、发行信息、互动数据与可用清晰度。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MvDetail {
    pub mv: MvItem,
    pub description: Option<String>,
    /// 网页接口直接返回 `YYYY-MM-DD` 字符串。
    pub publish_date: Option<String>,
    pub play_count: Option<u64>,
    pub subscribed_count: Option<u64>,
    pub share_count: Option<u64>,
    pub comment_count: Option<u64>,
    /// 上游 `brs` 中的清晰度与文件大小，按返回顺序保存。
    pub qualities: Vec<MvQuality>,
}

/// MV 的一个可选清晰度。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MvQuality {
    /// 视频码率档位，网页接口用 240 / 480 / 720 / 1080 表示清晰度。
    pub br: u32,
    /// 文件大小（字节）；上游可能不提供。
    pub size: Option<u64>,
}

/// MV 播放直链。
///
/// 与音频 `PlayUrl` 分开：MV 的 `br` 是视频清晰度，不是音乐音质档位。
/// 直链同样短时效，不可持久化。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MvPlayUrl {
    pub url: String,
    /// 实际返回的清晰度；请求 2160 时上游可能降级到 1080。
    pub br: u32,
    pub size: Option<u64>,
    pub expires_in: Option<u64>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
}
