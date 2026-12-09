//! 酷狗歌单写操作。
//!
//! 新建、加歌、删歌使用明文 JSON；改名/简介/标签、删除歌单和取消收藏
//! 使用云歌单的 AES/RSA 封装。所有请求都要求登录态，失败时显式报错。

use super::client::{now_secs, value_i64, KugouClient};
use super::config::LiveConfig;
use super::crypto::{cloud_decrypt, cloud_decrypt_bytes, cloud_encrypt, rsa_encrypt};
use super::detail;
use super::extract;
use super::playlist;
use super::sign::sign_meta;
use super::ID;
use music_core::{PlatformError, Playlist, Track};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const ENDPOINT_ADD_LIST: &str = "/cloudlist.service/v5/add_list";
pub const ENDPOINT_ADD_SONG: &str = "/cloudlist.service/v6/add_song";
pub const ENDPOINT_DELETE_SONGS: &str = "/v4/delete_songs";
pub const ENDPOINT_DELETE_LIST: &str = "/v2/delete_list";
pub const ENDPOINT_MODIFY_LIST: &str = "/v1/modify_list";

pub const ROUTER_CLOUDLIST: &str = "cloudlist.service.kugou.com";

pub async fn create(
    client: &KugouClient,
    config: &LiveConfig,
    name: &str,
    private: bool,
) -> Result<Playlist, PlatformError> {
    let name = require_text(name, "歌单名称")?;
    let token = require_token(config)?;
    let userid = config.userid.as_deref().unwrap_or("0");
    let clienttime = now_secs();
    let body = json!({
        "userid": userid,
        "token": token,
        "total_ver": 0,
        "name": name,
        "type": 0,
        "source": 1,
        "is_pri": if private { 1 } else { 0 },
        "list_create_userid": userid,
        "list_create_listid": 0,
        "list_create_gid": "",
        "from_shupinmv": 0,
    });
    let params = BTreeMap::from([
        ("last_time".to_string(), clienttime.to_string()),
        ("last_area".to_string(), "gztx".to_string()),
        ("userid".to_string(), userid.to_string()),
        ("token".to_string(), token.to_string()),
    ]);
    let envelope = client.post(ENDPOINT_ADD_LIST, params, &body, None).await?;
    let data = &envelope.data;
    let id = extract::text(data, &["listid", "list_id", "global_collection_id", "gid"])
        .or_else(|| {
            extract::first_object(data).and_then(|object| {
                extract::text(
                    &Value::Object(object.clone()),
                    &["listid", "list_id", "gid"],
                )
            })
        })
        .ok_or_else(|| PlatformError::bad_response(ID, "新建歌单成功但响应没有 listid"))?;

    Ok(Playlist {
        source: ID,
        playlist_id: id,
        title: name.to_string(),
        creator: config.nickname.clone(),
        cover_url: None,
        track_count: Some(0),
    })
}

pub async fn rename(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
    name: &str,
) -> Result<(), PlatformError> {
    modify(
        client,
        config,
        playlist_id,
        json!({ "name": require_text(name, "歌单名称")? }),
    )
    .await
}

pub async fn set_desc(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
    desc: &str,
) -> Result<(), PlatformError> {
    modify(client, config, playlist_id, json!({ "intro": desc })).await
}

pub async fn set_tags(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
    tags: &[String],
) -> Result<(), PlatformError> {
    modify(
        client,
        config,
        playlist_id,
        json!({ "tags": tags.join(",") }),
    )
    .await
}

async fn modify(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
    patch: Value,
) -> Result<(), PlatformError> {
    let token = require_token(config)?;
    let userid = config.userid.as_deref().unwrap_or("0");
    let mut data = serde_json::Map::new();
    data.insert("total_ver".into(), json!(0));
    data.insert("listid".into(), json!(numeric_id(playlist_id)?));
    data.insert("type".into(), json!(0));
    data.insert("sort".into(), json!(0));
    data.insert("tags".into(), json!(""));
    data.insert("intro".into(), json!(""));
    if let Value::Object(patch) = patch {
        data.extend(patch);
    }
    cloud_post(
        client,
        config,
        ENDPOINT_MODIFY_LIST,
        &Value::Object(data),
        token,
        userid,
    )
    .await
    .map(|_| ())
}

