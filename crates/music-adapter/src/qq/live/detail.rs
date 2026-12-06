//! QQ 社区 Web 歌曲详情。
//!
//! `songmid -> Track + media_mid + song_id + song_type`。
//! 数字 `song_id` 与 `songmid` 是两套主键，不能互相替代：
//! - 详情、取流用 `songmid`；
//! - 评论、相似歌曲、写歌单用数字 `song_id`。

use super::client::{comm, QqClient};
use super::dto::{DetailData, SearchSong};
use super::map;
use crate::qq::ID;
use music_core::{PlatformError, Track};
use serde_json::{json, Value};

pub const MODULE: &str = "music.pf_song_detail_svr";
pub const METHOD: &str = "get_song_detail_yqq";

/// 详情接口解析出的平台私有元数据。
#[derive(Debug, Clone)]
pub struct QqTrackMeta {
    pub track: Track,
    pub media_mid: String,
    /// 数字歌曲 ID，供评论、相似歌曲和歌单迁移使用。
    pub song_id: Option<i64>,
    pub song_type: i32,
}

pub fn envelope(client: &QqClient, songmid: &str) -> Value {
    json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": MODULE,
            "method": METHOD,
            "param": { "song_mid": songmid }
        }
    })
}

pub async fn fetch(client: &QqClient, songmid: &str) -> Result<QqTrackMeta, PlatformError> {
    if songmid.trim().is_empty() {
        return Err(PlatformError::bad_response(ID, "songmid 为空"));
    }

    let body = envelope(client, songmid);
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    parse_meta(block)
}

pub fn parse_meta(block: &Value) -> Result<QqTrackMeta, PlatformError> {
    let data_value = block.get("data").cloned().unwrap_or_else(|| block.clone());
    let data: DetailData =
        serde_json::from_value(data_value).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("歌曲详情结构异常: {error}"),
        })?;
    let song: SearchSong = data.track_info.ok_or_else(|| PlatformError::BadResponse {
        platform: ID,
        message: "歌曲详情缺少 track_info".into(),
    })?;

    let media_mid = song
        .file
        .as_ref()
        .map(|file| file.media_mid.trim())
        .filter(|value| !value.is_empty())
        .or_else(|| {
            let value = song.media_mid.trim();
            if value.is_empty() {
                None
            } else {
                Some(value)
            }
        })
        .unwrap_or_default()
        .to_string();

    Ok(QqTrackMeta {
        track: map::track_from_song(&song),
        media_mid,
        song_id: song.id,
        song_type: song.song_type.unwrap_or(0),
    })
}
