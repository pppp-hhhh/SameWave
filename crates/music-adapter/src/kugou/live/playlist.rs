//! 酷狗歌单读取。
//!
//! 公开歌单走 `pubsongs.kugou.com`，用户歌单走
//! `cloudlist.service.kugou.com`。写操作在相邻的 `playlist_write` 模块，
//! 使用云歌单的 AES/RSA 封装。

use super::client::{now_secs, value_i64, KugouClient};
use super::config::LiveConfig;
use super::dto::{PlaylistRecord, SongRecord};
use super::extract;
use super::sign::sign_meta;
use super::{decode_page, map, ID};
use music_core::{PlatformError, Playlist, PlaylistDetail, Track};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const ENDPOINT_DETAIL: &str = "/v3/get_list_info";
pub const ENDPOINT_PUBLIC_TRACKS: &str = "/pubsongs/v2/get_other_list_file_nofilt";
pub const ENDPOINT_MY_PLAYLISTS: &str = "/v7/get_all_list";
pub const ENDPOINT_USER_TRACKS: &str = "/v4/get_list_all_file_v3";
pub const ENDPOINT_SQUARE: &str = "/v2/special_recommend";

pub const ROUTER_PUBSONGS: &str = "pubsongs.kugou.com";
pub const ROUTER_CLOUDLIST: &str = "cloudlist.service.kugou.com";
pub const ROUTER_SQUARE: &str = "specialrec.service.kugou.com";

const PAGE_SIZE: usize = 30;
const MAX_RESULTS: usize = 10_000;

pub async fn detail(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
) -> Result<PlaylistDetail, PlatformError> {
    let playlist_id = non_empty_id(playlist_id)?;
    let userid = userid_number(config);
    let body = json!({
        "data": [{ "global_collection_id": playlist_id }],
        "userid": userid,
        "token": config.token.as_deref().unwrap_or(""),
    });
    let envelope = client
        .post(
            ENDPOINT_DETAIL,
            BTreeMap::new(),
            &body,
            Some(ROUTER_PUBSONGS),
        )
        .await?;
    let value = first_object(&envelope.data)
        .ok_or_else(|| PlatformError::unavailable(ID, format!("歌单 {playlist_id} 不存在")))?;
    let record: PlaylistRecord = serde_json::from_value(value.clone())
        .map_err(|error| PlatformError::bad_response(ID, format!("歌单详情解析失败: {error}")))?;
    let mut playlist = map::playlist_from_record(record);
    if playlist.playlist_id.is_empty() {
        playlist.playlist_id = playlist_id.to_string();
    }
    let tracks = tracks_from_value(value);
    let track_ids = tracks
        .iter()
        .map(|track| track.source_id.clone())
        .collect::<Vec<_>>();

    Ok(PlaylistDetail {
        playlist,
        description: text_field(value, &["intro", "description", "desc"]),
        tags: tags_field(value),
        subscribed: bool_field(value, &["subscribed", "is_subscribed", "is_collect"])
            .unwrap_or(false),
        is_private: bool_field(value, &["is_private", "private", "is_pri"]).unwrap_or(false),
        creator_id: text_field(
            value,
            &["list_create_userid", "create_userid", "userid", "uid"],
        ),
        play_count: int_field(value, &["play_count", "playcount"])
            .and_then(|value| u64::try_from(value).ok()),
        track_ids,
        tracks,
    })
}

/// 用户歌单在公开详情接口里不可读，因此从“我的歌单”列表补一条详情。
pub async fn my_detail(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
) -> Result<Option<PlaylistDetail>, PlatformError> {
    if config.token.is_none() {
        return Ok(None);
    }
    let playlists = my_playlists(client, config, None, 0).await?;
    let Some(playlist) = playlists
        .into_iter()
        .find(|playlist| playlist.playlist_id == playlist_id)
    else {
        return Ok(None);
    };
    Ok(Some(PlaylistDetail {
        playlist,
        description: None,
        tags: Vec::new(),
        subscribed: false,
        is_private: false,
        creator_id: config.userid.clone(),
        play_count: None,
        track_ids: Vec::new(),
        tracks: Vec::new(),
    }))
}

