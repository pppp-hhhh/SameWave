//! 网易云 —— 加载播放地址（探测 + 取流）。
//!
//! 「load」= 把一首歌加载成可播放的直链，包含两步：
//! 1. probe：问平台这首歌在当前账号下能不能播（/check/music 或取流响应里的试听信息）；
//! 2. play_url：拿短时效直链（/song/url/v1，按 level 指定音质）。

use music_core::{Quality, Track};

/// 取流接口。
pub const ENDPOINT_URL: &str = "/song/url/v1";

/// 可用性检查接口。
pub const ENDPOINT_CHECK: &str = "/check/music";

/// 统一音质 -> 网易云 level 参数。
///
/// 官方共 8 档：standard / higher / exhigh / lossless / hires
/// / jyeffect（高清环绕声）/ sky（沉浸环绕声）/ jymaster（超清母带）。
/// 这里映射 5 个通用档位，环绕声与母带归入 hires。
pub fn level_param(q: Quality) -> &'static str {
    match q {
        Quality::Low128 => "standard",
        Quality::High320 => "exhigh",
        Quality::Flac => "lossless",
        Quality::Flac24Bit => "hires",
        Quality::HiRes => "jymaster",
        Quality::ViperAtmos => "sky",
        Quality::ViperClear => "jyeffect",
        Quality::ViperTape => "jymaster",
        Quality::Dsd => "jymaster",
    }
}

/// 构造取流请求参数。
pub fn build_url_params(track: &Track, q: Quality) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), track.source_id.clone()),
        ("level".to_string(), level_param(q).to_string()),
    ]
}
