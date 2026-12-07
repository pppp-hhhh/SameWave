//! 网易云网页版账号、喜欢列表与红心。
//!
//! 账号入口 `GET /api/nuser/account/get` 只提供身份与会员字段；歌单数、关注数
//! 与喜欢数来自不同的网页接口。统计接口失败时只把对应字段留空，不让整个
//! 账号页失败；身份或登录态缺失则明确返回 `Unauthorized`。

use super::client::{ensure_ok, WebClient};
use super::dto::{
    AccountResponse, ArtistSublistResponse, LikedIdsResponse, SimpleCodeResponse,
    WebUserDetailResponse,
};
use super::playlist;
use crate::netease::ID;
use music_core::{Account, PlatformError, Track, VipStatus};

pub const ENDPOINT_ACCOUNT: &str = "/api/nuser/account/get";
pub const ENDPOINT_USER_DETAIL: &str = "/api/v1/user/detail";
pub const ENDPOINT_LIKED_IDS: &str = "/api/song/like/get";
pub const ENDPOINT_LIKE: &str = "/api/song/like";
pub const ENDPOINT_ARTIST_SUBLIST: &str = "/api/artist/sublist";

pub fn build_user_detail_path(uid: &str) -> String {
    format!("{ENDPOINT_USER_DETAIL}/{uid}")
}

pub fn build_liked_ids_params(uid: &str) -> Vec<(String, String)> {
    vec![("uid".to_string(), uid.to_string())]
}

pub fn build_artist_sublist_params() -> Vec<(String, String)> {
    vec![
        ("limit".to_string(), "1".to_string()),
        ("offset".to_string(), "0".to_string()),
    ]
}

pub fn build_like_params(
    track_id: &str,
    uid: &str,
    liked: bool,
    csrf: &str,
) -> Vec<(String, String)> {
    vec![
        ("trackId".to_string(), track_id.to_string()),
        ("userid".to_string(), uid.to_string()),
        (
            "like".to_string(),
            if liked { "true" } else { "false" }.to_string(),
        ),
        ("csrf_token".to_string(), csrf.to_string()),
    ]
}

/// 取当前登录账号的 uid；不发第二次账号请求。
async fn account_response(client: &WebClient) -> Result<AccountResponse, PlatformError> {
    if !client.is_logged_in() {
        return Err(PlatformError::Unauthorized { platform: ID });
    }
    let response: AccountResponse = client.get_json(ENDPOINT_ACCOUNT, &[]).await?;
    if response.code == Some(301) {
        return Err(PlatformError::Unauthorized { platform: ID });
    }
    ensure_ok(response.code, &response.message)?;
    Ok(response)
}

fn uid_from_response(response: &AccountResponse) -> Option<String> {
    response
        .profile
        .as_ref()
        .and_then(|profile| profile.user_id.as_ref())
        .or_else(|| {
            response
                .account
                .as_ref()
                .and_then(|account| account.id.as_ref())
        })
        .map(|id| id.as_string())
        .filter(|id| !id.trim().is_empty())
}

pub async fn account_uid(client: &WebClient) -> Result<String, PlatformError> {
    let response = account_response(client).await?;
    uid_from_response(&response).ok_or(PlatformError::Unauthorized { platform: ID })
}