pub async fn my_playlists(
    client: &KugouClient,
    config: &LiveConfig,
    limit: Option<usize>,
    offset: usize,
) -> Result<Vec<Playlist>, PlatformError> {
    let token = config
        .token
        .as_deref()
        .filter(|token| !token.trim().is_empty())
        .ok_or(PlatformError::Unauthorized { platform: ID })?;
    if limit == Some(0) {
        return Ok(Vec::new());
    }

    let userid = config.userid.as_deref().unwrap_or("0");
    let page_size = PAGE_SIZE;
    let mut page = offset / PAGE_SIZE + 1;
    let mut skip = offset % PAGE_SIZE;
    let mut out = Vec::new();
    let mut fetched = 0usize;
    let mut previous_page: Option<Vec<Value>> = None;

    loop {
        let body = json!({
            "userid": userid,
            "token": token,
            "total_ver": 979,
            "type": 2,
            "page": page,
            "pagesize": page_size,
        });
        let params = BTreeMap::from([
            ("plat".to_string(), "1".to_string()),
            ("userid".to_string(), userid.to_string()),
            ("token".to_string(), token.to_string()),
        ]);
        let envelope = client
            .post(ENDPOINT_MY_PLAYLISTS, params, &body, Some(ROUTER_CLOUDLIST))
            .await?;
        let raw_page = raw_page_items(&envelope.data);
        let raw_count = raw_page.iter().filter(|item| item.is_object()).count();
        if raw_count == 0 || previous_page.as_ref() == Some(&raw_page) {
            break;
        }
        previous_page = Some(raw_page);
        let mut page_items = playlists_from_value(&envelope.data);
        if skip > 0 {
            let drain = skip.min(page_items.len());
            page_items.drain(0..drain);
            skip -= drain;
        }
        out.extend(page_items);
        fetched = fetched.saturating_add(raw_count);

        if limit.is_some_and(|limit| out.len() >= limit)
            || raw_count == 0
            || fetched >= MAX_RESULTS
            || out.len() >= MAX_RESULTS
        {
            break;
        }
        page += 1;
    }

    if let Some(limit) = limit {
        out.truncate(limit);
    }
    Ok(out)
}

pub async fn tracks(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
    offset: usize,
    limit: Option<usize>,
) -> Result<Vec<Track>, PlatformError> {
    let playlist_id = non_empty_id(playlist_id)?;
    if limit == Some(0) {
        return Ok(Vec::new());
    }

    match public_tracks(client, playlist_id, offset, limit).await {
        Ok(tracks) => Ok(tracks),
        Err(error) if config.token.is_none() => Err(error),
        Err(_) => user_tracks(client, config, playlist_id, offset, limit).await,
    }
}

/// 歌单广场 / 首页推荐歌单。
pub async fn square(
    client: &KugouClient,
    config: &LiveConfig,
    cat: &str,
    order: &str,
    limit: usize,
    offset: usize,
) -> Result<Vec<Playlist>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let clienttime = now_secs();
    let category_id = category_id(cat)?;
    let sort = match order.trim().to_ascii_lowercase().as_str() {
        "hot" | "最热" => 1,
        "new" | "最新" => 2,
        other => {
            return Err(PlatformError::bad_response(
                ID,
                format!("歌单广场排序只支持 hot | new，收到 {other}"),
            ))
        }
    };
    let body = json!({
        "appid": config.appid,
        "mid": config.device.mid,
        "clientver": config.clientver,
        "platform": "android",
        "clienttime": clienttime,
        "userid": config.userid.as_deref().unwrap_or("0"),
        "module_id": 1,
        "page": offset / limit.max(1) + 1,
        "pagesize": limit,
        "key": sign_meta(&clienttime.to_string(), &config.appid, &config.clientver, &config.sign_salt),
        "special_recommend": {
            "withtag": 1,
            "withsong": 1,
            "sort": sort,
            "ugc": 1,
            "is_selected": 0,
            "withrecommend": 1,
            "area_code": 1,
            "categoryid": category_id,
        },
        "req_multi": 1,
        "retrun_min": 5,
        "return_special_falg": 1,
    });
    let envelope = client
        .post(ENDPOINT_SQUARE, BTreeMap::new(), &body, Some(ROUTER_SQUARE))
        .await?;

    let mut out = Vec::new();
    for value in square_items(&envelope.data) {
        let Ok(record) = serde_json::from_value::<PlaylistRecord>(value) else {
            continue;
        };
        let playlist = map::playlist_from_record(record);
        if playlist.playlist_id.is_empty()
            || out
                .iter()
                .any(|existing: &Playlist| existing.playlist_id == playlist.playlist_id)
        {
            continue;
        }
        out.push(playlist);
        if out.len() >= limit.saturating_add(offset) {
            break;
        }
    }
    Ok(out.into_iter().skip(offset).take(limit).collect())
}

