//! QQ 音乐歌单写操作。
//!
//! 公开歌单用 `tid` 读取，写操作必须用内部 `dirId`。本模块负责：
//! - 公开 `tid` -> 内部 `dirId` 解析；
//! - 新建 / 编辑 / 删除歌单；
//! - 加删曲目（`songmid` 先解析成数字 `songId` / `songType`）；
//! - 收藏 / 取消收藏他人歌单（旧版 `fcg_qm_order_diss.fcg`）。
//!
//! “我喜欢”固定 `dirId=201`，其红心写入在 `favorite.rs`。

use super::client::{comm, QqClient};
use super::detail;
use super::dto::DissData;
use super::error::map_code;
use super::playlist::{self, LIKED_DIRID};
use super::rank;
use crate::qq::ID;
use music_core::{PlatformError, Playlist};
use serde_json::{json, Map, Value};

pub const BASE_MODULE: &str = "music.musicasset.PlaylistBaseWrite";
pub const DETAIL_MODULE: &str = "music.musicasset.PlaylistDetailWrite";
pub const TAG_MODULE: &str = "music.srfDissInfo.aiDissInfo";
const BATCH_SIZE: usize = 100;

struct PlaylistSnapshot {
    dirid: i64,
    title: String,
    desc: String,
    cover: String,
    show: i64,
    tag_ids: Vec<i64>,
    tag_names: Vec<String>,
}

fn require_login(client: &QqClient) -> Result<(), PlatformError> {
    if client.config().auth.is_logged_in() {
        Ok(())
    } else {
        Err(PlatformError::Unauthorized { platform: ID })
    }
}

fn ensure_editable(id: &str) -> Result<(), PlatformError> {
    if rank::is_toplist_id(id) {
        return Err(PlatformError::config(ID, "榜单不是可编辑歌单"));
    }
    if id.trim() == LIKED_DIRID.to_string() {
        return Err(PlatformError::config(
            ID,
            "“我喜欢”歌单不支持元数据编辑；请使用 like / unlike",
        ));
    }
    Ok(())
}

fn parse_public_tid(id: &str) -> Result<i64, PlatformError> {
    id.trim()
        .parse::<i64>()
        .map_err(|_| PlatformError::bad_response(ID, format!("歌单 ID 不是数字: {id}")))
}

async fn resolve_dirid(client: &QqClient, id: &str) -> Result<(i64, i64), PlatformError> {
    let id = id.trim();
    if rank::is_toplist_id(id) {
        return Err(PlatformError::config(ID, "榜单没有可写 dirId"));
    }
    if id == LIKED_DIRID.to_string() {
        return Ok((LIKED_DIRID, 0));
    }
    let tid = parse_public_tid(id)?;

    if let Ok((_, records)) = playlist::user_playlist_records(client).await {
        if let Some(record) = records.iter().find(|record| record.tid == tid) {
            if record.dirid > 0 {
                return Ok((record.dirid, tid));
            }
        }
    }

    let page = playlist::fetch_page(client, id, 0, 1).await?;
    if let Some(info) = page.dirinfo.as_ref().filter(|info| info.dirid > 0) {
        return Ok((info.dirid, tid));
    }

    let params = vec![
        ("type".to_string(), "1".to_string()),
        ("json".to_string(), "1".to_string()),
        ("utf8".to_string(), "1".to_string()),
        ("onlysong".to_string(), "0".to_string()),
        ("disstid".to_string(), tid.to_string()),
        ("format".to_string(), "json".to_string()),
    ];
    let text = client
        .get_text(&client.config().public_playlist_endpoint, &params)
        .await?;
    let value = parse_json_or_jsonp(&text)?;
    let dirid = find_i64(&value, &["dirid", "dirId", "dir_id"]).unwrap_or(0);
    if dirid <= 0 {
        return Err(PlatformError::bad_response(
            ID,
            format!("无法把公开歌单 {tid} 解析为内部 dirId"),
        ));
    }
    Ok((dirid, tid))
}

async fn snapshot(client: &QqClient, id: &str) -> Result<PlaylistSnapshot, PlatformError> {
    ensure_editable(id)?;
    let (dirid, _) = resolve_dirid(client, id).await?;
    let page: DissData = playlist::fetch_page(client, id, 0, 1).await?;
    let info = page.dirinfo.ok_or_else(|| {
        PlatformError::bad_response(ID, "歌单详情缺少 dirinfo，无法保留原有元数据")
    })?;
    Ok(PlaylistSnapshot {
        dirid: if info.dirid > 0 { info.dirid } else { dirid },
        title: info.title,
        desc: info.desc,
        cover: info.picurl,
        show: if info.dir_show == 0 { 1 } else { info.dir_show },
        tag_ids: info.vec_tagid,
        tag_names: info.vec_tagname,
    })
}

