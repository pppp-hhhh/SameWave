//! QQ 社区 Web 排行榜。
//!
//! - 榜单列表：`music.musicToplist.Toplist/GetAll`；
//! - 榜单详情：同一 module 的 `GetDetail`，用 `topId + offset + num` 分页。
//!
//! 榜单不是可分享歌单，不能用 `CgiGetDiss` 的 `disstid` 读取。对外用
//! `top:<topId>` 作为稳定 ID，避免与普通歌单的数字 `tid` 冲突。

use super::client::{comm, QqClient};
use super::dto::SearchSong;
use super::map;
use crate::qq::ID;
use music_core::{PlatformError, Playlist, PlaylistDetail, Track};
use serde::Deserialize;
use serde_json::{json, Value};

pub const MODULE: &str = "music.musicToplist.Toplist";
pub const METHOD_ALL: &str = "GetAll";
pub const METHOD_DETAIL: &str = "GetDetail";
pub const ID_PREFIX: &str = "top:";

const CREATOR: &str = "QQ音乐";
const PAGE_SIZE: usize = 100;
const MAX_TRACKS: usize = 5000;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TopGroup {
    #[serde(default)]
    group_name: String,
    #[serde(default)]
    toplist: Vec<TopItem>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TopItem {
    #[serde(default)]
    top_id: i64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    intro: String,
    #[serde(default)]
    listen_num: i64,
    #[serde(default)]
    total_num: i64,
    #[serde(default)]
    head_pic_url: String,
    #[serde(default)]
    front_pic_url: String,
    #[serde(default)]
    mb_front_pic_url: String,
    #[serde(default)]
    mb_head_pic_url: String,
    #[serde(default)]
    song: Vec<SearchSong>,
}

#[derive(Debug, Default, Deserialize)]
struct AllData {
    #[serde(default)]
    group: Vec<TopGroup>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DetailData {
    #[serde(default)]
    data: TopItem,
    #[serde(default)]
    song_info_list: Vec<SearchSong>,
}

pub fn is_toplist_id(id: &str) -> bool {
    id.trim().starts_with(ID_PREFIX)
}

fn parse_top_id(id: &str) -> Result<i64, PlatformError> {
    let value = id.trim().strip_prefix(ID_PREFIX).ok_or_else(|| {
        PlatformError::bad_response(ID, format!("榜单 ID 缺少 {ID_PREFIX} 前缀: {id}"))
    })?;
    value
        .parse::<i64>()
        .map_err(|_| PlatformError::bad_response(ID, format!("榜单 ID 不是数字: {id}")))
}

fn toplist_id(top_id: i64) -> String {
    format!("{ID_PREFIX}{top_id}")
}

fn envelope_all(client: &QqClient) -> Value {
    json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": MODULE,
            "method": METHOD_ALL,
            "param": {}
        }
    })
}

fn envelope_detail(client: &QqClient, top_id: i64, offset: usize, num: usize) -> Value {
    json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": MODULE,
            "method": METHOD_DETAIL,
            "param": {
                "topId": top_id,
                "offset": offset,
                "num": num
            }
        }
    })
}

async fn fetch_all_data(client: &QqClient) -> Result<AllData, PlatformError> {
    let value = client.post(&envelope_all(client)).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
        platform: ID,
        message: format!("榜单列表结构异常: {error}"),
    })
}

async fn fetch_detail_page(
    client: &QqClient,
    top_id: i64,
    offset: usize,
    num: usize,
) -> Result<(TopItem, Vec<SearchSong>), PlatformError> {
    let value = client
        .post(&envelope_detail(client, top_id, offset, num))
        .await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    let parsed: DetailData =
        serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("榜单详情结构异常: {error}"),
        })?;
    let DetailData {
        mut data,
        song_info_list,
    } = parsed;
    let songs = if song_info_list.is_empty() {
        std::mem::take(&mut data.song)
    } else {
        song_info_list
    };
    Ok((data, songs))
}

fn cover_url(item: &TopItem) -> Option<String> {
    [
        &item.head_pic_url,
        &item.front_pic_url,
        &item.mb_front_pic_url,
        &item.mb_head_pic_url,
    ]
    .into_iter()
    .map(|value| value.trim())
    .find(|value| !value.is_empty())
    .map(str::to_string)
}

fn strip_html(input: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn playlist_from_item(item: &TopItem, group_name: Option<&str>) -> Option<Playlist> {
    if item.top_id <= 0 || item.title.trim().is_empty() {
        return None;
    }
    let creator = group_name
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|group| format!("{CREATOR} · {group}"))
        .unwrap_or_else(|| CREATOR.to_string());
    Some(Playlist {
        source: ID,
        playlist_id: toplist_id(item.top_id),
        title: map::clean_text(&item.title),
        creator: Some(creator),
        cover_url: cover_url(item),
        track_count: u32::try_from(item.total_num)
            .ok()
            .filter(|count| *count > 0),
    })
}