fn square_items(data: &Value) -> Vec<Value> {
    if let Some(items) = data.as_array() {
        return items.clone();
    }
    for key in ["special_list", "playlists", "list"] {
        if let Some(items) = data.get(key).and_then(Value::as_array) {
            return items.clone();
        }
    }
    extract::objects(data)
        .into_iter()
        .map(|object| Value::Object(object.clone()))
        .collect()
}

/// 保留原始字段的曲目记录；删除曲目需要 `fileid`，统一 `Track` 不携带它。
pub async fn raw_track_values(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
    offset: usize,
    limit: Option<usize>,
) -> Result<Vec<Value>, PlatformError> {
    let playlist_id = non_empty_id(playlist_id)?;
    if limit == Some(0) {
        return Ok(Vec::new());
    }
    match public_raw_values(client, playlist_id, offset, limit).await {
        Ok(values) if !values.is_empty() => Ok(values),
        Ok(_) if config.token.is_none() => Ok(Vec::new()),
        Ok(_) | Err(_) if config.token.is_some() => {
            user_raw_values(client, config, playlist_id, offset, limit).await
        }
        Ok(_) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

async fn public_raw_values(
    client: &KugouClient,
    playlist_id: &str,
    offset: usize,
    limit: Option<usize>,
) -> Result<Vec<Value>, PlatformError> {
    let mut current = offset;
    let page_size = PAGE_SIZE;
    let mut out = Vec::new();
    let mut fetched = 0usize;
    let mut previous_page: Option<Vec<Value>> = None;
    loop {
        let params = BTreeMap::from([
            ("area_code".to_string(), "1".to_string()),
            ("begin_idx".to_string(), current.to_string()),
            ("plat".to_string(), "1".to_string()),
            ("type".to_string(), "1".to_string()),
            ("mode".to_string(), "1".to_string()),
            ("personal_switch".to_string(), "1".to_string()),
            (
                "extend_fields".to_string(),
                "abtags,hot_cmt,popularization".to_string(),
            ),
            ("pagesize".to_string(), page_size.to_string()),
            ("global_collection_id".to_string(), playlist_id.to_string()),
        ]);
        let envelope = client.get(ENDPOINT_PUBLIC_TRACKS, params, None).await?;
        let raw_page = raw_page_items(&envelope.data);
        let raw_count = raw_page.iter().filter(|item| item.is_object()).count();
        if raw_count == 0 || previous_page.as_ref() == Some(&raw_page) {
            break;
        }
        previous_page = Some(raw_page);
        let page = raw_song_values(&envelope.data);
        out.extend(page);
        current = current.saturating_add(raw_count.max(1));
        fetched = fetched.saturating_add(raw_count);
        if raw_count == 0
            || limit.is_some_and(|limit| out.len() >= limit)
            || fetched >= MAX_RESULTS
            || out.len() >= MAX_RESULTS
        {
            break;
        }
    }
    if let Some(limit) = limit {
        out.truncate(limit);
    }
    Ok(out)
}

async fn user_raw_values(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
    offset: usize,
    limit: Option<usize>,
) -> Result<Vec<Value>, PlatformError> {
    let token = config
        .token
        .as_deref()
        .filter(|token| !token.trim().is_empty())
        .ok_or(PlatformError::Unauthorized { platform: ID })?;
    let userid = config.userid.as_deref().unwrap_or("0");
    let page_size = limit.unwrap_or(PAGE_SIZE).min(PAGE_SIZE).max(1);
    let mut page = offset / page_size + 1;
    let mut skip = offset % page_size;
    let mut out = Vec::new();
    let mut fetched = 0usize;
    let mut previous_page: Option<Vec<Value>> = None;
    loop {
        let body = json!({
            "listid": playlist_id,
            "userid": userid,
            "type": 0,
            "page": page,
            "pagesize": page_size,
            "area_code": 1,
            "allplatform": 1,
            "show_cover": 1,
            "token": token,
        });
        let envelope = client
            .post(
                ENDPOINT_USER_TRACKS,
                BTreeMap::new(),
                &body,
                Some(ROUTER_CLOUDLIST),
            )
            .await?;
        let raw_page = raw_page_items(&envelope.data);
        let raw_count = raw_page.iter().filter(|item| item.is_object()).count();
        if raw_count == 0 || previous_page.as_ref() == Some(&raw_page) {
            break;
        }
        previous_page = Some(raw_page);
        let mut page_items = raw_song_values(&envelope.data);
        if skip > 0 {
            let drain = skip.min(page_items.len());
            page_items.drain(0..drain);
            skip -= drain;
        }
        out.extend(page_items);
        fetched = fetched.saturating_add(raw_count);
        if raw_count == 0
            || limit.is_some_and(|limit| out.len() >= limit)
            || fetched >= MAX_RESULTS
            || out.len() >= MAX_RESULTS
        {
            break;
        }
        page += 1;
    }
    if let Some(limit) = limit {
        out.truncate(limit);
    }
    Ok(out)
}

fn raw_song_values(data: &Value) -> Vec<Value> {
    extract::objects(data)
        .into_iter()
        .filter(|object| {
            object
                .keys()
                .any(|key| matches!(key.as_str(), "hash" | "Hash" | "FileHash"))
        })
        .map(|object| Value::Object(object.clone()))
        .collect()
}

pub(super) fn category_id(cat: &str) -> Result<i64, PlatformError> {
    match cat.trim().to_ascii_lowercase().as_str() {
        "" | "全部" | "推荐" | "all" | "recommend" => Ok(0),
        "hires" | "hi-res" | "hi_res" | "high" => Ok(11292),
        "华语" | "国语" | "中文" | "mandarin" => Ok(84),
        "欧美" | "英语" | "英文" | "english" | "western" => Ok(20),
        "粤语" | "cantonese" => Ok(19),
        "日语" | "japanese" => Ok(21),
        "韩语" | "korean" => Ok(23),
        "闽南语" => Ok(22),
        "小语种" => Ok(24),
        "法语" | "french" => Ok(570),
        "流行" | "pop" => Ok(9),
        "古风" => Ok(574),
        "电子" | "electronic" => Ok(33),
        "民谣" | "folk" => Ok(83),
        "摇滚" | "rock" => Ok(27),
        "说唱" | "rap" | "hiphop" | "hip-hop" => Ok(31),
        "r&b" | "rnb" => Ok(30),
        "古典" | "classical" => Ok(28),
        "乡村" | "country" => Ok(15),
        "爵士" | "jazz" => Ok(32),
        "新世纪" => Ok(650),
        "布鲁斯" | "blues" => Ok(94),
        "拉丁" | "latin" => Ok(1057),
        "轻音乐" => Ok(34),
        "中国传统" => Ok(1108),
        "金属" | "metal" => Ok(29),
        "雷鬼" | "reggae" => Ok(92),
        "另类" | "独立" | "另类独立" => Ok(1078),
        "后摇" => Ok(1079),
        "中国风" => Ok(11),
        "精选" => Ok(1084),
        "经典" => Ok(12),
        "网络" => Ok(35),
        "游戏" | "game" => Ok(74),
        "dj" | "dj热碟" => Ok(17),
        "情歌" | "情歌对唱" => Ok(68),
        "舞曲" | "dance" => Ok(10),
        "ktv" => Ok(72),
        "影视" => Ok(79),
        "翻唱" => Ok(638),
        "acg" => Ok(77),
        "现场" | "live" => Ok(680),
        "综艺" => Ok(80),
        "儿童" => Ok(1110),
        "器乐" | "器乐演奏" => Ok(682),
        "官方歌单" => Ok(1085),
        "铃声" => Ok(629),
        other => other.parse::<i64>().map_err(|_| {
            PlatformError::bad_response(
                ID,
                format!(
                    "未知歌单分类 {other}；可传数字 category_id，或使用华语/国语/流行/古风/民谣/摇滚/电子/说唱/轻音乐/日语/韩语/粤语等名称"
                ),
            )
        }),
    }
}

async fn public_tracks(
    client: &KugouClient,
    playlist_id: &str,
    offset: usize,
    limit: Option<usize>,
) -> Result<Vec<Track>, PlatformError> {
    let mut current = offset;
    let page_size = PAGE_SIZE;
    let mut out = Vec::new();
    let mut fetched = 0usize;
    let mut previous_page: Option<Vec<Value>> = None;
    loop {
        let params = BTreeMap::from([
            ("area_code".to_string(), "1".to_string()),
            ("begin_idx".to_string(), current.to_string()),
            ("plat".to_string(), "1".to_string()),
            ("type".to_string(), "1".to_string()),
            ("mode".to_string(), "1".to_string()),
            ("personal_switch".to_string(), "1".to_string()),
            (
                "extend_fields".to_string(),
                "abtags,hot_cmt,popularization".to_string(),
            ),
            ("pagesize".to_string(), page_size.to_string()),
            ("global_collection_id".to_string(), playlist_id.to_string()),
        ]);
        let envelope = client.get(ENDPOINT_PUBLIC_TRACKS, params, None).await?;
        let raw_page = raw_page_items(&envelope.data);
        let raw_count = raw_page.iter().filter(|item| item.is_object()).count();
        if raw_count == 0 || previous_page.as_ref() == Some(&raw_page) {
            break;
        }
        previous_page = Some(raw_page);
        let page = decode_songs(&envelope.data)?;
        tracing::debug!(songs = page.len(), "酷狗公开歌单曲目已解析");
        out.extend(page);
        current = current.saturating_add(raw_count.max(1));
        fetched = fetched.saturating_add(raw_count);
        if raw_count == 0
            || limit.is_some_and(|limit| out.len() >= limit)
            || fetched >= MAX_RESULTS
            || out.len() >= MAX_RESULTS
        {
            break;
        }
    }
    if let Some(limit) = limit {
        out.truncate(limit);
    }
    Ok(out)
}

async fn user_tracks(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
    offset: usize,
    limit: Option<usize>,
) -> Result<Vec<Track>, PlatformError> {
    let token = config
        .token
        .as_deref()
        .filter(|token| !token.trim().is_empty())
        .ok_or(PlatformError::Unauthorized { platform: ID })?;
    let userid = config.userid.as_deref().unwrap_or("0");
    let page_size = limit.unwrap_or(PAGE_SIZE).min(PAGE_SIZE).max(1);
    let mut page = offset / page_size + 1;
    let mut skip = offset % page_size;
    let mut out = Vec::new();
    let mut fetched = 0usize;
    let mut previous_page: Option<Vec<Value>> = None;

    loop {
        let body = json!({
            "listid": playlist_id,
            "userid": userid,
            "type": 0,
            "page": page,
            "pagesize": page_size,
            "area_code": 1,
            "allplatform": 1,
            "show_cover": 1,
            "token": token,
        });
        let envelope = client
            .post(
                ENDPOINT_USER_TRACKS,
                BTreeMap::new(),
                &body,
                Some(ROUTER_CLOUDLIST),
            )
            .await?;
        let raw_page = raw_page_items(&envelope.data);
        let raw_count = raw_page.iter().filter(|item| item.is_object()).count();
        if raw_count == 0 || previous_page.as_ref() == Some(&raw_page) {
            break;
        }
        previous_page = Some(raw_page);
        let mut page_items = decode_songs(&envelope.data)?;
        if skip > 0 {
            let drain = skip.min(page_items.len());
            page_items.drain(0..drain);
            skip -= drain;
        }
        out.extend(page_items);
        fetched = fetched.saturating_add(raw_count);
        if raw_count == 0
            || limit.is_some_and(|limit| out.len() >= limit)
            || fetched >= MAX_RESULTS
            || out.len() >= MAX_RESULTS
        {
            break;
        }
        page += 1;
    }
    if let Some(limit) = limit {
        out.truncate(limit);
    }
    Ok(out)
}

fn decode_songs(data: &Value) -> Result<Vec<Track>, PlatformError> {
    Ok(decode_page::<SongRecord>(data)?
        .into_iter()
        .map(map::track_from_song)
        .filter(|track| !track.source_id.is_empty())
        .collect())
}

fn tracks_from_value(value: &Value) -> Vec<Track> {
    ["songs", "song_list", "file_list", "files"]
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_array))
        .and_then(|items| {
            serde_json::from_value::<Vec<SongRecord>>(Value::Array(items.clone())).ok()
        })
        .unwrap_or_default()
        .into_iter()
        .map(map::track_from_song)
        .filter(|track| !track.source_id.is_empty())
        .collect()
}

