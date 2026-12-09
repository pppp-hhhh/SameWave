//! QQ音乐 —— 取流参数构造。
//!
//! 真实取流在 `live/load.rs`：`vkey.GetVkeyServer / CgiGetVkey`。
//! 本文件只保留文件名与明文参数构造：
//! - 无 `media_mid`：`{prefix}{songmid}{songmid}{ext}`；
//! - 有 `media_mid`：`{prefix}{media_mid}{ext}`。

use music_core::{Quality, Track};

/// 取流走统一网关。
pub const ENDPOINT: &str = "/cgi-bin/musicu.fcg";

/// vkey 模块名与动作名。
pub const MODULE: &str = "vkey.GetVkeyServer";
pub const METHOD: &str = "CgiGetVkey";

/// 统一音质 -> QQ音乐 fileType 前缀。
///
/// 官方前缀：M500 = 128k mp3，M800 = 320k mp3，F000 = flac，
/// A000 = ape，C400 = m4a(AAC)，RS01 = Hi-Res FLAC。
/// QQ 没有独立的 24bit 档，Flac24Bit 与 HiRes 共用 RS01；
/// 蝰蛇、DSD 等档位在 QQ 没有对应资源，返回 `None` 交给上层降级。
pub fn file_type(q: Quality) -> Option<&'static str> {
    match q {
        Quality::Low128 => Some("M500"),
        Quality::High320 => Some("M800"),
        Quality::Flac => Some("F000"),
        Quality::Flac24Bit | Quality::HiRes => Some("RS01"),
        Quality::ViperAtmos | Quality::ViperClear | Quality::ViperTape | Quality::Dsd => None,
    }
}

/// 按 fileType + songmid 拼出 vkey 所需的文件名。
///
/// 这是 QQ 接口的特点：文件名里 songmid 要重复一次，形如 M500{songmid}{songmid}.mp3。
pub fn build_filename(songmid: &str, q: Quality) -> Option<String> {
    build_filename_with_media(songmid, "", q)
}

/// 有 `media_mid` 时优先用它拼文件名。
pub fn build_filename_with_media(songmid: &str, media_mid: &str, q: Quality) -> Option<String> {
    let ext = match q {
        Quality::Low128 | Quality::High320 => ".mp3",
        Quality::Flac | Quality::Flac24Bit | Quality::HiRes => ".flac",
        Quality::ViperAtmos | Quality::ViperClear | Quality::ViperTape | Quality::Dsd => {
            return None;
        }
    };
    let prefix = file_type(q)?;
    let media_mid = media_mid.trim();
    Some(if media_mid.is_empty() {
        format!("{prefix}{songmid}{songmid}{ext}")
    } else {
        format!("{prefix}{media_mid}{ext}")
    })
}

/// 扁平参数对照。真实 vkey 请求是数组 + `comm`，见 `live/load.rs`。
/// QQ 不支持的档位返回 `None`，由调用方处理降级。
pub fn build_params(track: &Track, q: Quality) -> Option<Vec<(String, String)>> {
    let filename = build_filename(&track.source_id, q)?;
    Some(vec![
        ("filename".to_string(), filename),
        ("songmid".to_string(), track.source_id.clone()),
        ("songtype".to_string(), "0".to_string()),
        ("platform".to_string(), "20".to_string()),
        ("loginflag".to_string(), "1".to_string()),
    ])
}
