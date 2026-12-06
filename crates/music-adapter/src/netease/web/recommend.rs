//! 网易云网页版每日推荐。
//!
//! 网页端有效路由是 `GET /api/v1/discovery/recommend/songs`，账号级能力；
//! 未登录时不请求上游，直接返回 `Unauthorized`。

use super::client::{ensure_ok, WebClient};
use super::dto::DailyRecommendationResponse;
use super::map;
use crate::netease::ID;
use music_core::{PlatformError, Track};

pub const ENDPOINT_DAILY_SONGS: &str = "/api/v1/discovery/recommend/songs";

pub async fn daily(client: &WebClient, limit: usize) -> Result<Vec<Track>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    if !client.is_logged_in() {
        return Err(PlatformError::Unauthorized { platform: ID });
    }

    let response: DailyRecommendationResponse = client.get_json(ENDPOINT_DAILY_SONGS, &[]).await?;
    ensure_ok(response.code, &response.message)?;
    let songs = response
        .data
        .map(|data| data.daily_songs)
        .unwrap_or_default();
    Ok(songs
        .into_iter()
        .take(limit)
        .map(map::track_from_song)
        .collect())
}