pub async fn account(client: &WebClient) -> Result<Account, PlatformError> {
    let response = account_response(client).await?;
    let uid = uid_from_response(&response).ok_or(PlatformError::Unauthorized { platform: ID })?;
    let profile = response.profile.as_ref();
    let account = response.account.as_ref();

    let nickname = profile
        .and_then(|profile| profile.nickname.clone())
        .or_else(|| account.and_then(|account| account.nickname.clone()))
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| uid.clone());
    let avatar_url = profile
        .and_then(|profile| profile.avatar_url.clone())
        .or_else(|| account.and_then(|account| account.avatar_url.clone()))
        .map(|url| url.trim().to_string())
        .filter(|url| !url.is_empty());
    let vip_type = account
        .and_then(|account| account.vip_type)
        .or_else(|| profile.and_then(|profile| profile.vip_type));
    let vip = match vip_type {
        Some(value) if value > 0 => VipStatus::Vip,
        Some(_) => VipStatus::None,
        None => VipStatus::Unknown,
    };

    let (detail, liked_ids, followed_artist_count) = tokio::join!(
        fetch_user_detail(client, &uid),
        fetch_liked_ids(client, &uid),
        fetch_followed_artist_count(client),
    );

    let detail_profile = detail
        .as_ref()
        .ok()
        .and_then(|response| response.profile.as_ref());
    let playlist_count = detail_profile
        .and_then(|profile| profile.playlist_count)
        .or_else(|| profile.and_then(|profile| profile.playlist_count));
    let liked_count = liked_ids
        .ok()
        .map(|ids| ids.len().min(u32::MAX as usize) as u32);

    Ok(Account {
        source: ID,
        user_id: uid,
        nickname,
        avatar_url,
        vip,
        playlist_count,
        liked_count,
        followed_artist_count: followed_artist_count.ok(),
    })
}

async fn fetch_user_detail(
    client: &WebClient,
    uid: &str,
) -> Result<WebUserDetailResponse, PlatformError> {
    let response: WebUserDetailResponse =
        client.get_json(&build_user_detail_path(uid), &[]).await?;
    ensure_ok(response.code, &response.message)?;
    Ok(response)
}

async fn fetch_liked_ids(client: &WebClient, uid: &str) -> Result<Vec<String>, PlatformError> {
    let response: LikedIdsResponse = client
        .get_json(ENDPOINT_LIKED_IDS, &build_liked_ids_params(uid))
        .await?;
    ensure_ok(response.code, &response.message)?;
    Ok(response
        .ids
        .iter()
        .map(|id| id.as_string())
        .filter(|id| !id.trim().is_empty())
        .collect())
}

async fn fetch_followed_artist_count(client: &WebClient) -> Result<u32, PlatformError> {
    let response: ArtistSublistResponse = client
        .get_json(ENDPOINT_ARTIST_SUBLIST, &build_artist_sublist_params())
        .await?;
    ensure_ok(response.code, &response.message)?;
    response
        .count
        .ok_or_else(|| PlatformError::bad_response(ID, "关注歌手列表缺少 count"))
}

pub async fn liked_song_ids(client: &WebClient) -> Result<Vec<String>, PlatformError> {
    let uid = account_uid(client).await?;
    // 网页播放器显示的是“我喜欢的音乐”歌单顺序，`/api/song/like/get`
    // 不保证同序。优先走歌单详情，旧接口只作为兼容回退。
    match playlist::liked_track_ids(client, &uid).await {
        Ok(Some(ids)) => Ok(ids),
        Ok(None) | Err(_) => fetch_liked_ids(client, &uid).await,
    }
}

pub async fn liked_songs(
    client: &WebClient,
    offset: usize,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let ids = liked_song_ids(client).await?;
    if offset >= ids.len() {
        return Ok(Vec::new());
    }
    let end = offset.saturating_add(limit).min(ids.len());
    playlist::tracks_by_ids(client, &ids[offset..end]).await
}

pub async fn set_liked(
    client: &WebClient,
    track_id: &str,
    liked: bool,
) -> Result<(), PlatformError> {
    let track_id = track_id.trim();
    if track_id.is_empty() {
        return Err(PlatformError::bad_response(ID, "歌曲 id 不能为空"));
    }
    let uid = account_uid(client).await?;
    let csrf = client.csrf_token()?;
    let response: SimpleCodeResponse = client
        .post_form_json(
            ENDPOINT_LIKE,
            &build_like_params(track_id, &uid, liked, &csrf),
        )
        .await?;
    ensure_ok(response.code, &response.message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_form_uses_web_parameter_names() {
        let params = build_like_params("186016", "99", true, "csrf");
        assert_eq!(
            params,
            vec![
                ("trackId".into(), "186016".into()),
                ("userid".into(), "99".into()),
                ("like".into(), "true".into()),
                ("csrf_token".into(), "csrf".into()),
            ]
        );
    }
}
