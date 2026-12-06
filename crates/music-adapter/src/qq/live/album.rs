//! QQ 社区 Web 专辑详情。
//!
//! - 专辑资料：`music.musichallAlbum.AlbumInfoServer/GetAlbumDetail`；
//! - 专辑曲目：`music.musichallAlbum.AlbumSongList/GetAlbumSongList`，
//!   按 `begin/num` 分页。
//!
//! 专辑主键优先使用 `albumMid`；只有传入纯数字时才使用 `albumId`。

use super::client::{comm, QqClient};
use super::dto::{AlbumDetailData, AlbumSongListData};
use super::map;
use crate::qq::ID;
use music_core::{AlbumDetail, PlatformError};
use serde_json::{json, Value};

pub const DETAIL_MODULE: &str = "music.musichallAlbum.AlbumInfoServer";
pub const DETAIL_METHOD: &str = "GetAlbumDetail";
pub const SONGS_MODULE: &str = "music.musichallAlbum.AlbumSongList";
pub const SONGS_METHOD: &str = "GetAlbumSongList";

const PAGE_SIZE: usize = 100;
const MAX_TRACKS: usize = 500;

fn is_numeric(value: &str) -> bool {
    !value.is_empty() && value.chars().all(|ch| ch.is_ascii_digit())
}

fn add_album_key(param: &mut Value, album_id: &str) -> Result<(), PlatformError> {
    let album_id = album_id.trim();
    if album_id.is_empty() {
        return Err(PlatformError::bad_response(ID, "专辑 ID 为空"));
    }
    if is_numeric(album_id) {
        let numeric = album_id
            .parse::<i64>()
            .map_err(|_| PlatformError::bad_response(ID, format!("专辑 ID 越界: {album_id}")))?;
        param["albumId"] = json!(numeric);
    } else {
        param["albumMid"] = json!(album_id);
    }
    Ok(())
}

pub fn detail_envelope(client: &QqClient, album_id: &str) -> Result<Value, PlatformError> {
    let mut param = json!({});
    add_album_key(&mut param, album_id)?;
    Ok(json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": DETAIL_MODULE,
            "method": DETAIL_METHOD,
            "param": param
        }
    }))
}

pub fn songs_envelope(
    client: &QqClient,
    album_id: &str,
    begin: usize,
    num: usize,
) -> Result<Value, PlatformError> {
    let mut param = json!({ "begin": begin, "num": num });
    add_album_key(&mut param, album_id)?;
    Ok(json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": SONGS_MODULE,
            "method": SONGS_METHOD,
            "param": param
        }
    }))
}

async fn fetch_detail(client: &QqClient, album_id: &str) -> Result<AlbumDetailData, PlatformError> {
    let value = client.post(&detail_envelope(client, album_id)?).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
        platform: ID,
        message: format!("专辑详情结构异常: {error}"),
    })
}

async fn fetch_songs_page(
    client: &QqClient,
    album_id: &str,
    begin: usize,
    num: usize,
) -> Result<AlbumSongListData, PlatformError> {
    let value = client
        .post(&songs_envelope(client, album_id, begin, num)?)
        .await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
        platform: ID,
        message: format!("专辑曲目结构异常: {error}"),
    })
}

async fn fetch_all_songs(
    client: &QqClient,
    album_id: &str,
) -> Result<(Vec<super::dto::SearchSong>, usize), PlatformError> {
    let mut begin = 0usize;
    let mut songs = Vec::new();
    let mut total = 0usize;

    while songs.len() < MAX_TRACKS {
        let num = (MAX_TRACKS - songs.len()).min(PAGE_SIZE);
        let page = fetch_songs_page(client, album_id, begin, num).await?;
        total = page.total_num.max(0) as usize;
        let count = page.song_list.len();
        songs.extend(page.song_list.into_iter().map(|entry| entry.song_info));

        if count == 0 || (total > 0 && songs.len() >= total) {
            break;
        }
        begin += count;
    }

    let count = songs.len();
    Ok((songs, total.max(count)))
}

pub async fn detail(client: &QqClient, album_id: &str) -> Result<AlbumDetail, PlatformError> {
    let data = fetch_detail(client, album_id).await?;
    if data.basic_info.album_mid.trim().is_empty() && data.basic_info.album_id == 0 {
        return Err(PlatformError::bad_response(
            ID,
            format!("专辑 {album_id} 不存在或响应缺少 basicInfo"),
        ));
    }

    let album_key = if data.basic_info.album_mid.trim().is_empty() {
        data.basic_info.album_id.to_string()
    } else {
        data.basic_info.album_mid.trim().to_string()
    };
    let (songs, total) = fetch_all_songs(client, &album_key).await?;

    Ok(map::album_detail_from_parts(
        &data.basic_info,
        &data.singer.singer_list,
        &songs,
        total,
        data.company.as_ref(),
    ))
}
