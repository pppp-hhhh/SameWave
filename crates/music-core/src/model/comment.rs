//! 评论。
//!
//! 评论属用户生成内容，播放器只做只读展示，不做批量抓取或对外提供。

use super::{Artist, PlatformId};
use serde::{Deserialize, Serialize};

/// 评论列表排序方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommentSort {
    /// 热门评论。
    Hot,
    /// 最新评论。
    New,
}

/// 一条评论。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub source: PlatformId,
    pub comment_id: String,
    /// 评论所属对象（单曲 / 专辑 / 歌单 / MV）。
    pub target_id: String,
    pub user_name: String,
    pub avatar_url: Option<String>,
    pub content: String,
    pub liked_count: u32,
    /// 发布时间（毫秒时间戳）。
    pub time_ms: u64,
    /// 被回复的用户（楼层回复时非空）。
    pub reply_to: Option<String>,
    /// 附带的曲目引用（评论里常带「分享单曲」）。
    pub attached: Option<Artist>,
}
