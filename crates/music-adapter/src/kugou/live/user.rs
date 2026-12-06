//! 酷狗账号信息。
//!
//! 详情接口需要额外的 RSA 参数，当前读取登录会话已有的昵称/userid，并用
//! 会员接口补充在线会员状态。账号 token 不写入日志，也不进入 Debug 输出。

use super::client::{now_secs, value_i64, KugouClient};
use super::config::LiveConfig;
use super::crypto::{cloud_decrypt, cloud_decrypt_bytes, cloud_encrypt, rsa_raw_encrypt};
use super::extract;
use super::ID;
use music_core::{Account, ArtistItem, PlatformError, Track, VipStatus};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const ENDPOINT_VIP: &str = "/v1/get_union_vip";
pub const ENDPOINT_PROFILE: &str = "/v3/get_my_info";
pub const ENDPOINT_HISTORY: &str = "/playhistory/v1/get_songs";
pub const ENDPOINT_FOLLOWS: &str = "/v4/follow_list";
pub const ENDPOINT_FANS: &str = "/v2/fans_list";
pub const ENDPOINT_CLOUD: &str = "/v1/get_list";

/// 账号资料。只包含展示字段，不包含 token。
#[derive(Debug, Clone, Serialize)]
pub struct UserProfile {
    pub source: music_core::PlatformId,
    pub user_id: String,
    pub nickname: String,
    pub avatar_url: Option<String>,
    pub signature: Option<String>,
    pub level: Option<u32>,
    pub follow_count: Option<u32>,
    pub fans_count: Option<u32>,
    pub followed_artist_count: Option<u32>,
}

/// 用户关注/粉丝列表里的一条用户。
#[derive(Debug, Clone, Serialize)]
pub struct KugouUser {
    pub user_id: String,
    pub nickname: String,
    pub avatar_url: Option<String>,
}

pub async fn account(client: &KugouClient, config: &LiveConfig) -> Result<Account, PlatformError> {
    if config
        .token
        .as_deref()
        .map_or(true, |token| token.trim().is_empty())
    {
        return Err(PlatformError::Unauthorized { platform: ID });
    }

    let mut vip = local_vip(config).unwrap_or(VipStatus::Unknown);
    let params = BTreeMap::from([("busi_type".to_string(), "concept".to_string())]);
    match client
        .get_at(&config.vip_base_url, ENDPOINT_VIP, params, None)
        .await
    {
        Ok(envelope) => {
            let data = &envelope.data;
            tracing::debug!(
                vip_type = ?data.get("vip_type"),
                user_type = ?data.get("user_type"),
                svip_level = ?data.get("svip_level"),
                vip_end_time = ?data.get("vip_end_time"),
                su_vip_end_time = ?data.get("su_vip_end_time"),
                "酷狗会员状态"
            );
            // 顶层 `is_vip` / `vip_type` 是当前主站会员状态；`busi_vip[]`
            // 可能只保留已过期的概念版赠送记录，不能优先拿它判断。
            let status = vip_flag(data)
                .or_else(|| first_object(data).and_then(vip_flag))
                .map(vip_status);
            if let Some(status) = status {
                vip = status;
            }
        }
        Err(PlatformError::Unauthorized { .. }) => {
            // 会员接口返回 20017 / 20018 只说明在线刷新失败，不应让整个账号页
            // 失败；昵称、userid 仍来自本地会话，会员状态标记为未知或沿用本地值。
            tracing::debug!("酷狗会员接口返回登录态失效，保留本地会员状态");
        }
        Err(error) => {
            tracing::debug!(error = %error, "酷狗会员状态刷新失败，保留本地会员状态");
        }
    }
    let profile = fetch_profile(client, config).await.ok();
    let (playlist_count, liked_count) = if config.sign_salt.trim().is_empty() {
        (None, None)
    } else {
        match super::playlist::my_playlists(client, config, None, 0).await {
            Ok(playlists) => {
                let liked = playlists
                    .iter()
                    .find(|playlist| is_liked_playlist(&playlist.title))
                    .and_then(|playlist| playlist.track_count);
                (u32::try_from(playlists.len()).ok(), liked)
            }
            Err(error) => {
                tracing::debug!(error = %error, "酷狗我的歌单读取失败，账号页保留未知统计");
                (None, None)
            }
        }
    };

    let followed_artist_count = match profile
        .as_ref()
        .and_then(|profile| profile.followed_artist_count)
    {
        Some(count) => Some(count),
        None => match fetch_followed_artists(client, config, 1).await {
            Ok((artists, _)) => u32::try_from(artists.len()).ok(),
            Err(_) => None,
        },
    };
    Ok(Account {
        source: ID,
        user_id: profile
            .as_ref()
            .map(|profile| profile.user_id.clone())
            .or_else(|| config.userid.clone())
            .unwrap_or_default(),
        nickname: profile
            .as_ref()
            .map(|profile| profile.nickname.clone())
            .or_else(|| config.nickname.clone())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "酷狗用户".into()),
        avatar_url: profile
            .as_ref()
            .and_then(|profile| profile.avatar_url.clone()),
        vip,
        playlist_count,
        liked_count,
        followed_artist_count,
    })
}

