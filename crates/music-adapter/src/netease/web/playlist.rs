//! 网易云网页版歌单。
//!
//! 读接口匿名可用；写接口要求登录 Cookie 里的 `MUSIC_U` 与 `__csrf`。
//! 详情先取 `/api/v6/playlist/detail` 的完整 `trackIds`，再按批调用
//! `/api/v3/song/detail` 取曲目，避免依赖详情里只返回前 10 首的 `tracks`。

use super::client::{ensure_ok, WebClient};
use super::dto::{
    CreatePlaylistResponse, PlaylistDetailResponse, PlaylistListResponse, SimpleCodeResponse,
    SongDetailResponse, ToplistResponse, UserPlaylistResponse,
};
use super::{map, user};
use crate::netease::ID;
use music_core::{PlatformError, Playlist, PlaylistDetail, Track};
use std::collections::HashMap;

pub const ENDPOINT_DETAIL: &str = "/api/v6/playlist/detail";
pub const ENDPOINT_SONG_DETAIL: &str = "/api/v3/song/detail";
pub const ENDPOINT_USER_PLAYLIST: &str = "/api/user/playlist";
pub const ENDPOINT_SQUARE: &str = "/api/playlist/list";
pub const ENDPOINT_TOPLIST: &str = "/api/toplist";

pub const ENDPOINT_CREATE: &str = "/api/playlist/create";
pub const ENDPOINT_RENAME: &str = "/api/playlist/update/name";
pub const ENDPOINT_UPDATE_DESC: &str = "/api/playlist/desc/update";
pub const ENDPOINT_UPDATE_TAGS: &str = "/api/playlist/tags/update";
pub const ENDPOINT_TRACKS: &str = "/api/playlist/manipulate/tracks";
pub const ENDPOINT_REMOVE: &str = "/api/playlist/remove";
pub const ENDPOINT_SUBSCRIBE: &str = "/api/playlist/subscribe";
pub const ENDPOINT_UNSUBSCRIBE: &str = "/api/playlist/unsubscribe";

const DETAIL_PREVIEW: usize = 10;
// 网页版 `/api/v3/song/detail` 的 `c` 参数有长度上限：实测单批 231 首可用，
// 232 首开始返回 `code=400`。固定 500 会让大歌单直接失败，取 200 留出余量。
const SONG_BATCH: usize = 200;
const LIST_PAGE: usize = 100;
const MAX_LIST_RESULTS: usize = 10_000;
const SPECIAL_TYPE_LIKED: i64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackOp {
    Add,
    Del,
}

impl TrackOp {
    pub fn as_param(self) -> &'static str {
        match self {
            TrackOp::Add => "add",
            TrackOp::Del => "del",
        }
    }
}

pub fn build_detail_params(id: &str) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), id.to_string()),
        ("n".to_string(), DETAIL_PREVIEW.to_string()),
        ("s".to_string(), "8".to_string()),
    ]
}

pub fn build_track_detail_params(ids: &[String]) -> Vec<(String, String)> {
    let payload: Vec<_> = ids
        .iter()
        .map(|id| serde_json::json!({ "id": id }))
        .collect();
    vec![(
        "c".to_string(),
        serde_json::Value::Array(payload).to_string(),
    )]
}

pub fn build_user_playlist_params(uid: &str, limit: usize, offset: usize) -> Vec<(String, String)> {
    vec![
        ("uid".to_string(), uid.to_string()),
        ("limit".to_string(), limit.to_string()),
        ("offset".to_string(), offset.to_string()),
        ("includeVideo".to_string(), "true".to_string()),
    ]
}

pub fn build_square_params(
    cat: &str,
    order: &str,
    limit: usize,
    offset: usize,
) -> Vec<(String, String)> {
    vec![
        ("cat".to_string(), cat.to_string()),
        ("order".to_string(), order.to_string()),
        ("limit".to_string(), limit.to_string()),
        ("offset".to_string(), offset.to_string()),
        ("total".to_string(), "true".to_string()),
    ]
}

