//! 排行榜。

use super::{PlatformId, Track};
use serde::{Deserialize, Serialize};

/// 一个榜单。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankingBoard {
    pub source: PlatformId,
    pub board_id: String,
    pub name: String,
    pub cover_url: Option<String>,
    pub description: Option<String>,
    /// 更新频率说明（如「每日更新」）。
    pub update_frequency: Option<String>,
    /// 榜单曲目；列表接口通常只给前 N 首，需要时再拉详情。
    pub tracks: Vec<Track>,
}