pub async fn fetch_profile(
    client: &KugouClient,
    config: &LiveConfig,
) -> Result<UserProfile, PlatformError> {
    let token = require_token(config)?;
    let userid = config.userid.as_deref().unwrap_or("0");
    let clienttime = now_secs();
    let p = rsa_raw_encrypt(
        &json!({"token": token, "clienttime": clienttime}).to_string(),
        config,
    )?;
    let body = json!({
        "visit_time": clienttime,
        "usertype": 1,
        "p": p,
        "userid": userid,
    });
    let params = BTreeMap::from([("plat".to_string(), "1".to_string())]);
    let envelope = client
        .post_at(
            &config.user_base_url,
            ENDPOINT_PROFILE,
            params,
            &body,
            Some("usercenter.kugou.com"),
        )
        .await?;
    let value = extract::first_object(&envelope.data)
        .map(|value| Value::Object(value.clone()))
        .unwrap_or(envelope.data);
    let mut profile = UserProfile {
        source: ID,
        user_id: extract::text(&value, &["userid", "user_id", "uid"])
            .unwrap_or_else(|| userid.to_string()),
        nickname: extract::text(&value, &["nickname", "user_name", "username"])
            .unwrap_or_else(|| config.nickname.clone().unwrap_or_else(|| "酷狗用户".into())),
        avatar_url: extract::cover_url(&value, &["pic", "avatar", "user_pic", "headimg", "img"]),
        signature: extract::text(&value, &["signature", "sign", "intro"]),
        level: extract::integer(&value, &["level", "grade", "user_level"])
            .and_then(|value| u32::try_from(value).ok()),
        follow_count: extract::integer(&value, &["follow_count", "follows", "follow_num"])
            .and_then(|value| u32::try_from(value).ok()),
        fans_count: extract::integer(&value, &["fans_count", "fans", "fans_num"])
            .and_then(|value| u32::try_from(value).ok()),
        followed_artist_count: extract::integer(
            &value,
            &["follow_artist_count", "artist_count", "singer_count"],
        )
        .and_then(|value| u32::try_from(value).ok()),
    };
    if profile.followed_artist_count.is_none() {
        if let Ok((artists, _)) = fetch_followed_artists(client, config, 1).await {
            profile.followed_artist_count = u32::try_from(artists.len()).ok();
        }
    }
    Ok(profile)
}

/// 听歌历史。`limit=0` 返回空。
pub async fn history(
    client: &KugouClient,
    config: &LiveConfig,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let token = require_token(config)?;
    let userid = config.userid.as_deref().unwrap_or("0");
    let body = json!({
        "token": token,
        "userid": userid,
        "source_classify": "app",
        "to_subdivide_sr": 1,
    });
    let envelope = client
        .post_at(
            &config.base_url,
            ENDPOINT_HISTORY,
            BTreeMap::new(),
            &body,
            None,
        )
        .await?;
    Ok(tracks_from(&envelope.data, limit))
}

