//! 酷狗社区权益查询与取流参数。

use super::config::LiveConfig;
use super::sign::sign_key;
use music_core::{Quality, Track};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const ENDPOINT_PRIVILEGE: &str = "/v2/get_res_privilege/lite";
pub const ENDPOINT_URL: &str = "/v5/url";

pub const ROUTER_PRIVILEGE: &str = "media.store.kugou.com";
pub const ROUTER_URL: &str = "trackercdn.kugou.com";

/// 社区 `/v2/get_res_privilege/lite` 一次请求的音质集合。
pub const UPSTREAM_QUALITIES: &[&str] = &[
    "128",
    "320",
    "flac",
    "high",
    "viper_atmos",
    "viper_tape",
    "viper_clear",
    "super",
    "multitrack",
];

/// 统一音质 -> 社区 `/v5/url` 的 `quality` 参数。
///
/// 当前社区路由没有独立的 `flac24bit` 档位，24bit 与普通无损统一用
/// `flac`；`hi-res` 用 `high`。`viper_*` / `super` 分别对应臻品音质、
/// 臻品母带、磁带和 DSD，通常需要超级 VIP，上游可能降级或拒绝。
pub fn quality_param(quality: Quality) -> &'static str {
    match quality {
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

/// 权益查询请求体。
pub fn privilege_body(track: &Track, config: &LiveConfig) -> Value {
    let hash = track.source_id.trim().to_ascii_lowercase();
    json!({
        "appid": config.appid,
        "area_code": 1,
        "behavior": "play",
        "clientver": config.clientver,
        "need_hash_offset": 1,
        "relate": 1,
        "support_verify": 1,
        "resource": [{
            "type": "audio",
            "page_id": 0,
            "hash": hash,
            "album_id": 0,
        }],
        "qualities": UPSTREAM_QUALITIES,
    })
}

/// 取流请求参数。
///
/// `key` 与设备字段参与签名，`IsFreePart` 控制是否返回试听片段。
pub fn url_params(
    track: &Track,
    quality: Quality,
    config: &LiveConfig,
    free_part: bool,
) -> BTreeMap<String, String> {
    let hash = track.source_id.trim().to_ascii_lowercase();
    let userid = config.userid.as_deref().unwrap_or("0");
    let key = sign_key(
        &hash,
        &config.appid,
        &config.device.mid,
        userid,
        &config.url_key_salt,
    );

    let mut params = BTreeMap::new();
    params.insert("album_id".into(), "0".into());
    params.insert("area_code".into(), "1".into());
    params.insert("hash".into(), hash);
    params.insert("ssa_flag".into(), "is_fromtrack".into());
    params.insert("version".into(), "11430".into());
    params.insert("page_id".into(), config.page_id.clone());
    params.insert("quality".into(), quality_param(quality).into());
    params.insert("album_audio_id".into(), "0".into());
    params.insert("behavior".into(), "play".into());
    params.insert("pid".into(), config.pid.clone());
    params.insert("cmd".into(), "26".into());
    params.insert("pidversion".into(), "3001".into());
    params.insert(
        "IsFreePart".into(),
        if free_part { "1" } else { "0" }.into(),
    );
    params.insert("ppage_id".into(), config.ppage_id.clone());
    params.insert("cdnBackup".into(), "1".into());
    params.insert("module".into(), String::new());
    params.insert("clientver".into(), config.url_clientver.clone());
    params.insert("key".into(), key);
    params
}
