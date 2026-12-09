//! 网易云网页版搜索建议。
//!
//! 实测匿名可用的网页端点是 `POST /api/search/suggest/web`，表单字段 `s`。
//! 响应按 `songs/artists/albums/playlists` 分组，而不是简单的字符串数组。

use super::client::{ensure_ok, WebClient};
use super::dto::WebArtist;
use music_core::PlatformError;
use serde::Deserialize;

pub const ENDPOINT: &str = "/api/search/suggest/web";

#[derive(Debug, Deserialize)]
struct SuggestResponse {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    result: Option<SuggestResult>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SuggestResult {
    #[serde(default)]
    songs: Option<Vec<SuggestSong>>,
    #[serde(default)]
    artists: Option<Vec<SuggestArtist>>,
    #[serde(default)]
    albums: Option<Vec<SuggestAlbum>>,
    #[serde(default)]
    playlists: Option<Vec<SuggestPlaylist>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SuggestSong {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    artists: Option<Vec<WebArtist>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SuggestArtist {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SuggestAlbum {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SuggestPlaylist {
    #[serde(default)]
    name: Option<String>,
}

pub fn build_params(keyword: &str, limit: usize) -> Vec<(String, String)> {
    vec![
        ("s".to_string(), keyword.to_string()),
        ("limit".to_string(), limit.to_string()),
    ]
}

pub async fn suggestions(
    client: &WebClient,
    keyword: &str,
    limit: usize,
) -> Result<Vec<String>, PlatformError> {
    if keyword.trim().is_empty() || limit == 0 {
        return Ok(Vec::new());
    }

    let response: SuggestResponse = client
        .post_form_json(ENDPOINT, &build_params(keyword.trim(), limit))
        .await?;
    ensure_ok(response.code, &response.message)?;
    let Some(result) = response.result else {
        return Ok(Vec::new());
    };

    let mut suggestions = Vec::new();
    for song in result.songs.unwrap_or_default() {
        let Some(name) = song.name.filter(|name| !name.trim().is_empty()) else {
            continue;
        };
        let artists = song
            .artists
            .unwrap_or_default()
            .into_iter()
            .filter_map(|artist| artist.name)
            .filter(|name| !name.trim().is_empty())
            .collect::<Vec<_>>()
            .join("/");
        suggestions.push(if artists.is_empty() {
            name
        } else {
            format!("{name} {artists}")
        });
    }
    suggestions.extend(
        result
            .artists
            .unwrap_or_default()
            .into_iter()
            .filter_map(|artist| artist.name),
    );
    suggestions.extend(
        result
            .albums
            .unwrap_or_default()
            .into_iter()
            .filter_map(|album| album.name),
    );
    suggestions.extend(
        result
            .playlists
            .unwrap_or_default()
            .into_iter()
            .filter_map(|playlist| playlist.name),
    );
    suggestions.retain(|item| !item.trim().is_empty());
    suggestions.truncate(limit);
    Ok(suggestions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_web_suggest_params() {
        assert_eq!(
            build_params("晴天", 8),
            vec![
                ("s".to_string(), "晴天".into()),
                ("limit".to_string(), "8".into())
            ]
        );
    }
}
