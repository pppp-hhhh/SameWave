//! 酷狗 MV 详情与播放直链。
//!
//! 详情走 KMR `/v1/video`；播放先由详情拿视频 hash，再走
//! `trackermv.kugou.com` 的 `/v2/interface/index`。清晰度由响应里的
//! 码率/分辨率推断，请求的 `br` 做不到精确选择时优先返回不高于它的最高档。

use super::client::{now_secs, value_i64, KugouClient};
use super::config::LiveConfig;
use super::extract;
use super::sign::{md5_hex, sign_key, sign_meta};
use super::ID;
use music_core::{MvDetail, MvItem, MvPlayUrl, PlatformError};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const ENDPOINT_DETAIL: &str = "/v1/video";
pub const ENDPOINT_URL: &str = "/v2/interface/index";
pub const ROUTER_DETAIL: &str = "kmr.service.kugou.com";
pub const ROUTER_URL: &str = "trackermv.kugou.com";

pub async fn detail(
    client: &KugouClient,
    config: &LiveConfig,
    mv_id: &str,
) -> Result<MvDetail, PlatformError> {
    let mv_id = require_id(mv_id)?;
    let value = fetch_detail_value(client, config, mv_id).await?;

    let title = extract::text(
        &value,
        &[
            "video_name",
            "VideoName",
            "mvname",
            "MvName",
            "name",
            "title",
        ],
    )
    .unwrap_or_else(|| "未知 MV".into());
    let artists = {
        let primary = extract::artists(&value, &["singer", "singers", "authors"]);
        if primary.is_empty() {
            extract::text(&value, &["singer_name", "SingerName", "author_name"])
                .map(|names| extract::split_names(&names))
                .unwrap_or_default()
        } else {
            primary
        }
    };
    let mv = MvItem {
        source: ID,
        mv_id: mv_id.to_string(),
        title,
        artists,
        cover_url: extract::cover_url(
            &value,
            &["pic", "Pic", "img", "image", "sizable_cover", "cover"],
        ),
        duration_secs: extract::duration_secs(
            &value,
            &[
                "duration",
                "Duration",
                "time_length",
                "TimeLength",
                "timelen",
            ],
        )
        .unwrap_or(0),
    };

    let qualities = qualities(&value);
    Ok(MvDetail {
        description: extract::text(&value, &["intro", "description", "desc", "content"]),
        publish_date: extract::text(
            &value,
            &[
                "publish_date",
                "publish_time",
                "release_time",
                "create_time",
            ],
        ),
        play_count: u64_field(&value, &["play_count", "playcount", "play_num", "heat"]),
        subscribed_count: u64_field(
            &value,
            &["subscribed_count", "collect_count", "favorite_count"],
        ),
        share_count: u64_field(&value, &["share_count", "share_num"]),
        comment_count: u64_field(&value, &["comment_count", "comment_num"]),
        qualities,
        mv,
    })
}

pub async fn play_url(
    client: &KugouClient,
    config: &LiveConfig,
    mv_id: &str,
    requested_br: u32,
) -> Result<MvPlayUrl, PlatformError> {
    let mv_value = fetch_detail_value(client, config, mv_id).await?;
    let streams = streams(&mv_value);
    let selected = streams
        .iter()
        .filter(|stream| requested_br == 0 || stream.br <= requested_br)
        .max_by_key(|stream| stream.br)
        .or_else(|| streams.iter().max_by_key(|stream| stream.br));
    let hash = selected
        .map(|stream| stream.hash.clone())
        .or_else(|| {
            extract::text(
                &mv_value,
                &["hash", "Hash", "video_hash", "filehash", "file_hash"],
            )
        })
        .ok_or_else(|| PlatformError::bad_response(ID, "酷狗 MV 详情缺少播放 hash"))?;
    let fallback_br = selected.map_or(720, |stream| stream.br);
    let fallback_size = selected.and_then(|stream| stream.size);

    let params = BTreeMap::from([
        ("backupdomain".to_string(), "1".to_string()),
        ("cmd".to_string(), "123".to_string()),
        ("ext".to_string(), "mp4".to_string()),
        ("ismp3".to_string(), "0".to_string()),
        ("hash".to_string(), hash.clone()),
        (
            "key".to_string(),
            sign_key(
                &hash,
                &config.appid,
                &config.device.mid,
                config.userid.as_deref().unwrap_or("0"),
                &config.url_key_salt,
            ),
        ),
        ("pid".to_string(), "1".to_string()),
        ("type".to_string(), "1".to_string()),
    ]);
    let envelope = client.get(ENDPOINT_URL, params, Some(ROUTER_URL)).await?;

    let candidates = url_candidates(&envelope.data);
    let selected = candidates
        .iter()
        .filter(|candidate| requested_br == 0 || candidate.br <= requested_br)
        .max_by_key(|candidate| candidate.br)
        .or_else(|| candidates.iter().max_by_key(|candidate| candidate.br))
        .ok_or_else(|| PlatformError::unavailable(ID, "酷狗 MV 未返回播放地址"))?;

    Ok(MvPlayUrl {
        url: selected.url.clone(),
        br: selected.br.max(fallback_br),
        size: selected.size.or(fallback_size),
        expires_in: super::map::url_expires_in(&selected.url),
        referer: Some("https://www.kugou.com/".into()),
        user_agent: Some(config.user_agent.clone()),
    })
}

