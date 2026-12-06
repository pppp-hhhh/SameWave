//! QQ 社区 Web 歌手详情。
//!
//! - 资料：`music.musichallSinger.SingerInfoInter/GetSingerDetail`；
//! - 热门歌曲：`musichall.song_list_server/GetSingerSongList`；
//! - 专辑列表：`music.musichallAlbum.AlbumListServer/GetAlbumList`；
//! - 简介/别名：旧版 `fcg_get_singer_desc.fcg` XML（现代接口多为空）。
//!
//! 歌手主键统一使用 `singerMid`。

use super::client::{comm, QqClient};
use super::dto::{SingerAlbumListData, SingerDetailData, SingerSongListData};
use super::map;
use crate::qq::ID;
use music_core::{Artist, ArtistDetail, ArtistItem, PlatformError};
use serde_json::{json, Value};

pub const DETAIL_MODULE: &str = "music.musichallSinger.SingerInfoInter";
pub const DETAIL_METHOD: &str = "GetSingerDetail";
pub const SONGS_MODULE: &str = "musichall.song_list_server";
pub const SONGS_METHOD: &str = "GetSingerSongList";
pub const ALBUMS_MODULE: &str = "music.musichallAlbum.AlbumListServer";
pub const ALBUMS_METHOD: &str = "GetAlbumList";

/// 热门歌曲：接口按 `order=1` 返回热度排序。
pub const HOT_ORDER: i64 = 1;
const SONG_LIMIT: usize = 50;
const ALBUM_LIMIT: usize = 30;

fn require_mid(artist_id: &str) -> Result<&str, PlatformError> {
    let artist_id = artist_id.trim();
    if artist_id.is_empty() {
        Err(PlatformError::bad_response(ID, "歌手 MID 为空"))
    } else {
        Ok(artist_id)
    }
}

pub fn detail_envelope(client: &QqClient, artist_id: &str) -> Result<Value, PlatformError> {
    let artist_id = require_mid(artist_id)?;
    Ok(json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": DETAIL_MODULE,
            "method": DETAIL_METHOD,
            "param": { "singer_mids": [artist_id] }
        }
    }))
}

pub fn songs_envelope(
    client: &QqClient,
    artist_id: &str,
    begin: usize,
    num: usize,
) -> Result<Value, PlatformError> {
    let artist_id = require_mid(artist_id)?;
    Ok(json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": SONGS_MODULE,
            "method": SONGS_METHOD,
            "param": {
                "singerMid": artist_id,
                "order": HOT_ORDER,
                "num": num,
                "begin": begin
            }
        }
    }))
}

pub fn albums_envelope(
    client: &QqClient,
    artist_id: &str,
    begin: usize,
    num: usize,
) -> Result<Value, PlatformError> {
    let artist_id = require_mid(artist_id)?;
    Ok(json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": ALBUMS_MODULE,
            "method": ALBUMS_METHOD,
            "param": {
                "singerMid": artist_id,
                "order": HOT_ORDER,
                "number": num,
                "begin": begin
            }
        }
    }))
}

async fn fetch_detail(
    client: &QqClient,
    artist_id: &str,
) -> Result<SingerDetailData, PlatformError> {
    let value = client.post(&detail_envelope(client, artist_id)?).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
        platform: ID,
        message: format!("歌手详情结构异常: {error}"),
    })
}

async fn fetch_songs(
    client: &QqClient,
    artist_id: &str,
) -> Result<SingerSongListData, PlatformError> {
    let value = client
        .post(&songs_envelope(client, artist_id, 0, SONG_LIMIT)?)
        .await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
        platform: ID,
        message: format!("歌手歌曲结构异常: {error}"),
    })
}

async fn fetch_albums(
    client: &QqClient,
    artist_id: &str,
) -> Result<SingerAlbumListData, PlatformError> {
    let value = client
        .post(&albums_envelope(client, artist_id, 0, ALBUM_LIMIT)?)
        .await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
        platform: ID,
        message: format!("歌手专辑结构异常: {error}"),
    })
}

#[derive(Debug, Default)]
struct SingerDescription {
    description: Option<String>,
    aliases: Vec<String>,
}