fn playlists_from_value(data: &Value) -> Vec<Playlist> {
    find_array(data)
        .and_then(|items| {
            serde_json::from_value::<Vec<PlaylistRecord>>(Value::Array(items.clone())).ok()
        })
        .unwrap_or_default()
        .into_iter()
        .map(map::playlist_from_record)
        .filter(|playlist| !playlist.playlist_id.is_empty())
        .collect()
}

fn find_array(value: &Value) -> Option<&Vec<Value>> {
    match value {
        Value::Array(items) => Some(items),
        Value::Object(map) => [
            "info",
            "lists",
            "list",
            "special_list",
            "songs",
            "song_list",
            "file_list",
            "files",
            "data",
        ]
        .iter()
        .filter_map(|key| map.get(*key))
        .find_map(find_array),
        _ => None,
    }
}

/// 取当前页的原始条目，用于识别服务端忽略游标后重复返回同一页。
fn raw_page_items(value: &Value) -> Vec<Value> {
    find_array(value).cloned().unwrap_or_default()
}

fn first_object(value: &Value) -> Option<&Value> {
    match value {
        Value::Object(map) => {
            for key in ["info", "lists", "list", "special_list", "data"] {
                if let Some(found) = map.get(key).and_then(first_object) {
                    return Some(found);
                }
            }
            Some(value)
        }
        Value::Array(items) => items.iter().find(|item| item.is_object()),
        _ => None,
    }
}

