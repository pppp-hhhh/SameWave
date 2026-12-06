//! 酷狗 FM 电台与长音频。
//!
//! 电台列表来自 FM 分类；长音频（有声书/播客）用 `longaudio:` 前缀与
//! 普通 FM 区分，避免两套 id 冲突。

use super::client::{now_secs, KugouClient};
use super::config::LiveConfig;
use super::extract;
use super::sign::sign_meta;
use super::ID;
use music_core::{PlatformError, Playlist, Radio, Track};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const ENDPOINT_FM_CLASS: &str = "/v1/class_fm_song";
pub const ENDPOINT_FM_TRACKS: &str = "/v1/app_song_list_offset";
pub const ENDPOINT_SCENE_LIST: &str = "/scene/v1/scene/list";
pub const ENDPOINT_LONG_LIST: &str = "/longaudio/v1/album/list";
pub const ENDPOINT_LONG_TRACKS: &str = "/longaudio/v2/album_audios";
pub const ROUTER_FM: &str = "fm.service.kugou.com";
pub const LONG_PREFIX: &str = "longaudio:";

pub async fn radios(
    client: &KugouClient,
    config: &LiveConfig,
    limit: usize,
) -> Result<Vec<Radio>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let clienttime = now_secs();
    let body = json!({
        "kguid": config.userid.as_deref().unwrap_or("0"),
        "clienttime": clienttime,
        "mid": config.device.mid,
        "platform": "android",
        "clientver": config.clientver,
        "uid": config.userid.as_deref().unwrap_or("0"),
        "get_tracker": 1,
        "key": sign_meta(&clienttime.to_string(), &config.appid, &config.clientver, &config.sign_salt),
        "appid": config.appid,
    });
    let mut radios = Vec::new();
    if let Ok(envelope) = client
        .post(ENDPOINT_FM_CLASS, BTreeMap::new(), &body, Some(ROUTER_FM))
        .await
    {
        for object in extract::radio_objects(&envelope.data) {
            let value = Value::Object(object.clone());
            let Some(id) = extract::text(&value, &["fmid", "fm_id", "id", "channel_id"]) else {
                continue;
            };
            let name = extract::text(&value, &["fmname", "fm_name", "name", "title"])
                .unwrap_or_else(|| "酷狗电台".into());
            if radios.iter().any(|radio: &Radio| radio.radio_id == id) {
                continue;
            }
            radios.push(Radio {
                source: ID,
                radio_id: id,
                name,
                host: extract::text(&value, &["host", "nickname", "author"]),
                cover_url: extract::cover_url(&value, &["imgurl", "img", "image", "cover", "pic"]),
                program_count: extract::integer(
                    &value,
                    &["songcount", "song_count", "program_count", "count"],
                )
                .and_then(|value| u32::try_from(value).ok()),
                description: extract::text(&value, &["intro", "description", "desc"]),
            });
            if radios.len() >= limit {
                break;
            }
        }
    }

    if radios.is_empty() {
        if let Ok(envelope) = client.get(ENDPOINT_SCENE_LIST, BTreeMap::new(), None).await {
            for object in extract::objects(&envelope.data) {
                let value = Value::Object(object.clone());
                let Some(id) = extract::text(&value, &["scene_id", "id"]) else {
                    continue;
                };
                radios.push(Radio {
                    source: ID,
                    radio_id: format!("scene:{id}"),
                    name: extract::text(&value, &["scene_name", "name", "title"])
                        .unwrap_or_else(|| "场景电台".into()),
                    host: None,
                    cover_url: extract::cover_url(
                        &value,
                        &["icon_url", "home_icon_url", "cover", "img"],
                    ),
                    program_count: None,
                    description: None,
                });
                if radios.len() >= limit {
                    break;
                }
            }
        }
    }
    Ok(radios)
}