/// 云盘曲目。
pub async fn cloud_tracks(
    client: &KugouClient,
    config: &LiveConfig,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let token = require_token(config)?;
    let userid = config.userid.as_deref().unwrap_or("0");
    let cipher = cloud_encrypt(&json!({
        "page": 1,
        "pagesize": limit.min(100),
        "getkmr": 1,
    }))?;
    let clienttime = now_secs();
    let params = BTreeMap::from([
        ("clienttime".to_string(), clienttime.to_string()),
        ("mid".to_string(), config.device.mid.clone()),
        (
            "key".to_string(),
            super::sign::sign_meta(
                &clienttime.to_string(),
                &config.appid,
                &config.clientver,
                &config.sign_salt,
            ),
        ),
        ("clientver".to_string(), config.clientver.clone()),
        ("appid".to_string(), config.appid.clone()),
        (
            "p".to_string(),
            super::crypto::rsa_encrypt(
                &json!({"aes": cipher.key.clone(), "uid": userid, "token": token}),
                config,
            )?,
        ),
    ]);
    let bytes = client
        .post_raw_exact_at(
            &config.cloud_base_url,
            ENDPOINT_CLOUD,
            params,
            cipher.ciphertext_base64.as_bytes(),
            "application/json;charset=utf-8",
            None,
        )
        .await?;
    let text = String::from_utf8_lossy(&bytes);
    let value =
        cloud_decrypt(&text, &cipher.key).or_else(|_| cloud_decrypt_bytes(&bytes, &cipher.key))?;
    Ok(tracks_from(&value, limit))
}

/// 关注的歌手。第二个返回值表示是否还有下一页。
pub async fn fetch_followed_artists(
    client: &KugouClient,
    config: &LiveConfig,
    page: usize,
) -> Result<(Vec<ArtistItem>, bool), PlatformError> {
    let token = require_token(config)?;
    let userid = config.userid.as_deref().unwrap_or("0");
    let clienttime = now_secs();
    let p = rsa_raw_encrypt(
        &json!({"clienttime": clienttime, "token": token}).to_string(),
        config,
    )?;
    let body = json!({
        "merge": 2,
        "need_iden_type": 1,
        "ext_params": "k_pic,jumptype,singerid,score",
        "userid": userid,
        "type": 0,
        "id_type": 0,
        "p": p,
        "page": page,
    });
    let params = BTreeMap::from([("plat".to_string(), "1".to_string())]);
    let envelope = client
        .post_at(
            &config.relation_base_url,
            ENDPOINT_FOLLOWS,
            params,
            &body,
            Some("relationuser.kugou.com"),
        )
        .await?;
    let total = extract::integer(&envelope.data, &["total", "count"]);
    let mut artists = Vec::new();
    for object in extract::objects(&envelope.data) {
        let value = Value::Object(object.clone());
        let Some(id) = extract::text(&value, &["singerid", "author_id", "userid", "id"]) else {
            continue;
        };
        let Some(name) = extract::text(&value, &["singer_name", "author_name", "nickname", "name"])
        else {
            continue;
        };
        if artists
            .iter()
            .any(|artist: &ArtistItem| artist.artist_id == id)
        {
            continue;
        }
        artists.push(ArtistItem {
            source: ID,
            artist_id: id,
            name,
            cover_url: extract::cover_url(&value, &["k_pic", "pic", "avatar", "img"]),
        });
    }
    let more = total.is_some_and(|total| page as i64 * 30 < total);
    Ok((artists, more))
}

/// 粉丝列表。
pub async fn fans(
    client: &KugouClient,
    config: &LiveConfig,
    limit: usize,
) -> Result<Vec<KugouUser>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let token = require_token(config)?;
    let userid = config.userid.as_deref().unwrap_or("0");
    let clienttime = now_secs();
    let p = rsa_raw_encrypt(
        &json!({"clienttime": clienttime, "token": token}).to_string(),
        config,
    )?;
    let body = json!({
        "userid": userid,
        "dfid": config.device.dfid,
        "plat": 1,
        "nickimg": 1,
        "appid": config.appid,
        "clientver": config.clientver,
        "mid": config.device.mid,
        "clienttime": clienttime,
        "key": super::sign::sign_meta(&clienttime.to_string(), &config.appid, &config.clientver, &config.sign_salt),
        "p": p,
    });
    let params = BTreeMap::from([("dfid".to_string(), config.device.dfid.clone())]);
    let envelope = client
        .post_raw_exact_at(
            &config.relation_base_url,
            ENDPOINT_FANS,
            params,
            body.to_string().as_bytes(),
            "application/json;charset=utf-8",
            None,
        )
        .await?;
    let value: Value = serde_json::from_slice(&envelope)
        .map_err(|_| PlatformError::bad_response(ID, "粉丝列表响应不是 JSON"))?;
    let mut users = Vec::new();
    for object in extract::objects(&value) {
        let value = Value::Object(object.clone());
        let Some(id) = extract::text(&value, &["userid", "user_id", "uid"]) else {
            continue;
        };
        let Some(nickname) = extract::text(&value, &["nickname", "user_name", "name"]) else {
            continue;
        };
        users.push(KugouUser {
            user_id: id,
            nickname,
            avatar_url: extract::cover_url(&value, &["pic", "avatar", "user_pic", "img"]),
        });
        if users.len() >= limit {
            break;
        }
    }
    Ok(users)
}