struct Stream {
    hash: String,
    br: u32,
    size: Option<u64>,
}

fn streams(value: &Value) -> Vec<Stream> {
    let mut out = Vec::new();
    for prefix in ["ld", "sd", "qhd", "hd", "fhd", "uhd", "sqhd"] {
        let hash_key = format!("{prefix}_hash");
        let Some(hash) = extract::text(value, &[hash_key.as_str()]) else {
            continue;
        };
        let br = extract::integer(value, &[format!("{prefix}_height").as_str()])
            .map(normalize_br)
            .unwrap_or_else(|| match prefix {
                "ld" => 240,
                "sd" | "qhd" => 480,
                "hd" => 720,
                "fhd" => 1080,
                _ => 2160,
            });
        let size = extract::integer(value, &[format!("{prefix}_filesize").as_str()])
            .filter(|value| *value >= 0)
            .map(|value| value as u64);
        out.push(Stream { hash, br, size });
    }
    out.sort_by_key(|stream| stream.br);
    out.dedup_by_key(|stream| stream.br);
    out
}

fn normalize_br(height: i64) -> u32 {
    match height {
        0..=300 => 240,
        301..=600 => 480,
        601..=720 => 720,
        721..=1080 => 1080,
        _ => 2160,
    }
}

async fn fetch_detail_value(
    client: &KugouClient,
    config: &LiveConfig,
    mv_id: &str,
) -> Result<Value, PlatformError> {
    let clienttime = now_secs();
    let uuid = if config.device.uuid.trim().is_empty() || config.device.uuid == "-" {
        md5_hex(&format!("{}{}", config.device.dfid, config.device.mid))
    } else {
        config.device.uuid.clone()
    };
    let body = json!({
        "appid": config.appid,
        "clientver": config.clientver,
        "clienttime": clienttime,
        "mid": config.device.mid,
        "uuid": uuid,
        "dfid": config.device.dfid,
        "token": config.token.as_deref().unwrap_or(""),
        "key": sign_meta(&clienttime.to_string(), &config.appid, &config.clientver, &config.sign_salt),
        "show_resolution": 1,
        "data": [{ "video_id": mv_id }],
    });
    let envelope = client
        .post_exact(ENDPOINT_DETAIL, BTreeMap::new(), &body, Some(ROUTER_DETAIL))
        .await?;
    Ok(Value::Object(
        extract::first_object(&envelope.data)
            .ok_or_else(|| PlatformError::unavailable(ID, format!("酷狗 MV {mv_id} 不存在")))?
            .clone(),
    ))
}

struct Candidate {
    url: String,
    br: u32,
    size: Option<u64>,
}

fn url_candidates(data: &Value) -> Vec<Candidate> {
    let mut out = Vec::new();
    collect_url_candidates(data, None, &mut out);
    if out.is_empty() {
        if let Some(url) = extract::text(
            data,
            &["url", "downurl", "backupdownurl", "play_url", "src"],
        ) {
            out.push(Candidate {
                url,
                br: video_br(data).unwrap_or(720),
                size: u64_field(data, &["filesize", "file_size", "size"]),
            });
        }
    }
    out
}