fn edit_param(
    snapshot: &PlaylistSnapshot,
    title: &str,
    desc: &str,
    tag_ids: Option<&str>,
) -> Value {
    let mut param = Map::new();
    param.insert("dirId".into(), json!(snapshot.dirid));
    param.insert("mask".into(), json!(95));
    param.insert("dirNewName".into(), json!(title));
    param.insert("dirNewDesc".into(), json!(desc));
    param.insert("dirNewPicUrl".into(), json!(snapshot.cover));
    param.insert("dirNewPicUrl2".into(), json!(""));
    if let Some(tags) = tag_ids {
        param.insert("dirNewtaglist".into(), json!(tags));
    }
    param.insert("dirShow".into(), json!(snapshot.show));
    Value::Object(param)
}

async fn write_rpc(
    client: &QqClient,
    module: &str,
    method: &str,
    param: Value,
) -> Result<Value, PlatformError> {
    require_login(client)?;
    let body = json!({
        "comm": comm(&client.config().auth),
        "req": {
            "module": module,
            "method": method,
            "param": param
        }
    });
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["req", "req_0", "req_1"])?;
    Ok(block.get("data").cloned().unwrap_or(Value::Null))
}

/// 新建歌单。返回真实公开 `tid`；如果响应缺 `tid`，按 `dirId` 反查。
pub async fn create(
    client: &QqClient,
    name: &str,
    private: bool,
) -> Result<Playlist, PlatformError> {
    require_login(client)?;
    let name = name.trim();
    if name.is_empty() {
        return Err(PlatformError::config(ID, "歌单名称不能为空"));
    }
    let data = write_rpc(
        client,
        BASE_MODULE,
        "AddPlaylist",
        json!({
            "dirName": name,
            "dirDesc": "",
            "dirPicUrl": "",
            "taglist": [],
            "dirShow": if private { 2 } else { 1 },
        }),
    )
    .await?;
    let tid = find_i64(&data, &["tid", "disstid"]).unwrap_or(0);
    let dirid = find_i64(&data, &["dirId", "dirid", "dir_id"]).unwrap_or(0);

    let tid = if tid > 0 {
        tid
    } else if dirid > 0 {
        lookup_tid_by_dirid(client, dirid).await?
    } else {
        return Err(PlatformError::bad_response(
            ID,
            "新建歌单响应既没有 tid 也没有 dirId",
        ));
    };

    Ok(Playlist {
        source: ID,
        playlist_id: tid.to_string(),
        title: name.to_string(),
        creator: Some("我".into()),
        cover_url: None,
        track_count: Some(0),
    })
}

async fn lookup_tid_by_dirid(client: &QqClient, dirid: i64) -> Result<i64, PlatformError> {
    let (_, records) = playlist::user_playlist_records(client).await?;
    records
        .iter()
        .find(|record| record.dirid == dirid)
        .map(|record| record.tid)
        .filter(|tid| *tid > 0)
        .ok_or_else(|| {
            PlatformError::bad_response(
                ID,
                format!("新建歌单返回 dirId={dirid}，但账户歌单里查不到真实 tid"),
            )
        })
}

pub async fn rename(client: &QqClient, id: &str, name: &str) -> Result<(), PlatformError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(PlatformError::config(ID, "歌单名称不能为空"));
    }
    let snapshot = snapshot(client, id).await?;
    let tag_ids = known_tag_ids(&snapshot);
    write_rpc(
        client,
        BASE_MODULE,
        "EditPlaylist",
        edit_param(&snapshot, name, &snapshot.desc, tag_ids.as_deref()),
    )
    .await?;
    Ok(())
}

pub async fn set_desc(client: &QqClient, id: &str, desc: &str) -> Result<(), PlatformError> {
    let snapshot = snapshot(client, id).await?;
    let tag_ids = known_tag_ids(&snapshot);
    write_rpc(
        client,
        BASE_MODULE,
        "EditPlaylist",
        edit_param(&snapshot, &snapshot.title, desc, tag_ids.as_deref()),
    )
    .await?;
    Ok(())
}

pub async fn set_tags(client: &QqClient, id: &str, tags: &[String]) -> Result<(), PlatformError> {
    let snapshot = snapshot(client, id).await?;
    let ids = resolve_tag_ids(client, tags, &snapshot).await?;
    let joined = ids
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    write_rpc(
        client,
        BASE_MODULE,
        "EditPlaylist",
        edit_param(&snapshot, &snapshot.title, &snapshot.desc, Some(&joined)),
    )
    .await?;
    Ok(())
}