pub fn build_create_params(name: &str, private: bool, csrf: &str) -> Vec<(String, String)> {
    vec![
        ("name".to_string(), name.to_string()),
        (
            "privacy".to_string(),
            if private { "10" } else { "0" }.to_string(),
        ),
        ("type".to_string(), "NORMAL".to_string()),
        ("csrf_token".to_string(), csrf.to_string()),
    ]
}

pub fn build_rename_params(id: &str, name: &str, csrf: &str) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), id.to_string()),
        ("name".to_string(), name.to_string()),
        ("csrf_token".to_string(), csrf.to_string()),
    ]
}

pub fn build_desc_params(id: &str, desc: &str, csrf: &str) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), id.to_string()),
        ("desc".to_string(), desc.to_string()),
        ("csrf_token".to_string(), csrf.to_string()),
    ]
}

pub fn build_tags_params(id: &str, tags: &[String], csrf: &str) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), id.to_string()),
        // 网页播放器提交标签时使用分号分隔；逗号会被当成一个非法标签。
        ("tags".to_string(), tags.join(";")),
        ("csrf_token".to_string(), csrf.to_string()),
    ]
}

pub fn build_tracks_params(
    op: TrackOp,
    playlist_id: &str,
    track_ids: &[String],
    csrf: &str,
) -> Vec<(String, String)> {
    vec![
        ("op".to_string(), op.as_param().to_string()),
        ("pid".to_string(), playlist_id.to_string()),
        (
            "trackIds".to_string(),
            serde_json::Value::Array(track_ids.iter().map(|id| id_value(id)).collect()).to_string(),
        ),
        ("imme".to_string(), "true".to_string()),
        ("csrf_token".to_string(), csrf.to_string()),
    ]
}

pub fn build_remove_params(id: &str, csrf: &str) -> Vec<(String, String)> {
    vec![
        (
            "ids".to_string(),
            serde_json::Value::Array(vec![id_value(id)]).to_string(),
        ),
        ("csrf_token".to_string(), csrf.to_string()),
    ]
}

pub fn build_subscribe_params(id: &str, csrf: &str) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), id.to_string()),
        ("csrf_token".to_string(), csrf.to_string()),
    ]
}

pub async fn detail(client: &WebClient, id: &str) -> Result<PlaylistDetail, PlatformError> {
    ensure_playlist_id(id)?;
    let response: PlaylistDetailResponse = client
        .get_json(ENDPOINT_DETAIL, &build_detail_params(id))
        .await?;
    ensure_ok(response.code, &response.message)?;
    let playlist = response
        .playlist
        .ok_or_else(|| PlatformError::unavailable(ID, format!("歌单 {id} 不存在或没有详情")))?;
    Ok(map::playlist_detail_from_record(playlist))
}

/// 按 `trackIds` 的原始顺序返回曲目。
///
/// `offset` 和 `limit` 作用于 `trackIds`；`limit=None` 表示从 `offset` 起取全部。
pub async fn tracks(
    client: &WebClient,
    id: &str,
    offset: usize,
    limit: Option<usize>,
) -> Result<Vec<Track>, PlatformError> {
    let detail = detail(client, id).await?;
    tracks_from_detail(client, id, &detail, offset, limit).await
}

/// 一次详情请求同时返回歌单元数据与全量曲目，避免 TUI 重复拉详情。
pub async fn detail_with_tracks(
    client: &WebClient,
    id: &str,
) -> Result<(PlaylistDetail, Vec<Track>), PlatformError> {
    let detail = detail(client, id).await?;
    let tracks = tracks_from_detail(client, id, &detail, 0, None).await?;
    Ok((detail, tracks))
}

async fn tracks_from_detail(
    client: &WebClient,
    id: &str,
    detail: &PlaylistDetail,
    offset: usize,
    limit: Option<usize>,
) -> Result<Vec<Track>, PlatformError> {
    if offset >= detail.track_ids.len() {
        return Ok(Vec::new());
    }
    let end = match limit {
        Some(limit) => offset.saturating_add(limit).min(detail.track_ids.len()),
        None => detail.track_ids.len(),
    };
    let ids = &detail.track_ids[offset..end];
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    let tracks = tracks_by_ids(client, ids).await?;
    if tracks.is_empty() {
        return Err(PlatformError::unavailable(
            ID,
            format!("歌单 {id} 的曲目详情为空"),
        ));
    }
    Ok(tracks)
}

