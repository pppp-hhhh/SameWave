//! 网易云网页版歌词。
//!
//! 使用网页直连 `/api/song/lyric`，返回 LRC 与翻译/罗马音。
//! 该接口是行级歌词；逐字 YRC 的网页路径未在本轮验证，因此不伪造逐字结果。

use super::client::{ensure_ok, WebClient};
use super::dto::LyricResponse;
use crate::utils::lyric_fmt::parse_lrc;
use music_core::{Lyric, LyricKind, PlatformError};

pub const ENDPOINT: &str = "/api/song/lyric";

pub fn build_params(song_id: &str) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), song_id.to_string()),
        ("lv".to_string(), "1".to_string()),
        ("kv".to_string(), "1".to_string()),
        ("tv".to_string(), "-1".to_string()),
        ("rv".to_string(), "-1".to_string()),
    ]
}

pub async fn fetch(client: &WebClient, song_id: &str) -> Result<Lyric, PlatformError> {
    let response: LyricResponse = client.get_json(ENDPOINT, &build_params(song_id)).await?;
    ensure_ok(response.code, &response.message)?;

    let text = |value: Option<super::dto::LyricText>| {
        value
            .and_then(|item| item.lyric)
            .filter(|text| !text.trim().is_empty())
    };
    let lines = text(response.lrc)
        .map(|text| parse_lrc(&text))
        .unwrap_or_default();
    let translated = text(response.tlyric)
        .map(|text| parse_lrc(&text))
        .unwrap_or_default();
    let romanized = text(response.romalrc)
        .map(|text| parse_lrc(&text))
        .unwrap_or_default();

    if lines.is_empty() && translated.is_empty() && romanized.is_empty() {
        return Ok(Lyric::empty());
    }

    Ok(Lyric {
        kind: LyricKind::Line,
        lines,
        translated,
        romanized,
    })
}
