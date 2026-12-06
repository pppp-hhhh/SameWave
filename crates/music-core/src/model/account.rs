//! 账户与会员状态。

use super::PlatformId;
use serde::{Deserialize, Serialize};

/// 会员状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VipStatus {
    /// 非会员。
    None,
    /// 会员（含各档会员，差异在各平台内部）。
    Vip,
    /// 未知（未登录或接口未返回）。
    Unknown,
}

impl VipStatus {
    /// 是否具备取高音质的资格。
    pub fn can_access_high_quality(&self) -> bool {
        matches!(self, VipStatus::Vip)
    }
}

/// 账户信息。
///
/// 这是「登录之后我是谁、我有什么」，与 auth.rs 的「怎么登录」分开。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub source: PlatformId,
    pub user_id: String,
    pub nickname: String,
    pub avatar_url: Option<String>,
    pub vip: VipStatus,
    /// 歌单数量。
    pub playlist_count: Option<u32>,
    /// 收藏的歌曲数量。
    pub liked_count: Option<u32>,
    /// 关注的歌手数量。
    pub followed_artist_count: Option<u32>,
}