fn known_tag_ids(snapshot: &PlaylistSnapshot) -> Option<String> {
    if snapshot.tag_ids.is_empty() {
        None
    } else {
        Some(
            snapshot
                .tag_ids
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(","),
        )
    }
}

async fn resolve_tag_ids(
    client: &QqClient,
    tags: &[String],
    snapshot: &PlaylistSnapshot,
) -> Result<Vec<i64>, PlatformError> {
    let mut ids = Vec::new();
    let mut names = Vec::new();
    for tag in tags {
        let tag = tag.trim();
        if tag.is_empty() {
            continue;
        }
        if let Ok(id) = tag.parse::<i64>() {
            if id > 0 {
                ids.push(id);
            }
            continue;
        }
        if let Some(id) = snapshot
            .tag_ids
            .iter()
            .zip(snapshot.tag_names.iter())
            .find_map(|(id, name)| (name.trim() == tag && *id > 0).then_some(*id))
        {
            ids.push(id);
        } else {
            names.push(tag.to_string());
        }
    }

    if !names.is_empty() {
        let dictionary = fetch_tag_dictionary(client).await?;
        for name in names {
            let id = dictionary
                .iter()
                .find(|(_, candidate)| candidate.trim() == name)
                .map(|(id, _)| *id)
                .ok_or_else(|| {
                    PlatformError::config(
                        ID,
                        format!("QQ 标签库里找不到「{name}」；可直接传数字标签 ID"),
                    )
                })?;
            ids.push(id);
        }
    }
    Ok(ids)
}

async fn fetch_tag_dictionary(client: &QqClient) -> Result<Vec<(i64, String)>, PlatformError> {
    let data = write_rpc(
        client,
        TAG_MODULE,
        "uniform_get_Dissinfo",
        json!({
            "dirid": 0,
            "optype": 3,
            "tag": 1,
            "userinfo": 0,
            "pic_dpi": 300,
        }),
    )
    .await?;
    let mut dictionary = Vec::new();
    collect_tags(&data, &mut dictionary);
    if dictionary.is_empty() {
        return Err(PlatformError::bad_response(ID, "QQ 标签库响应为空"));
    }
    Ok(dictionary)
}

