//! QQ 社区 Web 个人账号。
//!
//! 登录态下聚合：
//! - `music.UserInfo.userInfoServer/GetLoginUserInfo`：昵称与头像；
//! - `VipLogin.VipLoginInter/vip_login_base`：会员状态；
//! - `music.musicasset.PlaylistBaseRead/GetPlaylistByUin`：歌单数与“我喜欢”数量；
//! - `music.concern.RelationList/GetFollowSingerList`：关注歌手数。

use super::client::{comm, QqClient};
use super::dto::{FollowSingerData, LoginUserData, VipData};
use super::playlist;
use super::{LOGIN_METHOD, LOGIN_MODULE};
use crate::qq::ID;
use music_core::{Account, PlatformError, VipStatus};
use serde_json::{json, Value};

pub const VIP_MODULE: &str = "VipLogin.VipLoginInter";
pub const VIP_METHOD: &str = "vip_login_base";
pub const FOLLOW_MODULE: &str = "music.concern.RelationList";
pub const FOLLOW_METHOD: &str = "GetFollowSingerList";

pub async fn account(client: &QqClient) -> Result<Account, PlatformError> {
    let auth = &client.config().auth;
    if !auth.is_logged_in() {
        return Err(PlatformError::Unauthorized { platform: ID });
    }

    let profile = fetch_profile(client).await?;
    let vip = match fetch_vip(client).await {
        Ok(vip) => vip,
        Err(PlatformError::Unauthorized { .. }) => {
            return Err(PlatformError::Unauthorized { platform: ID })
        }
        Err(_) => VipStatus::Unknown,
    };

    let (playlist_total, playlists) = match playlist::user_playlist_records(client).await {
        Ok((total, playlists)) => (Some(total), playlists),
        Err(PlatformError::Unauthorized { .. }) => {
            return Err(PlatformError::Unauthorized { platform: ID })
        }
        Err(_) => (None, Vec::new()),
    };
    let liked_count = playlists
        .iter()
        .find(|record| record.dirid == playlist::LIKED_DIRID)
        .and_then(|record| u32::try_from(record.song_count).ok());
    let followed_artist_count = fetch_follow_total(client).await.ok();

    let nickname = if profile.nick.trim().is_empty() {
        auth.uin().unwrap_or_else(|| "QQ音乐用户".to_string())
    } else {
        profile.nick.trim().to_string()
    };
    let avatar_url = (!profile.logo.trim().is_empty()).then(|| profile.logo.trim().to_string());

    Ok(Account {
        source: ID,
        user_id: auth.uin().unwrap_or_default().to_string(),
        nickname,
        avatar_url,
        vip,
        playlist_count: playlist_total.and_then(|total| u32::try_from(total).ok()),
        liked_count,
        followed_artist_count,
    })
}

async fn fetch_profile(client: &QqClient) -> Result<super::dto::LoginUserInfo, PlatformError> {
    let body = json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": LOGIN_MODULE,
            "method": LOGIN_METHOD,
            "param": {}
        }
    });
    let data = post_data(client, &body, "个人资料").await?;
    let data: LoginUserData =
        serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("个人资料结构异常: {error}"),
        })?;
    data.info.ok_or_else(|| PlatformError::BadResponse {
        platform: ID,
        message: "个人资料缺少 info".into(),
    })
}

/// 登录检查响应的昵称；结构不符合预期时返回 `None`，由调用方回退到 UIN。
pub(super) fn profile_nickname(block: &Value) -> Option<String> {
    let data = block.get("data")?.clone();
    let data: LoginUserData = serde_json::from_value(data).ok()?;
    let nick = data.info?.nick.trim().to_string();
    (!nick.is_empty()).then_some(nick)
}

pub(super) async fn fetch_vip(client: &QqClient) -> Result<VipStatus, PlatformError> {
    let body = json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": VIP_MODULE,
            "method": VIP_METHOD,
            "param": {}
        }
    });
    let data = post_data(client, &body, "会员信息").await?;
    let data: VipData =
        serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("会员信息结构异常: {error}"),
        })?;
    Ok(
        if data.svip > 0 || data.identity.vip > 0 || data.identity.huge_vip > 0 {
            VipStatus::Vip
        } else {
            VipStatus::None
        },
    )
}

async fn fetch_follow_total(client: &QqClient) -> Result<u32, PlatformError> {
    let auth = &client.config().auth;
    let host_uin = auth
        .euin()
        .or_else(|| auth.uin())
        .unwrap_or_else(|| "0".to_string());
    let body = json!({
        "comm": comm(auth),
        "req_0": {
            "module": FOLLOW_MODULE,
            "method": FOLLOW_METHOD,
            "param": { "HostUin": host_uin, "From": 0, "Size": 1 }
        }
    });
    let data = post_data(client, &body, "关注歌手").await?;
    let data: FollowSingerData =
        serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("关注歌手结构异常: {error}"),
        })?;
    u32::try_from(data.total.max(0)).map_err(|_| PlatformError::BadResponse {
        platform: ID,
        message: "关注歌手数量超出范围".into(),
    })
}

async fn post_data(client: &QqClient, body: &Value, feature: &str) -> Result<Value, PlatformError> {
    let value = client.post(body).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    block
        .get("data")
        .cloned()
        .ok_or_else(|| PlatformError::BadResponse {
            platform: ID,
            message: format!("{feature}响应缺少 data"),
        })
}