async fn fetch_description(client: &QqClient, artist_id: &str) -> Option<SingerDescription> {
    let params = vec![
        ("singermid".to_string(), artist_id.to_string()),
        ("format".to_string(), "xml".to_string()),
        ("outCharset".to_string(), "utf-8".to_string()),
        ("utf8".to_string(), "1".to_string()),
    ];
    match client
        .get_text(&client.config().desc_endpoint, &params)
        .await
    {
        Ok(xml) => Some(parse_description(&xml)),
        Err(error) => {
            tracing::warn!(artist_id, %error, "QQ 歌手简介获取失败，返回其余详情");
            None
        }
    }
}

fn parse_description(xml: &str) -> SingerDescription {
    let description = extract_cdata(xml, "desc").filter(|text| !text.trim().is_empty());
    let mut aliases = Vec::new();

    let mut rest = xml;
    while let Some(start) = rest.find("<item>") {
        rest = &rest[start + "<item>".len()..];
        let Some(end) = rest.find("</item>") else {
            break;
        };
        let item = &rest[..end];
        if let (Some(key), Some(value)) = (extract_cdata(item, "key"), extract_cdata(item, "value"))
        {
            let key = key.trim();
            if (key == "别名" || key == "外文名") && !value.trim().is_empty() {
                for alias in value.split(['、', '/', ',', '，']) {
                    let alias = alias.trim();
                    if !alias.is_empty() && !aliases.iter().any(|existing| existing == alias) {
                        aliases.push(alias.to_string());
                    }
                }
            }
        }
        rest = &rest[end + "</item>".len()..];
    }

    SingerDescription {
        description,
        aliases,
    }
}

fn extract_cdata(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}><![CDATA[");
    let start = xml.find(&open)? + open.len();
    let rest = &xml[start..];
    let end = rest.find("]]></")?;
    Some(rest[..end].to_string())
}

pub async fn detail(client: &QqClient, artist_id: &str) -> Result<ArtistDetail, PlatformError> {
    let artist_id = require_mid(artist_id)?;
    let data = fetch_detail(client, artist_id).await?;
    let record = data
        .singer_list
        .into_iter()
        .next()
        .ok_or_else(|| PlatformError::bad_response(ID, format!("歌手 {artist_id} 不存在")))?;

    let songs = fetch_songs(client, artist_id).await?;
    let albums = fetch_albums(client, artist_id).await?;
    let desc = fetch_description(client, artist_id)
        .await
        .unwrap_or_default();

    let mid = if record.basic_info.singer_mid.trim().is_empty() {
        artist_id.to_string()
    } else {
        record.basic_info.singer_mid.trim().to_string()
    };
    let name = if record.basic_info.name.trim().is_empty() {
        artist_id.to_string()
    } else {
        record.basic_info.name.trim().to_string()
    };
    let artist = ArtistItem {
        source: ID,
        artist_id: mid.clone(),
        name: name.clone(),
        cover_url: map::artist_cover(&mid),
    };

    let mut aliases = desc.aliases;
    let foreign = record.ex_info.foreign_name.trim();
    if !foreign.is_empty() && !aliases.iter().any(|alias| alias == foreign) {
        aliases.push(foreign.to_string());
    }

    let description = Some(record.ex_info.desc.trim().to_string())
        .filter(|text| !text.is_empty())
        .or(desc.description);
    let total_songs = songs.total_num.max(0) as usize;
    let hot_songs: Vec<_> = songs
        .song_list
        .into_iter()
        .take(SONG_LIMIT)
        .map(|entry| map::track_from_song(&entry.song_info))
        .collect();
    let total_albums = albums.total.max(0) as usize;
    let album_artists = vec![Artist::new(name)];
    let album_list: Vec<_> = albums
        .album_list
        .iter()
        .take(ALBUM_LIMIT)
        .map(|record| map::album_from_singer_album(record, &album_artists))
        .collect();

    Ok(ArtistDetail {
        artist,
        aliases,
        description,
        followed: false,
        music_count: u32::try_from(total_songs).ok(),
        album_count: u32::try_from(total_albums).ok(),
        mv_count: None,
        hot_songs_more: total_songs > hot_songs.len(),
        hot_songs,
        albums_more: total_albums > album_list.len(),
        albums: album_list,
    })
}
