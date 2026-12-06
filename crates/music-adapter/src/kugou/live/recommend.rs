//! 酷狗每日推荐、私人 FM 与推荐歌单。

use super::client::KugouClient;
use super::config::LiveConfig;
use super::extract;
use super::sign::sign_meta;
use super::ID;
use music_core::{PlatformError, Playlist, Track};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const ENDPOINT_DAILY: &str = "/everyday_song_recommend";
pub const ENDPOINT_FM: &str = "/v1/rcmd_list";
pub const ROUTER_DAILY: &str = "everydayrec.service.kugou.com";
pub const ROUTER_FM: &str = "fm.service.kugou.com";

pub async fn daily(
    client: &KugouClient,
    config: &LiveConfig,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    require_login(config)?;
    let params = BTreeMap::from([("platform".to_string(), "ios".to_string())]);
    let envelope = client
        .post(ENDPOINT_DAILY, params, &Value::Null, Some(ROUTER_DAILY))
        .await?;
    Ok(tracks_from(&envelope.data, limit))
}

pub async fn personal_fm(
    client: &KugouClient,
    config: &LiveConfig,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    require_login(config)?;
    let clienttime = now_millis();
    let body = json!({
        "appid": config.appid,
        "clientver": config.clientver,
        "clienttime": clienttime,
        "mid": config.device.mid,
        "key": sign_meta(&clienttime.to_string(), &config.appid, &config.clientver, &config.sign_salt),
        "rcmdsongcount": limit.min(100),
        "level": 0,
        "area_code": 1,
        "get_tracker": 1,
        "uid": 0,
    });
    let envelope = client
        .post(ENDPOINT_FM, BTreeMap::new(), &body, Some(ROUTER_FM))
        .await?;
    Ok(tracks_from(&envelope.data, limit))
}

fn now_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default()
}

pub async fn recommended_playlists(
    client: &KugouClient,
    config: &LiveConfig,
    limit: usize,
    offset: usize,
) -> Result<Vec<Playlist>, PlatformError> {
    super::playlist::square(client, config, "全部", "hot", limit, offset).await
}

/// 场景音乐模块的曲目。不暴露在统一 trait 里，但 CLI/后续界面可直接调用。
pub async fn scene_tracks(
    client: &KugouClient,
    config: &LiveConfig,
    scene_id: &str,
    module_id: Option<&str>,
    tag: Option<&str>,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let (module_id, tag) = resolve_scene(client, scene_id, module_id, tag).await?;
    let body = json!({
        "appid": config.appid,
        "clientver": config.clientver,
        "token": config.token.as_deref().unwrap_or(""),
        "userid": config.userid.as_deref().unwrap_or("0"),
    });
    let params = BTreeMap::from([
        ("scene_id".to_string(), scene_id.to_string()),
        ("module_id".to_string(), module_id),
        ("tag".to_string(), tag),
        ("page".to_string(), "1".to_string()),
        ("page_size".to_string(), limit.to_string()),
    ]);
    let envelope = client
        .post("/scene/v1/scene/audio_list", params, &body, None)
        .await?;
    Ok(tracks_from(&envelope.data, limit))
}

/// 场景列表里同时带一级模块与标签。缺省参数时自动取第一个模块/标签，
/// 但保留按 tag id 或 tag 名称指定的能力。
async fn resolve_scene(
    client: &KugouClient,
    scene_id: &str,
    module_id: Option<&str>,
    tag: Option<&str>,
) -> Result<(String, String), PlatformError> {
    if let (Some(module_id), Some(tag)) = (module_id, tag) {
        return Ok((module_id.to_string(), tag.to_string()));
    }
    let envelope = client
        .get("/scene/v1/scene/list", BTreeMap::new(), None)
        .await?;
    let scene = extract::objects(&envelope.data)
        .into_iter()
        .find(|object| {
            object
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case("scene_id"))
                .is_some_and(|(_, value)| extract::scalar_text(value).as_deref() == Some(scene_id))
        })
        .ok_or_else(|| PlatformError::bad_response(ID, format!("找不到场景 {scene_id}")));
    let scene = scene?;
    let music_tag = scene
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("music_tag"))
        .map(|(_, value)| value);
    let resolved_module = module_id
        .map(str::to_string)
        .or_else(|| music_tag.and_then(|value| extract::text(value, &["module_id"])))
        .ok_or_else(|| PlatformError::bad_response(ID, "场景缺少 module_id"))?;
    let extras = music_tag
        .and_then(|value| value.get("module_extra"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let resolved_tag = tag
        .map(str::to_string)
        .or_else(|| {
            extras
                .first()
                .and_then(|value| extract::text(value, &["tag_id"]))
        })
        .ok_or_else(|| PlatformError::bad_response(ID, "场景缺少 tag_id"))?;
    if !resolved_tag.chars().all(|ch| ch.is_ascii_digit()) {
        let matched = extras
            .iter()
            .find(|value| {
                extract::text(value, &["tag_name"]).as_deref() == Some(resolved_tag.as_str())
            })
            .and_then(|value| extract::text(value, &["tag_id"]))
            .ok_or_else(|| {
                PlatformError::bad_response(ID, format!("找不到场景标签 {resolved_tag}"))
            })?;
        return Ok((resolved_module, matched));
    }
    Ok((resolved_module, resolved_tag))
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

fn require_login(config: &LiveConfig) -> Result<(), PlatformError> {
    config
        .token
        .as_deref()
        .filter(|token| !token.trim().is_empty())
        .map(|_| ())
        .ok_or(PlatformError::Unauthorized { platform: ID })
}
