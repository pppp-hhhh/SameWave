//! QQ 社区 Web 歌词。
//!
//! 使用 `PlayLyricInfo/GetPlayLyricInfo` 取 LRC 与翻译。`crypt=0` 时上游
//! 返回 Base64 或明文 LRC；这里解码后交给跨平台 `parse_lrc`。
//! `crypt=1` 返回的是加密串而不是 LRC，本模块不解密；QRC 逐字歌词不在本项目范围。

use super::client::{comm, QqClient};
use crate::qq::ID;
use crate::utils::lyric_fmt::parse_lrc;
use base64::Engine;
use music_core::{Lyric, LyricKind, PlatformError};
use serde_json::{json, Value};

pub const MODULE: &str = "music.musichallSong.PlayLyricInfo";
pub const METHOD: &str = "GetPlayLyricInfo";

pub fn envelope(client: &QqClient, songmid: &str, song_type: i32) -> Value {
    json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": MODULE,
            "method": METHOD,
            "param": {
                "songMid": songmid,
                "crypt": 0,
                "lrc_t": 0,
                "qrc": 0,
                "qrc_t": 0,
                "trans": 1,
                "trans_t": 0,
                "roma": 1,
                "roma_t": 0,
                "type": song_type
            }
        }
    })
}

pub async fn fetch(
    client: &QqClient,
    songmid: &str,
    song_type: i32,
) -> Result<Lyric, PlatformError> {
    if songmid.trim().is_empty() {
        return Err(PlatformError::bad_response(ID, "歌词请求缺少 songmid"));
    }

    let value = client.post(&envelope(client, songmid, song_type)).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").unwrap_or(block);

    let lines = field_text(data, "lyric")
        .map(|text| parse_lrc(&text))
        .unwrap_or_default();
    let translated = field_text(data, "trans")
        .map(|text| parse_lrc(&text))
        .unwrap_or_default();
    let romanized = field_text(data, "roma")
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

/// 优先按 Base64 解码；已经是明文 LRC 时原样返回。
fn field_text(data: &Value, name: &str) -> Option<String> {
    let raw = data.get(name)?.as_str()?.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(raw) {
        if let Ok(text) = String::from_utf8(bytes) {
            if !text.trim().is_empty() {
                return Some(text);
            }
        }
    }
    Some(raw.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_base64_and_plain_text() {
        let encoded = base64::engine::general_purpose::STANDARD.encode("[00:01.00]你好");
        let data = json!({ "lyric": encoded });
        assert_eq!(
            field_text(&data, "lyric").as_deref(),
            Some("[00:01.00]你好")
        );

        let data = json!({ "lyric": "[00:02.00]明文" });
        assert_eq!(
            field_text(&data, "lyric").as_deref(),
            Some("[00:02.00]明文")
        );
    }

    #[test]
    fn requests_plaintext_lyric_not_encrypted_blob() {
        let config = crate::qq::live::QqLiveConfig::new(
            "https://example.invalid",
            crate::qq::auth::QqAuth::default(),
            false,
        );
        let client = QqClient::new(config).expect("client");
        let body = envelope(&client, "0039MnYb0qxYhV", 0);
        assert_eq!(body["req_0"]["param"]["crypt"], 0);
        assert_eq!(body["req_0"]["param"]["qrc"], 0);
    }
}