fn collect_tags(value: &Value, out: &mut Vec<(i64, String)>) {
    match value {
        Value::Object(map) => {
            let id = map
                .get("id")
                .or_else(|| map.get("tagId"))
                .or_else(|| map.get("tag_id"))
                .and_then(value_i64);
            let name = map
                .get("name")
                .or_else(|| map.get("title"))
                .or_else(|| map.get("tagName"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty());
            if let (Some(id), Some(name)) = (id, name) {
                if id > 0 && !out.iter().any(|(existing, _)| *existing == id) {
                    out.push((id, name.to_string()));
                }
            }
            for child in map.values() {
                collect_tags(child, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_tags(item, out);
            }
        }
        _ => {}
    }
}

pub async fn add_tracks(
    client: &QqClient,
    id: &str,
    track_ids: &[String],
) -> Result<(), PlatformError> {
    add_or_del_tracks(client, id, track_ids, true).await
}

pub async fn del_tracks(
    client: &QqClient,
    id: &str,
    track_ids: &[String],
) -> Result<(), PlatformError> {
    add_or_del_tracks(client, id, track_ids, false).await
}

async fn add_or_del_tracks(
    client: &QqClient,
    id: &str,
    track_ids: &[String],
    add: bool,
) -> Result<(), PlatformError> {
    require_login(client)?;
    ensure_editable_or_liked(id)?;
    if track_ids.is_empty() {
        return Ok(());
    }
    let (dirid, tid) = resolve_dirid(client, id).await?;

    let song_info = resolve_song_ids(client, track_ids).await?;

    for chunk in song_info.chunks(BATCH_SIZE) {
        let param = json!({
            "dirId": dirid,
            "tid": tid,
            "bFmtUtf8": true,
            "v_songInfo": chunk
                .iter()
                .map(|(song_id, song_type)| json!({
                    "songId": song_id,
                    "songType": song_type
                }))
                .collect::<Vec<_>>()
        });
        let result = write_rpc(
            client,
            DETAIL_MODULE,
            if add { "AddSonglist" } else { "DelSonglist" },
            param,
        )
        .await;
        match result {
            Ok(_) => {}
            Err(error) if is_duplicate_or_missing(&error) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn ensure_editable_or_liked(id: &str) -> Result<(), PlatformError> {
    if rank::is_toplist_id(id) {
        return Err(PlatformError::config(ID, "榜单不能增删曲目"));
    }
    Ok(())
}

fn write_song_type(song_type: i32) -> i32 {
    match song_type {
        0 | 1 => 0,
        5 | 111 | 112 | 113 => song_type,
        _ => 1,
    }
}

fn is_duplicate_or_missing(error: &PlatformError) -> bool {
    error.to_string().contains("80092")
}

/// 删除自己的歌单；`201` 与榜单永远拒绝。
pub async fn delete(client: &QqClient, id: &str) -> Result<(), PlatformError> {
    require_login(client)?;
    ensure_editable(id)?;
    let (dirid, _) = resolve_dirid(client, id).await?;
    let data = write_rpc(
        client,
        BASE_MODULE,
        "DelPlaylist",
        json!({ "dirId": dirid }),
    )
    .await?;
    if find_i64(&data, &["dirId", "dirid"]).is_some_and(|value| value == 0) {
        return Err(PlatformError::bad_response(
            ID,
            "删除歌单响应 dirid=0，歌单可能不存在",
        ));
    }
    Ok(())
}

/// 收藏 / 取消收藏他人歌单。走旧版 `fcg_qm_order_diss.fcg`。
pub async fn set_subscribed(
    client: &QqClient,
    id: &str,
    subscribed: bool,
) -> Result<(), PlatformError> {
    require_login(client)?;
    if rank::is_toplist_id(id) {
        return Err(PlatformError::config(ID, "榜单不需要收藏"));
    }
    if id.trim() == LIKED_DIRID.to_string() {
        return Err(PlatformError::config(ID, "“我喜欢”不是可收藏歌单"));
    }
    let tid = parse_public_tid(id)?;
    let uin = client
        .config()
        .auth
        .uin()
        .ok_or(PlatformError::Unauthorized { platform: ID })?;
    let opts = [
        ("loginUin", uin.clone()),
        ("hostUin", "0".into()),
        ("inCharset", "GB2312".into()),
        ("outCharset", "utf8".into()),
        ("platform", "yqq".into()),
        ("format", "json".into()),
        ("g_tk", client.config().auth.g_tk().to_string()),
        ("uin", uin),
        ("dissid", tid.to_string()),
        ("notice", "0".into()),
        ("needNewCode", "0".into()),
        ("from", "1".into()),
        ("optype", if subscribed { "1" } else { "2" }.into()),
        ("utf8", "1".into()),
        (
            "qzreferrer",
            format!("https://y.qq.com/n/yqq/playlist/{tid}.html"),
        ),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_string(), value))
    .collect::<Vec<_>>();
    let text = client
        .get_text(&client.config().subscribe_endpoint, &opts)
        .await?;
    let value = parse_json_or_jsonp(&text)?;
    if let Some(code) = find_i64(&value, &["code"]) {
        if code != 0 {
            return Err(map_code(code, "收藏歌单失败"));
        }
    }
    Ok(())
}

fn parse_json_or_jsonp(text: &str) -> Result<Value, PlatformError> {
    let text = text.trim();
    let body = if text.starts_with('{') {
        text
    } else if let Some(start) = text.find('(') {
        let end = text.rfind(')').unwrap_or(text.len());
        text[start + 1..end].trim()
    } else {
        text
    };
    serde_json::from_str(body)
        .map_err(|_| PlatformError::bad_response(ID, "旧版歌单接口响应不是合法 JSON"))
}

fn find_i64(value: &Value, keys: &[&str]) -> Option<i64> {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if keys.iter().any(|target| key == target) {
                    if let Some(number) = value_i64(child) {
                        return Some(number);
                    }
                }
                if let Some(found) = find_i64(child, keys) {
                    return Some(found);
                }
            }
            None
        }
        Value::Array(items) => items.iter().find_map(|item| find_i64(item, keys)),
        _ => None,
    }
}

fn value_i64(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.parse::<i64>().ok()))
}

/// 把 `songmid` 批量解析成写接口需要的数字 id / type。
pub async fn resolve_song_ids(
    client: &QqClient,
    track_ids: &[String],
) -> Result<Vec<(i64, i32)>, PlatformError> {
    let mut resolved = Vec::with_capacity(track_ids.len());
    for mid in track_ids {
        let mid = mid.trim();
        if mid.is_empty() {
            return Err(PlatformError::config(ID, "歌曲 songmid 不能为空"));
        }
        let meta = detail::fetch(client, mid).await?;
        let song_id = meta.song_id.ok_or_else(|| {
            PlatformError::bad_response(ID, format!("歌曲 {mid} 缺少数字 song_id"))
        })?;
        resolved.push((song_id, write_song_type(meta.song_type)));
    }
    Ok(resolved)
}