fn detail_from_item(item: &TopItem, songs: &[SearchSong]) -> PlaylistDetail {
    let description = strip_html(&item.intro);
    let me = playlist_from_item(item, None).unwrap_or_else(|| Playlist {
        source: ID,
        playlist_id: toplist_id(item.top_id),
        title: map::clean_text(&item.title),
        creator: Some(CREATOR.to_string()),
        cover_url: cover_url(item),
        track_count: None,
    });
    PlaylistDetail {
        playlist: Playlist {
            track_count: me.track_count.or_else(|| u32::try_from(songs.len()).ok()),
            ..me
        },
        description: (!description.is_empty()).then_some(description),
        tags: Vec::new(),
        subscribed: false,
        is_private: false,
        creator_id: None,
        play_count: (item.listen_num > 0).then_some(item.listen_num as u64),
        track_ids: songs.iter().map(|song| song.mid.clone()).collect(),
        tracks: songs.iter().take(10).map(map::track_from_song).collect(),
    }
}

/// 榜单列表。每个条目用 `top:<topId>` 作为 `playlist_id`。
pub async fn toplist(client: &QqClient) -> Result<Vec<Playlist>, PlatformError> {
    let data = fetch_all_data(client).await?;
    Ok(data
        .group
        .into_iter()
        .flat_map(|group| {
            let TopGroup {
                group_name,
                toplist,
            } = group;
            toplist
                .into_iter()
                .filter_map(move |item| playlist_from_item(&item, Some(&group_name)))
        })
        .collect())
}

async fn fetch_all_tracks(
    client: &QqClient,
    top_id: i64,
) -> Result<(TopItem, Vec<SearchSong>), PlatformError> {
    let mut offset = 0usize;
    let mut meta = None;
    let mut songs = Vec::new();
    loop {
        let (item, mut page) = fetch_detail_page(client, top_id, offset, PAGE_SIZE).await?;
        let total = item.total_num.max(0) as usize;
        if meta.is_none() {
            meta = Some(item);
        }
        let count = page.len();
        songs.append(&mut page);
        let reached_total = total > 0 && songs.len() >= total;
        if count == 0 || reached_total || songs.len() >= MAX_TRACKS {
            break;
        }
        offset += count;
    }
    let meta = meta.ok_or_else(|| PlatformError::BadResponse {
        platform: ID,
        message: "榜单详情缺少基础信息".into(),
    })?;
    Ok((meta, songs))
}

pub async fn detail_with_tracks(
    client: &QqClient,
    id: &str,
) -> Result<(PlaylistDetail, Vec<Track>), PlatformError> {
    let top_id = parse_top_id(id)?;
    let (item, songs) = fetch_all_tracks(client, top_id).await?;
    let tracks: Vec<Track> = songs.iter().map(map::track_from_song).collect();
    let detail = detail_from_item(&item, &songs);
    Ok((detail, tracks))
}

pub async fn detail(client: &QqClient, id: &str) -> Result<PlaylistDetail, PlatformError> {
    Ok(detail_with_tracks(client, id).await?.0)
}

pub async fn tracks(
    client: &QqClient,
    id: &str,
    offset: usize,
    limit: Option<usize>,
) -> Result<Vec<Track>, PlatformError> {
    let top_id = parse_top_id(id)?;
    let max = limit.unwrap_or(MAX_TRACKS).min(MAX_TRACKS);
    if max == 0 {
        return Ok(Vec::new());
    }
    let mut begin = offset;
    let mut songs = Vec::new();
    while songs.len() < max {
        let num = (max - songs.len()).min(PAGE_SIZE);
        let (item, mut page) = fetch_detail_page(client, top_id, begin, num).await?;
        let count = page.len();
        songs.append(&mut page);
        let total = item.total_num.max(0) as usize;
        if count == 0 || (total > 0 && begin + count >= total) {
            break;
        }
        begin += count;
    }
    songs.truncate(max);
    Ok(songs.iter().map(map::track_from_song).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_ids_are_prefixed_and_parsed() {
        assert_eq!(toplist_id(26), "top:26");
        assert!(is_toplist_id("top:26"));
        assert_eq!(parse_top_id("top:26").unwrap(), 26);
        assert!(!is_toplist_id("26"));
        assert!(parse_top_id("26").is_err());
    }

    #[test]
    fn strips_toplist_html() {
        assert_eq!(
            strip_html("1. 榜单定义：<br>2. 更新频率：每日"),
            "1. 榜单定义： 2. 更新频率：每日"
        );
    }
}
