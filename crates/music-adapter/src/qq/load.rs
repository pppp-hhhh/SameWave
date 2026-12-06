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
/// A000 = ape，C400 = m4a(AAC)，RS01 = 臻品母带。
/// QQ 无独立的 24bit 档，Flac24Bit 归入 F000。
pub fn file_type(q: Quality) -> &'static str {
    match q {
        Quality::Low128 => "M500",
        Quality::High320 => "M800",
        Quality::Flac => "F000",
        Quality::Flac24Bit => "F000",
        Quality::HiRes => "RS01",
        Quality::ViperAtmos | Quality::ViperClear | Quality::ViperTape | Quality::Dsd => "RS01",
    }
}

/// 按 fileType + songmid 拼出 vkey 所需的文件名。
///
/// 这是 QQ 接口的特点：文件名里 songmid 要重复一次，形如 M500{songmid}{songmid}.mp3。
pub fn build_filename(songmid: &str, q: Quality) -> String {
    build_filename_with_media(songmid, "", q)
}

/// 有 `media_mid` 时优先用它拼文件名。
pub fn build_filename_with_media(songmid: &str, media_mid: &str, q: Quality) -> String {
    let ext = match q {
        Quality::Low128 | Quality::High320 => ".mp3",
        Quality::Flac | Quality::Flac24Bit | Quality::HiRes => ".flac",
        Quality::ViperAtmos | Quality::ViperClear | Quality::ViperTape | Quality::Dsd => ".flac",
    };
    let media_mid = media_mid.trim();
    if media_mid.is_empty() {
        format!("{}{}{}{}", file_type(q), songmid, songmid, ext)
    } else {
        format!("{}{}{}", file_type(q), media_mid, ext)
    }
}

/// 扁平参数对照。真实 vkey 请求是数组 + `comm`，见 `live/load.rs`。
pub fn build_params(track: &Track, q: Quality) -> Vec<(String, String)> {
    vec![
        ("filename".to_string(), build_filename(&track.source_id, q)),
        ("songmid".to_string(), track.source_id.clone()),
        ("songtype".to_string(), "0".to_string()),
        ("platform".to_string(), "20".to_string()),
        ("loginflag".to_string(), "1".to_string()),
    ]
}
