//! QQ 音乐“我喜欢”读取与红心写入。
//!
//! 红心写入复用 `PlaylistDetailWrite/AddSonglist|DelSonglist` 的
//! `dirId=201`；状态查询走 `music.musicasset.SongFavRead/IsSongFanByMid`。
//! 写入后必须读回确认，不能只凭 `code=0` 报成功。

use super::client::{comm, QqClient};
use super::playlist_write;
use crate::qq::ID;
use music_core::PlatformError;
use serde_json::{json, Value};

pub const FAV_MODULE: &str = "music.musicasset.SongFavRead";
pub const FAV_METHOD: &str = "IsSongFanByMid";

fn require_login(client: &QqClient) -> Result<(), PlatformError> {
    if client.config().auth.is_logged_in() {
        Ok(())
    } else {
        Err(PlatformError::Unauthorized { platform: ID })
    }
}

pub async fn is_liked(client: &QqClient, songmid: &str) -> Result<bool, PlatformError> {
    require_login(client)?;
    let songmid = songmid.trim();
    if songmid.is_empty() {
        return Err(PlatformError::config(ID, "songmid 不能为空"));
    }
    let body = json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": FAV_MODULE,
            "method": FAV_METHOD,
            "param": { "v_songMid": [songmid] }
        }
    });
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    let fan = find_object(&data, "m_fan")
        .ok_or_else(|| PlatformError::bad_response(ID, "喜欢状态响应缺少 m_fan"))?;
    fan.get(songmid)
        .and_then(value_bool)
        .ok_or_else(|| PlatformError::bad_response(ID, format!("喜欢状态响应没有歌曲 {songmid}")))
}

pub async fn set_liked(client: &QqClient, songmid: &str, liked: bool) -> Result<(), PlatformError> {
    let current = is_liked(client, songmid).await?;
    if current == liked {
        return Ok(());
    }
    if liked {
        playlist_write::add_tracks(client, "201", &[songmid.to_string()]).await?;
    } else {
        playlist_write::del_tracks(client, "201", &[songmid.to_string()]).await?;
    }
    if is_liked(client, songmid).await? != liked {
        return Err(PlatformError::bad_response(
            ID,
            format!("红心写入返回成功，但读回状态未变为 {liked}"),
        ));
    }
    Ok(())
}

fn find_object<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => {
            if let Some(child) = map.get(key).filter(|child| child.is_object()) {
                return Some(child);
            }
            map.values().find_map(|child| find_object(child, key))
        }
        Value::Array(items) => items.iter().find_map(|item| find_object(item, key)),
        _ => None,
    }
}

fn value_bool(value: &Value) -> Option<bool> {
    value.as_bool().or_else(|| {
        value
            .as_i64()
            .map(|number| number != 0)
            .or_else(|| value.as_str().map(|text| matches!(text, "1" | "true")))
    })
}
