//! QQ 社区 Web 音乐电台。
//!
//! 使用 `pf.radiosvr` 的音乐电台，不是长音频/播客：
//! - 列表：`GetRadiolist`；
//! - 曲目：`GetRadiosonglist`。
//!
//! `GetRadiosonglist` 的 `id` 必须是音乐电台 ID；传播客长音频 ID 会返回
//! `code=1101`，这里不做 ID 混用或回退。

use super::client::{comm, QqClient};
use super::dto::{RadioListData, RadioSongsData};
use super::map;
use crate::qq::ID;
use music_core::{PlatformError, Radio, Track};
use serde_json::{json, Value};

pub const MODULE: &str = "pf.radiosvr";
pub const LIST_METHOD: &str = "GetRadiolist";
pub const TRACKS_METHOD: &str = "GetRadiosonglist";

/// 电台列表。展开分组后按上游顺序返回。
pub async fn list(client: &QqClient, limit: usize) -> Result<Vec<Radio>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }

    let body = json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": MODULE,
            "method": LIST_METHOD,
            "param": {}
        }
    });
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    let data: RadioListData =
        serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("电台列表结构异常: {error}"),
        })?;

    Ok(data
        .radio_list
        .iter()
        .flat_map(|group| group.list.iter())
        .filter(|station| !station.id.trim().is_empty())
        .take(limit)
        .map(map::radio_from_station)
        .collect())
}

/// 音乐电台曲目。
pub async fn tracks(
    client: &QqClient,
    radio_id: &str,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let id = radio_id
        .trim()
        .parse::<i64>()
        .map_err(|_| PlatformError::bad_response(ID, format!("QQ 电台 ID 不是数字: {radio_id}")))?;

    let body = json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": MODULE,
            "method": TRACKS_METHOD,
            "param": {
                "id": id,
                "firstplay": 1,
                "num": limit
            }
        }
    });
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    let data: RadioSongsData =
        serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("电台曲目结构异常: {error}"),
        })?;

    Ok(data
        .track_list
        .iter()
        .take(limit)
        .map(map::track_from_song)
        .collect())
}