/// 按给定 id 顺序取歌曲详情，按网页版 `c` 参数上限分批。
///
/// 每一批的响应顺序不可依赖，因此最后按输入 id 重排；已下架或无音源的歌曲
/// 会从结果中消失，由调用方决定是否视为错误。
pub(super) async fn tracks_by_ids(
    client: &WebClient,
    ids: &[String],
) -> Result<Vec<Track>, PlatformError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut tracks_by_id = HashMap::new();
    for chunk in ids.chunks(SONG_BATCH) {
        let response: SongDetailResponse = client
            .get_json(ENDPOINT_SONG_DETAIL, &build_track_detail_params(chunk))
            .await?;
        ensure_ok(response.code, &response.message)?;
        for song in response.songs {
            let track = map::track_from_song(song);
            tracks_by_id.insert(track.source_id.clone(), track);
        }
    }

    Ok(ids
        .iter()
        .filter_map(|id| tracks_by_id.get(id).cloned())
        .collect())
}

/// 当前账号的歌单。`limit=None` 时自动翻页取全部（上限 10000）。
pub async fn my_playlists(
    client: &WebClient,
    limit: Option<usize>,
    offset: usize,
) -> Result<Vec<Playlist>, PlatformError> {
    let uid = user::account_uid(client).await?;
    my_playlists_for_uid(client, &uid, limit, offset).await
}

async fn my_playlists_for_uid(
    client: &WebClient,
    uid: &str,
    limit: Option<usize>,
    offset: usize,
) -> Result<Vec<Playlist>, PlatformError> {
    if limit == Some(0) {
        return Ok(Vec::new());
    }

    let mut out = Vec::new();
    let mut current_offset = offset;
    loop {
        let page_limit = limit
            .map(|limit| limit.saturating_sub(out.len()).min(LIST_PAGE))
            .unwrap_or(LIST_PAGE);
        if page_limit == 0 {
            break;
        }

        let response: UserPlaylistResponse = client
            .get_json(
                ENDPOINT_USER_PLAYLIST,
                &build_user_playlist_params(uid, page_limit, current_offset),
            )
            .await?;
        ensure_ok(response.code, &response.message)?;

        let count = response.playlist.len();
        out.extend(response.playlist.iter().map(map::playlist_from_record));
        current_offset = current_offset.saturating_add(count);

        let reached_limit = limit.is_some_and(|limit| out.len() >= limit);
        if reached_limit || count < page_limit || out.len() >= MAX_LIST_RESULTS {
            break;
        }
        if response.more == Some(false) {
            break;
        }
    }
    if let Some(limit) = limit {
        out.truncate(limit);
    }
    Ok(out)
}

/// 当前账号“我喜欢的音乐”歌单 id。
///
/// 网页播放器的喜欢列表顺序来自这个歌单的 `trackIds`，不能依赖
/// `/api/song/like/get` 返回的先后顺序。`specialType=5` 是网页版标记；
/// 若上游省略该字段，再按固定标题和当前账号 uid 兜底。
pub(super) async fn liked_playlist_id(
    client: &WebClient,
    uid: &str,
) -> Result<Option<String>, PlatformError> {
    let mut offset = 0;
    loop {
        let response: UserPlaylistResponse = client
            .get_json(
                ENDPOINT_USER_PLAYLIST,
                &build_user_playlist_params(uid, LIST_PAGE, offset),
            )
            .await?;
        ensure_ok(response.code, &response.message)?;

        if let Some(id) = response
            .playlist
            .iter()
            .find(|playlist| {
                playlist.special_type == Some(SPECIAL_TYPE_LIKED)
                    || playlist.name.trim() == "我喜欢的音乐"
            })
            .map(|playlist| playlist.id.as_string())
            .filter(|id| !id.trim().is_empty())
        {
            return Ok(Some(id));
        }

        let count = response.playlist.len();
        offset += count;
        if count < LIST_PAGE || response.more == Some(false) || offset >= MAX_LIST_RESULTS {
            return Ok(None);
        }
    }
}

