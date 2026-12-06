//! 网易云网页版相似歌曲。
//!
//! 直连 `GET /api/v1/discovery/simiSong`，种子参数名是 `songid`（不是 `id`）。
//! 上游可能返回多于 `limit` 的条目，这里按调用方要求截断。

use super::client::{ensure_ok, WebClient};
use super::dto::SimilarSongsResponse;
use super::map;
use music_core::{PlatformError, Track};

pub const ENDPOINT_SIMILAR: &str = "/api/v1/discovery/simiSong";

pub fn build_params(song_id: &str, limit: usize, offset: usize) -> Vec<(String, String)> {
    vec![
        ("songid".to_string(), song_id.to_string()),
        ("limit".to_string(), limit.to_string()),
        ("offset".to_string(), offset.to_string()),
    ]
}

pub async fn fetch(
    client: &WebClient,
    song_id: &str,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }

    let response: SimilarSongsResponse = client
        .get_json(ENDPOINT_SIMILAR, &build_params(song_id, limit, 0))
        .await?;
    ensure_ok(response.code, &response.message)?;

    Ok(response
        .songs
        .into_iter()
        .map(map::track_from_song)
        .take(limit)
        .collect())
}