pub async fn add_tracks(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
    track_ids: &[String],
) -> Result<(), PlatformError> {
    if track_ids.is_empty() {
        return Ok(());
    }
    let token = require_token(config)?;
    let userid = config.userid.as_deref().unwrap_or("0");
    let clienttime = now_secs();

    let mut resources = Vec::new();
    for id in track_ids {
        let hash = id.trim().to_ascii_lowercase();
        if hash.is_empty() {
            return Err(PlatformError::bad_response(ID, "歌曲 hash 不能为空"));
        }
        let seed = Track {
            source: ID,
            source_id: hash.clone(),
            title: String::new(),
            artists: Vec::new(),
            album: None,
            album_id: None,
            duration_secs: 0,
            cover_url: None,
            credits: Default::default(),
        };
        let meta = detail::song(client, config, &seed).await?;
        let mixsongid = detail::mixsongid(client, config, &meta).await?;
        resources.push(json!({
            "number": 1,
            "name": meta.track.title,
            "hash": hash,
            "size": 0,
            "sort": 0,
            "timelen": 0,
            "bitrate": 0,
            "album_id": meta.album_id.as_deref().and_then(|value| value.parse::<i64>().ok()).unwrap_or(0),
            "mixsongid": mixsongid.parse::<i64>().unwrap_or(0),
        }));
    }

    let body = json!({
        "userid": userid,
        "token": token,
        "listid": playlist_id,
        "list_ver": 0,
        "type": 0,
        "slow_upload": 1,
        "scene": "false;null",
        "data": resources,
    });
    let params = BTreeMap::from([
        ("last_time".to_string(), clienttime.to_string()),
        ("last_area".to_string(), "gztx".to_string()),
        ("userid".to_string(), userid.to_string()),
        ("token".to_string(), token.to_string()),
    ]);
    client
        .post(ENDPOINT_ADD_SONG, params, &body, None)
        .await
        .map(|_| ())
}

pub async fn del_tracks(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
    track_ids: &[String],
) -> Result<(), PlatformError> {
    if track_ids.is_empty() {
        return Ok(());
    }
    let token = require_token(config)?;
    let userid = config.userid.as_deref().unwrap_or("0");
    let targets = track_ids
        .iter()
        .map(|hash| hash.trim().to_ascii_lowercase())
        .collect::<Vec<_>>();
    let values = playlist::raw_track_values(client, config, playlist_id, 0, None).await?;
    let mut fileids = Vec::new();
    for value in values {
        let hash = extract::text(
            &value,
            &["hash", "Hash", "FileHash", "file_hash", "filehash"],
        )
        .unwrap_or_default()
        .to_ascii_lowercase();
        if !targets.iter().any(|target| target == &hash) {
            continue;
        }
        let fileid = extract::text(&value, &["fileid", "FileID", "file_id"])
            .or_else(|| {
                extract::integer(&value, &["fileid", "FileID", "file_id"]).map(|i| i.to_string())
            })
            .ok_or_else(|| {
                PlatformError::bad_response(ID, format!("曲目 {hash} 缺少 fileid，无法从歌单移除"))
            })?;
        fileids.push(json!({ "fileid": fileid.parse::<i64>().unwrap_or(0) }));
    }
    if fileids.is_empty() {
        return Err(PlatformError::unavailable(
            ID,
            "要移除的歌曲不在该歌单中，或上游没有返回 fileid",
        ));
    }

    let body = json!({
        "listid": playlist_id,
        "userid": userid,
        "data": fileids,
        "type": 0,
        "token": token,
        "list_ver": 0,
    });
    client
        .post(
            ENDPOINT_DELETE_SONGS,
            BTreeMap::new(),
            &body,
            Some(ROUTER_CLOUDLIST),
        )
        .await
        .map(|_| ())
}

pub async fn delete(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
    list_type: i64,
) -> Result<(), PlatformError> {
    let token = require_token(config)?;
    let userid = config.userid.as_deref().unwrap_or("0");
    let cipher = cloud_encrypt(&json!({
        "listid": numeric_id(playlist_id)?,
        "total_ver": 0,
        "type": list_type,
    }))?;
    let clienttime = now_secs();
    let params = BTreeMap::from([
        ("clienttime".to_string(), clienttime.to_string()),
        (
            "key".to_string(),
            sign_meta(
                &clienttime.to_string(),
                &config.appid,
                &config.clientver,
                &config.sign_salt,
            ),
        ),
        ("last_area".to_string(), "gztx".to_string()),
        ("clientver".to_string(), config.clientver.clone()),
        ("appid".to_string(), config.appid.clone()),
        ("last_time".to_string(), clienttime.to_string()),
        (
            "p".to_string(),
            rsa_encrypt(
                &json!({"aes": cipher.key.clone(), "uid": userid, "token": token}),
                config,
            )?,
        ),
    ]);
    let bytes = client
        .post_raw_exact_at(
            &config.base_url,
            ENDPOINT_DELETE_LIST,
            params,
            cipher.ciphertext_base64.as_bytes(),
            "application/json;charset=utf-8",
            Some(ROUTER_CLOUDLIST),
        )
        .await?;
    let text = String::from_utf8_lossy(&bytes);
    let value = cloud_decrypt(&text, &cipher.key)?;
    ensure_write_ok(&value)
}

