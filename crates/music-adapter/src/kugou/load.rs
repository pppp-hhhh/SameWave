//! 酷狗 —— 加载播放地址（探测 + 取流）。
//!
//! 取流端点 /v5/url，需带 x-router: trackercdn.kugou.com；
//! 可用性先查 /v2/get_res_privilege/lite（x-router: media.store.kugou.com）。
//! 返回体带 ssa-code 时表示触发二次验证。
//!
//! 这里的函数只构造明文参数，不发起网络请求；真实接入在 `live/`。

use music_core::{Quality, Track};

/// 取流端点。
pub const ENDPOINT_URL: &str = "/v5/url";

/// 权限查询端点。
pub const ENDPOINT_PRIVILEGE: &str = "/v2/get_res_privilege/lite";

/// 取流网关的 host 路由头。
pub const ROUTER_HEADER: &str = "trackercdn.kugou.com";

/// 权益查询网关的 host 路由头。
pub const ROUTER_PRIVILEGE: &str = "media.store.kugou.com";

/// 统一音质 -> 酷狗 quality 参数。
///
/// 官方档位：128 / 320 / flac / flac24bit / high / multitrack
/// / viper_atmos（臻品音质）/ viper_tape / viper_clear / super。
/// 当前社区 `/v5/url` 没有独立的 flac24bit 档位：24bit 与普通无损
/// 统一按 `flac`，`hi-res` 按 `high`。蝰蛇档位按上游 `viper_*` 参数请求，
/// DSD 使用 `super`；这些资源通常需要超级 VIP，上游可能降级或拒绝。
pub fn quality_param(q: Quality) -> &'static str {
    match q {
        Quality::Low128 => "128",
        Quality::High320 => "320",
        Quality::Flac => "flac",
        Quality::Flac24Bit => "flac",
        Quality::HiRes => "high",
        Quality::ViperAtmos => "viper_atmos",
        Quality::ViperClear => "viper_clear",
        Quality::ViperTape => "viper_tape",
        Quality::Dsd => "super",
    }
}

/// 构造取流请求参数。hash 是酷狗的歌曲主键（32 位）。
///
/// `key` 依赖 appid / mid / userid 与盐值，必须由 live 客户端按当前
/// 配置生成，这里不伪造。`page_id` / `pid` / `ppage_id` 取标准版默认值。
pub fn build_url_params(track: &Track, q: Quality) -> Vec<(String, String)> {
    vec![
        ("hash".to_string(), track.source_id.to_lowercase()),
        ("album_id".to_string(), "0".to_string()),
        ("album_audio_id".to_string(), "0".to_string()),
        ("area_code".to_string(), "1".to_string()),
        ("ssa_flag".to_string(), "is_fromtrack".to_string()),
        ("version".to_string(), "11430".to_string()),
        ("page_id".to_string(), "151369488".to_string()),
        ("quality".to_string(), quality_param(q).to_string()),
        ("behavior".to_string(), "play".to_string()),
        ("pid".to_string(), "2".to_string()),
        ("cmd".to_string(), "26".to_string()),
        ("pidversion".to_string(), "3001".to_string()),
        ("IsFreePart".to_string(), "0".to_string()),
        (
            "ppage_id".to_string(),
            "463467626,350369493,788954147".to_string(),
        ),
        ("cdnBackup".to_string(), "1".to_string()),
        ("module".to_string(), String::new()),
        ("clientver".to_string(), "11430".to_string()),
    ]
}