/// 按“我喜欢的音乐”歌单的 `trackIds` 返回喜欢列表曲目 id。
pub(super) async fn liked_track_ids(
    client: &WebClient,
    uid: &str,
) -> Result<Option<Vec<String>>, PlatformError> {
    let Some(playlist_id) = liked_playlist_id(client, uid).await? else {
        return Ok(None);
    };
    let detail = detail(client, &playlist_id).await?;
    Ok(Some(detail.track_ids))
}

pub async fn square(
    client: &WebClient,
    cat: &str,
    order: &str,
    limit: usize,
    offset: usize,
) -> Result<Vec<Playlist>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let response: PlaylistListResponse = client
        .get_json(
            ENDPOINT_SQUARE,
            &build_square_params(cat, order, limit, offset),
        )
        .await?;
    ensure_ok(response.code, &response.message)?;
    Ok(response
        .playlists
        .iter()
        .map(map::playlist_from_record)
        .collect())
}

pub async fn toplist(client: &WebClient) -> Result<Vec<Playlist>, PlatformError> {
    let response: ToplistResponse = client.get_json(ENDPOINT_TOPLIST, &[]).await?;
    ensure_ok(response.code, &response.message)?;
    let mut playlists: Vec<Playlist> = response
        .list
        .iter()
        .map(map::playlist_from_record)
        .collect();
    for playlist in &mut playlists {
        if playlist.creator.is_none() {
            playlist.creator = Some("网易云音乐".to_string());
        }
    }
    Ok(playlists)
}

pub async fn create(
    client: &WebClient,
    name: &str,
    private: bool,
) -> Result<Playlist, PlatformError> {
    let name = non_empty_name(name)?;
    let csrf = client.csrf_token()?;
    let response: CreatePlaylistResponse = client
        .post_form_json(ENDPOINT_CREATE, &build_create_params(name, private, &csrf))
        .await?;
    ensure_ok(response.code, &response.message)?;

    if let Some(playlist) = response.playlist {
        let mut playlist = map::playlist_from_record(&playlist);
        if playlist.creator.is_none() {
            playlist.creator = Some("我".to_string());
        }
        return Ok(playlist);
    }
    let id = response
        .id
        .map(|id| id.as_string())
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| PlatformError::bad_response(ID, "创建歌单响应缺少 id"))?;
    Ok(Playlist {
        source: ID,
        playlist_id: id,
        title: name.to_string(),
        creator: Some("我".to_string()),
        cover_url: None,
        track_count: Some(0),
    })
}

pub async fn rename(client: &WebClient, id: &str, name: &str) -> Result<(), PlatformError> {
    ensure_playlist_id(id)?;
    let name = non_empty_name(name)?;
    let csrf = client.csrf_token()?;
    post_code(
        client,
        ENDPOINT_RENAME,
        &build_rename_params(id, name, &csrf),
    )
    .await
}

pub async fn set_desc(client: &WebClient, id: &str, desc: &str) -> Result<(), PlatformError> {
    ensure_playlist_id(id)?;
    let csrf = client.csrf_token()?;
    post_code(
        client,
        ENDPOINT_UPDATE_DESC,
        &build_desc_params(id, desc, &csrf),
    )
    .await
}

pub async fn set_tags(client: &WebClient, id: &str, tags: &[String]) -> Result<(), PlatformError> {
    ensure_playlist_id(id)?;
    let tags = clean_tags(tags);
    let csrf = client.csrf_token()?;
    post_code(
        client,
        ENDPOINT_UPDATE_TAGS,
        &build_tags_params(id, &tags, &csrf),
    )
    .await
}

pub async fn add_tracks(
    client: &WebClient,
    id: &str,
    track_ids: &[String],
) -> Result<(), PlatformError> {
    manipulate_tracks(client, TrackOp::Add, id, track_ids).await
}

pub async fn del_tracks(
    client: &WebClient,
    id: &str,
    track_ids: &[String],
) -> Result<(), PlatformError> {
    manipulate_tracks(client, TrackOp::Del, id, track_ids).await
}