fn non_empty_id(playlist_id: &str) -> Result<&str, PlatformError> {
    let playlist_id = playlist_id.trim();
    if playlist_id.is_empty() {
        return Err(PlatformError::bad_response(ID, "歌单 id 不能为空"));
    }
    Ok(playlist_id)
}

fn userid_number(config: &LiveConfig) -> i64 {
    config
        .userid
        .as_deref()
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(0)
}

fn text_field(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    })
}

fn int_field(value: &Value, keys: &[&str]) -> Option<i64> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(value_i64)
            .filter(|value| *value >= 0)
    })
}

fn bool_field(value: &Value, keys: &[&str]) -> Option<bool> {
    keys.iter().find_map(|key| {
        value.get(*key).and_then(|value| match value {
            Value::Bool(value) => Some(*value),
            Value::Number(value) => value.as_i64().map(|value| value != 0),
            Value::String(value) => match value.trim() {
                "1" | "true" | "True" => Some(true),
                "0" | "false" | "False" => Some(false),
                _ => None,
            },
            _ => None,
        })
    })
}

fn tags_field(value: &Value) -> Vec<String> {
    let Some(tags) = value.get("tags") else {
        return Vec::new();
    };
    match tags {
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(str::to_string)
            .collect(),
        Value::String(tags) => tags
            .split([',', ';', '|'])
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}