fn collect_url_candidates(value: &Value, key_hint: Option<&str>, out: &mut Vec<Candidate>) {
    match value {
        Value::Array(items) => {
            for item in items {
                collect_url_candidates(item, key_hint, out);
            }
        }
        Value::Object(map) => {
            let urls = [
                "url",
                "backup_url",
                "backupurl",
                "downurl",
                "backupdownurl",
                "play_url",
                "src",
            ]
            .iter()
            .filter_map(|key| map.get(*key))
            .flat_map(url_values)
            .collect::<Vec<_>>();
            if !urls.is_empty() {
                let br = video_br(value)
                    .or_else(|| key_hint.and_then(br_from_key))
                    .unwrap_or(720);
                let size = u64_field(value, &["filesize", "file_size", "size"]);
                for url in urls {
                    out.push(Candidate { url, br, size });
                }
            }
            for (key, child) in map {
                if child.is_array() || child.is_object() {
                    collect_url_candidates(child, Some(key), out);
                }
            }
        }
        _ => {}
    }
}

fn br_from_key(key: &str) -> Option<u32> {
    let key = key.to_ascii_lowercase();
    if key.contains("sqhd") || key.contains("uhd") {
        Some(2160)
    } else if key.contains("fhd") {
        Some(1080)
    } else if key.contains("hd") {
        Some(720)
    } else if key.contains("qhd") || key.contains("sd") {
        Some(480)
    } else if key.contains("ld") {
        Some(240)
    } else {
        key.parse::<u32>()
            .ok()
            .filter(|br| (240..=2160).contains(br))
    }
}

fn url_values(value: &Value) -> Vec<String> {
    match value {
        Value::String(url) => {
            let url = url.trim();
            (url.starts_with("http://") || url.starts_with("https://"))
                .then(|| url.to_string())
                .into_iter()
                .collect()
        }
        Value::Array(items) => items.iter().flat_map(url_values).collect(),
        Value::Object(map) => map.values().flat_map(url_values).collect(),
        _ => Vec::new(),
    }
}

fn qualities(value: &Value) -> Vec<music_core::MvQuality> {
    let mut out = Vec::new();
    for stream in streams(value) {
        out.push(music_core::MvQuality {
            br: stream.br,
            size: stream.size,
        });
    }
    for field in ["brs", "resolution", "video_files", "files", "qualities"] {
        let Some(raw) = value.get(field) else {
            continue;
        };
        match raw {
            Value::Array(items) => {
                for item in items {
                    if let Some(br) = video_br(item) {
                        out.push(music_core::MvQuality {
                            br,
                            size: u64_field(item, &["filesize", "file_size", "size"]),
                        });
                    }
                }
            }
            Value::Object(map) => {
                for (key, item) in map {
                    let br = key.parse::<u32>().ok().or_else(|| video_br(item));
                    if let Some(br) = br {
                        out.push(music_core::MvQuality {
                            br,
                            size: u64_field(item, &["filesize", "file_size", "size"]),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    out.sort_by_key(|quality| quality.br);
    out.dedup_by_key(|quality| quality.br);
    out
}

fn video_br(value: &Value) -> Option<u32> {
    let map = value.as_object()?;
    for key in ["br", "BR", "bitrate", "Bitrate"] {
        if let Some(value) = map.get(key).and_then(value_i64) {
            let br = if value > 0 && value <= 2160 {
                value as u32
            } else if value >= 240_000 {
                (value / 1000 / 100).max(240) as u32
            } else {
                (value / 1000).max(240) as u32
            };
            return Some(br);
        }
    }
    if let Some(definition) = extract::text(value, &["definition", "quality", "name", "label"]) {
        for br in [2160, 1080, 720, 480, 360, 240] {
            if definition.contains(&br.to_string()) {
                return Some(br);
            }
        }
    }
    None
}

fn u64_field(value: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter()
        .find_map(|key| value.get(*key))
        .and_then(value_i64)
        .filter(|value| *value >= 0)
        .map(|value| value as u64)
}

fn require_id(value: &str) -> Result<&str, PlatformError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(PlatformError::bad_response(ID, "MV id 不能为空"));
    }
    Ok(value)
}