async fn manipulate_tracks(
    client: &WebClient,
    op: TrackOp,
    id: &str,
    track_ids: &[String],
) -> Result<(), PlatformError> {
    ensure_playlist_id(id)?;
    let track_ids = clean_ids(track_ids);
    if track_ids.is_empty() {
        return Err(PlatformError::bad_response(ID, "至少需要一个歌曲 id"));
    }
    let csrf = client.csrf_token()?;
    post_code(
        client,
        ENDPOINT_TRACKS,
        &build_tracks_params(op, id, &track_ids, &csrf),
    )
    .await
}

pub async fn remove(client: &WebClient, id: &str) -> Result<(), PlatformError> {
    ensure_playlist_id(id)?;
    let csrf = client.csrf_token()?;
    post_code(client, ENDPOINT_REMOVE, &build_remove_params(id, &csrf)).await
}

pub async fn subscribe(
    client: &WebClient,
    id: &str,
    subscribed: bool,
) -> Result<(), PlatformError> {
    ensure_playlist_id(id)?;
    let csrf = client.csrf_token()?;
    let endpoint = if subscribed {
        ENDPOINT_SUBSCRIBE
    } else {
        ENDPOINT_UNSUBSCRIBE
    };
    post_code(client, endpoint, &build_subscribe_params(id, &csrf)).await
}

async fn post_code(
    client: &WebClient,
    endpoint: &str,
    params: &[(String, String)],
) -> Result<(), PlatformError> {
    let response: SimpleCodeResponse = client.post_form_json(endpoint, params).await?;
    ensure_ok(response.code, &response.message)
}

fn ensure_playlist_id(id: &str) -> Result<(), PlatformError> {
    if id.trim().is_empty() {
        return Err(PlatformError::bad_response(ID, "歌单 id 不能为空"));
    }
    Ok(())
}

fn non_empty_name(name: &str) -> Result<&str, PlatformError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(PlatformError::bad_response(ID, "歌单名称不能为空"));
    }
    Ok(name)
}

fn clean_ids(ids: &[String]) -> Vec<String> {
    ids.iter()
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect()
}

fn id_value(id: &str) -> serde_json::Value {
    id.parse::<i64>()
        .map(serde_json::Value::from)
        .unwrap_or_else(|_| serde_json::Value::String(id.to_string()))
}

fn clean_tags(tags: &[String]) -> Vec<String> {
    tags.iter()
        .flat_map(|tag| tag.split(','))
        .map(|tag| tag.trim().to_string())
        .filter(|tag| !tag.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_params_request_complete_track_ids_with_small_preview() {
        assert_eq!(
            build_detail_params("3778678"),
            vec![
                ("id".to_string(), "3778678".into()),
                ("n".to_string(), "10".into()),
                ("s".to_string(), "8".into())
            ]
        );
    }

    #[test]
    fn track_batch_and_manipulation_params_follow_verified_web_shapes() {
        assert_eq!(
            build_track_detail_params(&["1".into(), "2".into()]),
            vec![("c".to_string(), r#"[{"id":"1"},{"id":"2"}]"#.to_string())]
        );
        assert_eq!(
            build_tracks_params(TrackOp::Add, "3778678", &["186016".into()], "csrf"),
            vec![
                ("op".to_string(), "add".into()),
                ("pid".to_string(), "3778678".into()),
                ("trackIds".to_string(), r#"[186016]"#.into()),
                ("imme".to_string(), "true".into()),
                ("csrf_token".to_string(), "csrf".into())
            ]
        );
        assert_eq!(
            build_remove_params("3778678", "csrf"),
            vec![
                ("ids".to_string(), r#"[3778678]"#.into()),
                ("csrf_token".to_string(), "csrf".into())
            ]
        );
    }

    #[test]
    fn tags_split_commas_and_empty_names_are_rejected() {
        assert_eq!(
            clean_tags(&["rock, pop".into(), " ".into()]),
            vec!["rock".to_string(), "pop".to_string()]
        );
        assert_eq!(
            build_tags_params("555", &["华语".into(), "流行".into()], "csrf"),
            vec![
                ("id".to_string(), "555".into()),
                ("tags".to_string(), "华语;流行".into()),
                ("csrf_token".to_string(), "csrf".into())
            ]
        );
        assert!(non_empty_name("  ").is_err());
    }
}
