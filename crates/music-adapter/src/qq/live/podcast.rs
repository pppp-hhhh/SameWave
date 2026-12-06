//! QQ 长音频 / 播客。
//!
//! - 列表：`music.longRadio.recommend/getRadioList`，匿名可用；
//! - 节目：长音频 ID 就是专辑 ID，节目列表复用
//!   `music.musichallAlbum.AlbumSongList/GetAlbumSongList`。
//!
//! `GetChannelPageV2` 需要 App 签名信封，本项目不实现 zzc/ag-1，因此不用它。
//! 长音频 ID 与音乐电台 ID 是两套体系，不能传给 `pf.radiosvr`。

use super::album;
use super::client::{comm, QqClient};
use super::dto::LongAudioListData;
use super::map;
use crate::qq::ID;
use music_core::{PlatformError, Radio, Track};
use serde_json::{json, Value};

pub const LIST_MODULE: &str = "music.longRadio.recommend";
pub const LIST_METHOD: &str = "getRadioList";
pub const LIST_POS: i64 = 6;

/// 长音频 / 播客列表。
pub async fn list(client: &QqClient, limit: usize) -> Result<Vec<Radio>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }

    let body = json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": LIST_MODULE,
            "method": LIST_METHOD,
            "param": { "pos": LIST_POS }
        }
    });
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    let data: LongAudioListData =
        serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("长音频列表结构异常: {error}"),
        })?;

    Ok(data
        .radio_list
        .iter()
        .filter(|item| !item.id.trim().is_empty())
        .take(limit)
        .map(map::podcast_from_item)
        .collect())
}

/// 播客节目。`podcast_id` 直接作为专辑 ID 使用。
pub async fn tracks(
    client: &QqClient,
    podcast_id: &str,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let podcast_id = podcast_id.trim();
    if podcast_id.is_empty() {
        return Err(PlatformError::bad_response(ID, "长音频 ID 不能为空"));
    }

    let detail = album::detail(client, podcast_id).await?;
    Ok(detail.tracks.into_iter().take(limit).collect())
}
