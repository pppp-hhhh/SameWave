//! 酷狗官方榜单。
//!
//! 榜单在统一模型里映射成「歌单」，id 加 `rank:` 前缀，避免与用户歌单的
//! `global_collection_id` 冲突。详情与曲目仍走官方榜单接口。

use super::client::KugouClient;
use super::config::LiveConfig;
use super::extract;
use super::ID;
use music_core::{PlatformError, Playlist, PlaylistDetail, RankingBoard, Track};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const ENDPOINT_LIST: &str = "/ocean/v6/rank/list";
pub const ENDPOINT_INFO: &str = "/ocean/v6/rank/info";
pub const ENDPOINT_AUDIO: &str = "/openapi/kmr/v2/rank/audio";
pub const ENDPOINT_REC: &str = "/mobileservice/api/v5/rank/rec_rank_list";
pub const PREFIX: &str = "rank:";
const TID_RANK_AUDIO: &str = "369";
const MAX_RESULTS: usize = 10_000;

pub async fn playlists(client: &KugouClient, limit: usize) -> Result<Vec<Playlist>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    Ok(rank_values(client, limit)
        .await?
        .into_iter()
        .filter_map(|value| {
            let board = board_from_value(&value)?;
            let track_count =
                total_from_value(&value).or_else(|| u32::try_from(board.tracks.len()).ok());
            Some(Playlist {
                source: ID,
                playlist_id: format!("{PREFIX}{}", board.board_id),
                title: board.name,
                creator: Some("酷狗官方".into()),
                cover_url: board.cover_url,
                track_count,
            })
        })
        .collect())
}

async fn rank_values(client: &KugouClient, limit: usize) -> Result<Vec<Value>, PlatformError> {
    let params = BTreeMap::from([
        ("plat".to_string(), "2".to_string()),
        ("withsong".to_string(), "1".to_string()),
        ("parentid".to_string(), "0".to_string()),
    ]);
    let envelope = match client.get(ENDPOINT_LIST, params.clone(), None).await {
        Ok(envelope) => envelope,
        Err(error) => {
            tracing::debug!(error = %error, "酷狗榜单列表失败，尝试推荐榜");
            client.get(ENDPOINT_REC, BTreeMap::new(), None).await?
        }
    };
    let mut values = Vec::new();
    for value in rank_objects(&envelope.data) {
        if board_from_value(&value).is_some() {
            values.push(value);
            if values.len() >= limit {
                break;
            }
        }
    }
    Ok(values)
}

pub async fn detail(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
) -> Result<PlaylistDetail, PlatformError> {
    let rank_id = strip_prefix(playlist_id)?;
    let params = BTreeMap::from([
        ("rank_cid".to_string(), "0".to_string()),
        ("rankid".to_string(), rank_id.to_string()),
        ("with_album_img".to_string(), "1".to_string()),
        ("zone".to_string(), String::new()),
    ]);
    let info = client.get(ENDPOINT_INFO, params, None).await?.data;
    let value = extract::first_object(&info)
        .map(|value| Value::Object(value.clone()))
        .unwrap_or(info);
    let board = board_from_value(&value)
        .or_else(|| boards_placeholder(rank_id))
        .ok_or_else(|| PlatformError::unavailable(ID, format!("酷狗榜单 {rank_id} 不存在")))?;
    let tracks = tracks(client, config, rank_id, 1, 30).await?;
    let track_ids = tracks.iter().map(|track| track.source_id.clone()).collect();

    Ok(PlaylistDetail {
        playlist: Playlist {
            source: ID,
            playlist_id: format!("{PREFIX}{rank_id}"),
            title: board.name,
            creator: Some("酷狗官方".into()),
            cover_url: board.cover_url,
            track_count: Some(tracks.len() as u32),
        },
        description: board.description,
        tags: Vec::new(),
        subscribed: false,
        is_private: false,
        creator_id: None,
        play_count: None,
        track_ids,
        tracks,
    })
}