fn tracks_from(data: &Value, limit: usize) -> Vec<Track> {
    let mut seen = std::collections::BTreeSet::new();
    extract::song_objects(data)
        .into_iter()
        .filter_map(|object| extract::song_track(&Value::Object(object.clone())))
        .filter(|track| seen.insert(track.source_id.clone()))
        .take(limit)
        .collect()
}

fn require_token(config: &LiveConfig) -> Result<&str, PlatformError> {
    config
        .token
        .as_deref()
        .filter(|token| !token.trim().is_empty())
        .ok_or(PlatformError::Unauthorized { platform: ID })
}

fn is_liked_playlist(title: &str) -> bool {
    matches!(title.trim(), "我喜欢" | "我喜欢听的歌" | "我喜欢的音乐")
}

fn local_vip(config: &LiveConfig) -> Option<VipStatus> {
    if config
        .vip_token
        .as_deref()
        .is_some_and(|token| !token.trim().is_empty())
        || config
            .vip_type
            .as_deref()
            .and_then(|value| value.trim().parse::<i64>().ok())
            .is_some_and(|value| value > 0)
    {
        Some(VipStatus::Vip)
    } else {
        None
    }
}
fn vip_status(value: bool) -> VipStatus {
    if value {
        VipStatus::Vip
    } else {
        VipStatus::None
    }
}

fn first_object(value: &Value) -> Option<&Value> {
    match value {
        Value::Object(map) => {
            for key in ["info", "data", "busi_vip", "vip_info"] {
                if let Some(found) = map.get(key).and_then(first_object) {
                    return Some(found);
                }
            }
            Some(value)
        }
        Value::Array(items) => items.iter().find(|item| item.is_object()),
        _ => None,
    }
}

fn vip_flag(value: &Value) -> Option<bool> {
    for key in ["is_vip", "isVip", "vip", "svip"] {
        if let Some(value) = value.get(key).and_then(bool_value) {
            return Some(value);
        }
    }
    value
        .get("vip_type")
        .or_else(|| value.get("vipType"))
        .and_then(value_i64)
        .map(|value| value > 0)
        .or_else(|| {
            value
                .get("user_type")
                .and_then(value_i64)
                .map(|value| value > 0)
        })
}

fn bool_value(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(value) => Some(*value),
        Value::Number(value) => value.as_i64().map(|value| value > 0),
        Value::String(value) => match value.trim() {
            "1" | "true" | "True" => Some(true),
            "0" | "false" | "False" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn top_level_membership_wins_over_expired_busi_vip() {
        let data = json!({
            "busi_vip": [
                {"busi_type": "concept", "is_vip": 0, "product_type": "tvip"},
                {"busi_type": "concept", "is_vip": 0, "product_type": "svip"}
            ],
            "is_vip": 1,
            "user_type": 13,
            "vip_type": 6,
            "vip_end_time": "2027-01-05 19:42:22"
        });

        assert_eq!(
            vip_flag(&data).or_else(|| first_object(&data).and_then(vip_flag)),
            Some(true)
        );
    }

    #[test]
    fn non_member_response_stays_none() {
        let data = json!({"is_vip": 0, "user_type": 0, "vip_type": 0});
        assert_eq!(vip_flag(&data), Some(false));
    }

    #[test]
    fn nested_busi_vip_is_used_when_top_level_flag_is_missing() {
        let data = json!({"busi_vip": [{"is_vip": 1, "product_type": "svip"}]});
        assert_eq!(
            vip_flag(&data).or_else(|| first_object(&data).and_then(vip_flag)),
            Some(true)
        );
    }
}