pub async fn subscribe(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
) -> Result<(), PlatformError> {
    let token = require_token(config)?;
    let userid = config.userid.as_deref().unwrap_or("0");
    let detail = playlist::detail(client, config, playlist_id).await?;
    let creator = detail
        .creator_id
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| PlatformError::bad_response(ID, "歌单详情缺少创建者 id，无法收藏"))?;
    let body = json!({
        "userid": userid,
        "token": token,
        "total_ver": 0,
        "name": detail.playlist.title,
        "type": 1,
        "source": 1,
        "is_pri": 0,
        "list_create_userid": creator,
        "list_create_listid": numeric_id(playlist_id).unwrap_or(0),
        "list_create_gid": playlist_id,
        "from_shupinmv": 0,
    });
    client
        .post(ENDPOINT_ADD_LIST, BTreeMap::new(), &body, None)
        .await
        .map(|_| ())
}

async fn cloud_post(
    client: &KugouClient,
    config: &LiveConfig,
    path: &str,
    data: &Value,
    token: &str,
    userid: &str,
) -> Result<Value, PlatformError> {
    let cipher = cloud_encrypt(data)?;
    let clienttime = now_secs();
    let params = BTreeMap::from([
        ("appid".to_string(), config.appid.clone()),
        ("clientver".to_string(), config.clientver.clone()),
        ("mid".to_string(), config.device.mid.clone()),
        ("clienttime".to_string(), clienttime.to_string()),
        (
            "key".to_string(),
            sign_meta(
                &clienttime.to_string(),
                &config.appid,
                &config.clientver,
                &config.sign_salt,
            ),
        ),
        ("dfid".to_string(), config.device.dfid.clone()),
        (
            "p".to_string(),
            rsa_encrypt(
                &json!({"aes": cipher.key.clone(), "uid": userid, "token": token}),
                config,
            )?,
        ),
    ]);
    let bytes = client
        .post_raw_exact_at(
            &config.base_url,
            path,
            params,
            &cipher.ciphertext,
            "application/json;charset=utf-8",
            Some(ROUTER_CLOUDLIST),
        )
        .await?;
    let value = cloud_decrypt_bytes(&bytes, &cipher.key)?;
    ensure_write_ok(&value)?;
    Ok(value)
}

fn ensure_write_ok(value: &Value) -> Result<(), PlatformError> {
    let status = value.get("status").and_then(value_i64);
    let error_code = value
        .get("error_code")
        .or_else(|| value.get("errcode"))
        .and_then(value_i64)
        .unwrap_or(0);
    if error_code != 0 || !matches!(status, None | Some(1 | 200)) {
        let message = value
            .get("error_msg")
            .or_else(|| value.get("error"))
            .or_else(|| value.get("msg"))
            .and_then(Value::as_str)
            .unwrap_or("上游返回失败");
        return Err(PlatformError::bad_response(
            ID,
            format!("歌单写操作失败（status={status:?} error_code={error_code}: {message}）"),
        ));
    }
    Ok(())
}

fn require_token(config: &LiveConfig) -> Result<&str, PlatformError> {
    config
        .token
        .as_deref()
        .filter(|token| !token.trim().is_empty())
        .ok_or(PlatformError::Unauthorized { platform: ID })
}

fn require_text<'a>(value: &'a str, label: &str) -> Result<&'a str, PlatformError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(PlatformError::bad_response(ID, format!("{label}不能为空")));
    }
    Ok(value)
}

fn numeric_id(value: &str) -> Result<i64, PlatformError> {
    value
        .trim()
        .strip_prefix("list:")
        .unwrap_or(value.trim())
        .parse()
        .map_err(|_| {
            PlatformError::bad_response(ID, format!("云歌单操作需要数字 listid，收到 {value}"))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_list_id_is_required() {
        assert_eq!(numeric_id("123").unwrap(), 123);
        assert!(numeric_id("abc").is_err());
    }
}