pub async fn tracks(
    client: &KugouClient,
    config: &LiveConfig,
    radio_id: &str,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    if let Some(id) = radio_id.trim().strip_prefix(LONG_PREFIX) {
        return long_tracks(client, config, id, limit).await;
    }
    if let Some(id) = radio_id.trim().strip_prefix("scene:") {
        return super::recommend::scene_tracks(client, config, id, None, None, limit).await;
    }

    let clienttime = now_secs();
    let body = json!({
        "appid": config.appid,
        "area_code": 1,
        "clienttime": clienttime,
        "clientver": config.clientver,
        "data": [{
            "fmid": radio_id,
            "fmtype": 2,
            "offset": -1,
            "size": limit.min(100),
            "singername": ""
        }],
        "get_tracker": 1,
        "key": sign_meta(&clienttime.to_string(), &config.appid, &config.clientver, &config.sign_salt),
        "mid": config.device.mid,
        "uid": config.userid.as_deref().unwrap_or("0"),
    });
    let envelope = client
        .post(ENDPOINT_FM_TRACKS, BTreeMap::new(), &body, Some(ROUTER_FM))
        .await?;
    Ok(tracks_from(&envelope.data, limit))
}

/// 长音频专辑列表；映射成 `Playlist` 供现有歌单浏览界面直接使用。
pub async fn long_audio_playlists(
    client: &KugouClient,
    limit: usize,
) -> Result<Vec<Playlist>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let params = BTreeMap::from([
        ("api_ver".to_string(), "2".to_string()),
        ("gender".to_string(), "0".to_string()),
        ("sort".to_string(), "0".to_string()),
        ("tag_id".to_string(), "906".to_string()),
        ("free".to_string(), "1".to_string()),
        ("status".to_string(), "0".to_string()),
        ("page".to_string(), "1".to_string()),
        ("page_size".to_string(), limit.to_string()),
        ("clientver".to_string(), "20789".to_string()),
    ]);
    let envelope = client.get(ENDPOINT_LONG_LIST, params, None).await?;
    let mut out = Vec::new();
    for object in extract::objects(&envelope.data) {
        let value = Value::Object(object.clone());
        let Some(id) = extract::text(&value, &["album_id", "albumid", "id"]) else {
            continue;
        };
        if !value.as_object().is_some_and(|map| {
            map.keys().any(|key| {
                key.eq_ignore_ascii_case("album_name") || key.eq_ignore_ascii_case("title")
            })
        }) {
            continue;
        }
        out.push(Playlist {
            source: ID,
            playlist_id: format!("{LONG_PREFIX}{id}"),
            title: extract::text(&value, &["album_name", "name", "title"])
                .unwrap_or_else(|| "未知长音频".into()),
            creator: extract::text(&value, &["author", "nickname", "anchor_name"]),
            cover_url: extract::cover_url(
                &value,
                &["cover", "img", "image", "album_img", "sizable_cover"],
            ),
            track_count: extract::integer(&value, &["audio_count", "song_count", "episode_count"])
                .or_else(|| extract::integer(&value, &["audio_total"]))
                .and_then(|value| u32::try_from(value).ok()),
        });
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

async fn long_tracks(
    client: &KugouClient,
    _config: &LiveConfig,
    album_id: &str,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    let body = json!({
        "album_id": album_id,
        "area_code": 1,
        "tagid": 0,
        "page": 1,
        "pagesize": limit.min(100),
    });
    let envelope = client
        .post_with_tid(
            ENDPOINT_LONG_TRACKS,
            BTreeMap::new(),
            &body,
            Some("openapi.kugou.com"),
            "78",
        )
        .await?;
    Ok(tracks_from(&envelope.data, limit))
}

fn tracks_from(data: &Value, limit: usize) -> Vec<Track> {
    let mut seen = std::collections::BTreeSet::new();
    extract::song_objects(data)
        .into_iter()
        .filter_map(|object| extract::song_track(&Value::Object(object.clone())))
        .filter(|track| seen.insert(track.source_id.clone()))
        .take(limit)
        .collect()
}
