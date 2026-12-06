//! QQ 社区 Web 推荐流。
//!
//! - 每日推荐：`music.recommend.RecommendFeed/get_recommend_feed` 找到
//!   `subtype=510` 的「每日 30 首」歌单，再走 `CgiGetDiss` 取曲目；
//! - 推荐歌单 / 首页推荐：`music.playlist.PlaylistSquare/GetRecommendFeed`。
//!
//! 推荐流依赖账号；未登录时明确返回 `Unauthorized`，不伪装成空推荐。

use super::client::{comm, QqClient};
use super::dto::{FmData, RecommendFeedData};
use super::map;
use crate::qq::ID;
use music_core::{PlatformError, Playlist, Track};
use serde_json::{json, Value};

pub const FEED_MODULE: &str = "music.recommend.RecommendFeed";
pub const FEED_METHOD: &str = "get_recommend_feed";
pub const FM_MODULE: &str = "music.radioProxy.MbTrackRadioSvr";
pub const FM_METHOD: &str = "get_radio_track";

/// 每日推荐卡片在 Feed 里的 subtype。
pub const DAILY_CARD_SUBTYPE: i64 = 510;

pub fn feed_envelope(client: &QqClient) -> Value {
    json!({
        "comm": comm(&client.config().auth),
        "req_1": {
            "module": FEED_MODULE,
            "method": FEED_METHOD,
            "param": {
                "direction": 0,
                "page": 1,
                "v_cache": [],
                "s_num": 0
            }
        }
    })
}

fn require_login(client: &QqClient) -> Result<(), PlatformError> {
    if client.config().auth.is_logged_in() {
        Ok(())
    } else {
        Err(PlatformError::Unauthorized { platform: ID })
    }
}

async fn feed(client: &QqClient) -> Result<RecommendFeedData, PlatformError> {
    require_login(client)?;
    let value = client.post(&feed_envelope(client)).await?;
    let block = client.pick_block(&value, &["req_1", "req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
        platform: ID,
        message: format!("推荐流结构异常: {error}"),
    })
}

/// 每日推荐曲目。
pub async fn daily_tracks(client: &QqClient, limit: usize) -> Result<Vec<Track>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }

    let feed = feed(client).await?;
    let daily_id = feed
        .v_shelf
        .iter()
        .flat_map(|shelf| shelf.v_niche.iter())
        .flat_map(|niche| niche.v_card.iter())
        .find(|card| card.subtype == DAILY_CARD_SUBTYPE && !card.id.trim().is_empty())
        .or_else(|| {
            feed.v_shelf
                .iter()
                .flat_map(|shelf| shelf.v_niche.iter())
                .flat_map(|niche| niche.v_card.iter())
                .find(|card| card.title.contains("每日") && !card.id.trim().is_empty())
        })
        .map(|card| card.id.trim().to_string());

    let Some(playlist_id) = daily_id else {
        return Ok(Vec::new());
    };

    super::playlist::tracks(client, &playlist_id, 0, Some(limit)).await
}

/// 私人 FM / 猜你喜欢。
pub async fn personal_fm(client: &QqClient, limit: usize) -> Result<Vec<Track>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    require_login(client)?;

    let body = json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": FM_MODULE,
            "method": FM_METHOD,
            "param": {
                "id": 99,
                "firstplay": 1,
                "num": limit
            }
        }
    });
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    let data: FmData =
        serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("私人 FM 结构异常: {error}"),
        })?;

    Ok(data
        .tracks
        .iter()
        .take(limit)
        .map(map::track_from_song)
        .collect())
}

/// 推荐歌单。与歌单广场共用 `GetRecommendFeed`。
pub async fn recommended_playlists(
    client: &QqClient,
    limit: usize,
    offset: usize,
) -> Result<Vec<Playlist>, PlatformError> {
    super::playlist::square(client, limit, offset).await
}