pub async fn playlist_tracks(
    client: &KugouClient,
    config: &LiveConfig,
    playlist_id: &str,
    offset: usize,
    limit: Option<usize>,
) -> Result<Vec<Track>, PlatformError> {
    let rank_id = strip_prefix(playlist_id)?;
    if limit == Some(0) {
        return Ok(Vec::new());
    }
    let page_size = 30;
    let mut page = offset / page_size + 1;
    let mut skip = offset % page_size;
    let mut out = Vec::new();
    let mut fetched = 0usize;
    let mut previous_page: Option<Vec<Value>> = None;
    loop {
        let (raw_page, mut items) = page_payload(client, config, rank_id, page, page_size).await?;
        let raw_count = raw_page.len();
        if raw_count == 0 || previous_page.as_ref() == Some(&raw_page) {
            break;
        }
        previous_page = Some(raw_page);
        if skip > 0 {
            let drain = skip.min(items.len());
            items.drain(0..drain);
            skip -= drain;
        }
        out.extend(items);
        fetched = fetched.saturating_add(raw_count);
        if limit.is_some_and(|limit| out.len() >= limit)
            || fetched >= MAX_RESULTS
            || out.len() >= MAX_RESULTS
            || raw_count < page_size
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

pub fn is_rank_id(value: &str) -> bool {
    value.trim().starts_with(PREFIX)
}

async fn tracks(
    client: &KugouClient,
    config: &LiveConfig,
    rank_id: &str,
    page: usize,
    page_size: usize,
) -> Result<Vec<Track>, PlatformError> {
    Ok(page_payload(client, config, rank_id, page, page_size)
        .await?
        .1)
}

/// 一次请求同时返回原始行与可映射曲目，分页判断和映射共用同一响应。
async fn page_payload(
    client: &KugouClient,
    _config: &LiveConfig,
    rank_id: &str,
    page: usize,
    page_size: usize,
) -> Result<(Vec<Value>, Vec<Track>), PlatformError> {
    let body = json!({
        "show_portrait_mv": 1,
        "show_type_total": 1,
        "filter_original_remarks": 1,
        "area_code": 1,
        "pagesize": page_size,
        "rank_cid": 0,
        "type": 1,
        "page": page,
        "rank_id": rank_id,
    });
    let envelope = client
        .post_with_tid(ENDPOINT_AUDIO, BTreeMap::new(), &body, None, TID_RANK_AUDIO)
        .await?;
    let rows = row_values(&envelope.data);
    let items = extract::song_objects(&envelope.data)
        .into_iter()
        .filter_map(|value| extract::song_track(&Value::Object(value.clone())))
        .collect();
    Ok((rows, items))
}

/// 榜单页里的原始记录行。
///
/// 榜单页可能混有无法映射成 `Track` 的占位行；分页是否结束必须看原始行数，
/// 否则一整页占位行会被误判成末页。
fn row_values(value: &Value) -> Vec<Value> {
    fn find_rows(value: &Value) -> Option<&Vec<Value>> {
        match value {
            Value::Array(items) => Some(items),
            Value::Object(map) => ["songlist", "song_list", "songs", "list", "data"]
                .iter()
                .filter_map(|key| map.get(*key))
                .find_map(find_rows),
            _ => None,
        }
    }
    find_rows(value)
        .map(|rows| rows.iter().filter(|row| row.is_object()).cloned().collect())
        .unwrap_or_default()
}

fn rank_objects(value: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    collect_rank_objects(value, &mut out);
    out
}

fn collect_rank_objects(value: &Value, out: &mut Vec<Value>) {
    match value {
        Value::Array(items) => {
            for item in items {
                collect_rank_objects(item, out);
            }
        }
        Value::Object(map) => {
            let is_rank = map.keys().any(|key| key.eq_ignore_ascii_case("rankid"))
                || map.keys().any(|key| key.eq_ignore_ascii_case("rank_name"));
            if is_rank {
                out.push(Value::Object(map.clone()));
            } else {
                for child in map.values() {
                    if child.is_array() || child.is_object() {
                        collect_rank_objects(child, out);
                    }
                }
            }
        }
        _ => {}
    }
}

fn board_from_value(value: &Value) -> Option<RankingBoard> {
    let id = extract::text(value, &["rankid", "rank_id", "id"])?;
    if id.trim().is_empty() {
        return None;
    }
    Some(RankingBoard {
        source: ID,
        board_id: id,
        name: extract::text(value, &["rankname", "rank_name", "name", "title"])
            .unwrap_or_else(|| "未知榜单".into()),
        cover_url: extract::cover_url(
            value,
            &["imgurl", "img", "image", "cover", "sizable_cover", "pic"],
        ),
        description: extract::text(value, &["intro", "description", "desc"]),
        update_frequency: extract::text(value, &["update_frequency", "update_rate", "frequency"]),
        tracks: extract::song_objects(value)
            .into_iter()
            .filter_map(|object| extract::song_track(&Value::Object(object.clone())))
            .collect(),
    })
}

fn total_from_value(value: &Value) -> Option<u32> {
    value
        .get("extra")
        .and_then(|extra| extra.get("resp"))
        .and_then(|resp| extract::integer(resp, &["all_total", "song_total", "total"]))
        .or_else(|| extract::integer(value, &["song_count", "songcount", "total"]))
        .and_then(|total| u32::try_from(total).ok())
}

fn boards_placeholder(id: &str) -> Option<RankingBoard> {
    let id = id.trim();
    (!id.is_empty()).then(|| RankingBoard {
        source: ID,
        board_id: id.to_string(),
        name: format!("榜单 {id}"),
        cover_url: None,
        description: None,
        update_frequency: None,
        tracks: Vec::new(),
    })
}

fn strip_prefix(value: &str) -> Result<&str, PlatformError> {
    let value = value.trim();
    let id = value.strip_prefix(PREFIX).unwrap_or(value).trim();
    if id.is_empty() {
        return Err(PlatformError::bad_response(ID, "榜单 id 不能为空"));
    }
    Ok(id)
}
