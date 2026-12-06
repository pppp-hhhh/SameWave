//! QQ 社区 Web 歌单。
//!
//! 读接口：
//! - 歌单详情 / 曲目：`music.srfDissInfo.DissInfo/CgiGetDiss`；
//! - 当前账号歌单：`music.musicasset.PlaylistBaseRead/GetPlaylistByUin`。
//!
//! “我喜欢”不是普通歌单：目录 ID 固定为 201，详情必须用
//! `disstid=0&dirid=201`，对外统一暴露为歌单 ID `201`。
//! 写操作在 `playlist_write.rs` 与 `favorite.rs`，读取只负责详情与分页。

use super::client::{comm, QqClient};
use super::dto::{
    DissData, DissInfo, PlaylistSquareData, SearchSong, UserPlaylist, UserPlaylistData,
};
use super::map;
use super::rank;
use crate::qq::ID;
use music_core::{
    PlatformError, Playlist, PlaylistDetail, SearchCategory, SearchHit, SearchQuery, Track,
};
use serde_json::{json, Value};

pub const MODULE: &str = "music.srfDissInfo.DissInfo";
pub const METHOD: &str = "CgiGetDiss";
pub const USER_MODULE: &str = "music.musicasset.PlaylistBaseRead";
pub const USER_METHOD: &str = "GetPlaylistByUin";
pub const SQUARE_MODULE: &str = "music.playlist.PlaylistSquare";
pub const SQUARE_METHOD: &str = "GetRecommendFeed";

/// “我喜欢”的固定目录 ID。
pub const LIKED_DIRID: i64 = 201;
const PAGE_SIZE: usize = 100;
const PREVIEW_SIZE: usize = 10;
const MAX_TRACKS: usize = 5000;

fn is_liked(id: &str) -> bool {
    id.trim() == LIKED_DIRID.to_string()
}

fn numeric_id(id: &str) -> Result<i64, PlatformError> {
    id.trim()
        .parse::<i64>()
        .map_err(|_| PlatformError::bad_response(ID, format!("歌单 ID 不是数字: {id}")))
}

pub fn envelope(
    client: &QqClient,
    id: &str,
    song_begin: usize,
    song_num: usize,
) -> Result<Value, PlatformError> {
    let mut param = json!({
        "disstid": 0,
        "dirid": 0,
        "tag": true,
        "song_begin": song_begin,
        "song_num": song_num,
        "userinfo": true,
        "orderlist": true,
        "onlysonglist": false
    });

    if is_liked(id) {
        param["dirid"] = json!(LIKED_DIRID);
        if let Some(euin) = client.config().auth.euin() {
            param["enc_host_uin"] = json!(euin);
        }
    } else {
        param["disstid"] = json!(numeric_id(id)?);
    }

    Ok(json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": MODULE,
            "method": METHOD,
            "param": param
        }
    }))
}

pub async fn fetch_page(
    client: &QqClient,
    id: &str,
    song_begin: usize,
    song_num: usize,
) -> Result<DissData, PlatformError> {
    let body = envelope(client, id, song_begin, song_num)?;
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
        platform: ID,
        message: format!("歌单详情结构异常: {error}"),
    })
}

async fn fetch_all(
    client: &QqClient,
    id: &str,
) -> Result<(DissInfo, Vec<SearchSong>, bool), PlatformError> {
    let mut begin = 0usize;
    let mut info = None;
    let mut songs = Vec::new();
    let mut subscribed = false;

    loop {
        let page = fetch_page(client, id, begin, PAGE_SIZE).await?;
        if info.is_none() {
            info = page.dirinfo.clone();
        }
        let total = page.total_song_num.max(0) as usize;
        let hasmore = page.hasmore != 0;
        subscribed |= page.accessed_byfav != 0;
        let count = page.songlist.len();
        songs.extend(page.songlist);

        let reached_total = total > 0 && songs.len() >= total;
        if count == 0 || !hasmore || reached_total || songs.len() >= MAX_TRACKS {
            break;
        }
        begin += count;
    }

    let info = info.ok_or_else(|| PlatformError::BadResponse {
        platform: ID,
        message: "歌单详情缺少 dirinfo".into(),
    })?;
    Ok((info, songs, subscribed))
}

fn detail_from_info(
    id: &str,
    info: &DissInfo,
    songs: &[SearchSong],
    total: usize,
    subscribed: bool,
) -> PlaylistDetail {
    let liked = is_liked(id);
    let playlist_id = if liked {
        LIKED_DIRID.to_string()
    } else if info.id > 0 {
        info.id.to_string()
    } else {
        id.trim().to_string()
    };
    let creator = if liked {
        Some("我".to_string())
    } else {
        let name = if info.host_nick.trim().is_empty() {
            info.creator
                .as_ref()
                .map(|creator| creator.display_name())
                .unwrap_or("")
        } else {
            info.host_nick.trim()
        };
        (!name.is_empty()).then(|| name.to_string())
    };
    let description = info.desc.trim();
    let track_count = if info.songnum > 0 {
        usize::try_from(info.songnum).unwrap_or(total)
    } else {
        total
    };

    PlaylistDetail {
        playlist: Playlist {
            source: ID,
            playlist_id,
            title: info.title.trim().to_string(),
            creator,
            cover_url: (!info.picurl.trim().is_empty()).then(|| info.picurl.trim().to_string()),
            track_count: u32::try_from(track_count).ok(),
        },
        description: (!description.is_empty()).then(|| description.to_string()),
        tags: info
            .vec_tagname
            .iter()
            .map(|tag| tag.trim().to_string())
            .filter(|tag| !tag.is_empty())
            .collect(),
        subscribed,
        is_private: info.dir_show == 0 || info.dir_show == 2,
        creator_id: (!info.encrypt_uin.trim().is_empty())
            .then(|| info.encrypt_uin.trim().to_string()),
        play_count: (info.listennum > 0).then_some(info.listennum as u64),
        track_ids: songs.iter().map(|song| song.mid.clone()).collect(),
        tracks: songs
            .iter()
            .take(PREVIEW_SIZE)
            .map(map::track_from_song)
            .collect(),
    }
}

/// 歌单详情与全量曲目。
///
/// 详情接口必须翻页才能拿到完整 `track_ids`；这里一次取全，
/// 再只把前 10 首放进 `PlaylistDetail.tracks` 作为预览。
pub async fn detail_with_tracks(
    client: &QqClient,
    id: &str,
) -> Result<(PlaylistDetail, Vec<Track>), PlatformError> {
    if rank::is_toplist_id(id) {
        return rank::detail_with_tracks(client, id).await;
    }
    let (info, songs, subscribed) = fetch_all(client, id).await?;
    let tracks: Vec<Track> = songs.iter().map(map::track_from_song).collect();
    let detail = detail_from_info(id, &info, &songs, tracks.len(), subscribed);
    Ok((detail, tracks))
}

pub async fn detail(client: &QqClient, id: &str) -> Result<PlaylistDetail, PlatformError> {
    if rank::is_toplist_id(id) {
        return rank::detail(client, id).await;
    }
    Ok(detail_with_tracks(client, id).await?.0)
}

/// 按歌单原始顺序取曲目。`limit=None` 表示取全部。
pub async fn tracks(
    client: &QqClient,
    id: &str,
    offset: usize,
    limit: Option<usize>,
) -> Result<Vec<Track>, PlatformError> {
    if rank::is_toplist_id(id) {
        return rank::tracks(client, id, offset, limit).await;
    }
    let max = limit.unwrap_or(MAX_TRACKS).min(MAX_TRACKS);
    if max == 0 {
        return Ok(Vec::new());
    }

    let mut begin = offset;
    let mut tracks = Vec::new();
    while tracks.len() < max {
        let num = (max - tracks.len()).min(PAGE_SIZE);
        let page = fetch_page(client, id, begin, num).await?;
        let count = page.songlist.len();
        let hasmore = page.hasmore != 0;
        tracks.extend(
            page.songlist
                .into_iter()
                .map(|song| map::track_from_song(&song)),
        );

        if count == 0 || !hasmore {
            break;
        }
        begin += count;
    }
    tracks.truncate(max);
    Ok(tracks)
}

/// 当前账号的歌单。`limit=None` 表示取全部。
pub async fn my_playlists(
    client: &QqClient,
    limit: Option<usize>,
    offset: usize,
) -> Result<Vec<Playlist>, PlatformError> {
    let (_, records) = user_playlist_records(client).await?;
    Ok(records
        .iter()
        .skip(offset)
        .take(limit.unwrap_or(usize::MAX))
        .map(map::playlist_from_user_record)
        .collect())
}

/// “我喜欢”的完整 songmid 列表。
pub async fn liked_song_ids(client: &QqClient) -> Result<Vec<String>, PlatformError> {
    let (_, songs, _) = fetch_all(client, &LIKED_DIRID.to_string()).await?;
    Ok(songs
        .into_iter()
        .map(|song| song.mid)
        .filter(|mid| !mid.trim().is_empty())
        .collect())
}

/// “我喜欢”曲目，按收藏顺序分页。
pub async fn liked_songs(
    client: &QqClient,
    offset: usize,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    tracks(client, &LIKED_DIRID.to_string(), offset, Some(limit)).await
}

/// 账户统计与列表共用一次请求。
pub(super) async fn user_playlist_records(
    client: &QqClient,
) -> Result<(i64, Vec<UserPlaylist>), PlatformError> {
    let uin = client
        .config()
        .auth
        .uin()
        .ok_or(PlatformError::Unauthorized { platform: ID })?;
    let body = json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": USER_MODULE,
            "method": USER_METHOD,
            "param": { "uin": uin }
        }
    });
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    let data: UserPlaylistData =
        serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("账户歌单结构异常: {error}"),
        })?;
    Ok((data.total, data.v_playlist))
}

/// 只搜索歌单。QQ 综合搜索没有 offset 参数，这里在预览结果内切片。
pub async fn search_playlists(
    client: &QqClient,
    keyword: &str,
    limit: usize,
    offset: usize,
) -> Result<Vec<Playlist>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let take = limit.saturating_add(offset).min(50);
    let hits = super::search::search(
        client,
        &SearchQuery::new(keyword, SearchCategory::Playlist, take),
    )
    .await?;
    Ok(hits
        .into_iter()
        .filter_map(|hit| match hit {
            SearchHit::Playlist(playlist) => Some(playlist),
            _ => None,
        })
        .skip(offset)
        .take(limit)
        .collect())
}

/// 歌单广场 / 推荐歌单。
///
/// QQ 的社区接口只提供一条推荐流，没有分类与排序参数；`cat` / `order`
/// 由上层展示，这里只使用 `offset` 作为 `From`、`limit` 作为 `Size`。
pub async fn square(
    client: &QqClient,
    limit: usize,
    offset: usize,
) -> Result<Vec<Playlist>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }

    let body = json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": SQUARE_MODULE,
            "method": SQUARE_METHOD,
            "param": {
                "From": offset,
                "Size": limit
            }
        }
    });
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    let data: PlaylistSquareData =
        serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("歌单广场结构异常: {error}"),
        })?;

    Ok(data
        .list
        .iter()
        .filter_map(|entry| entry.playlist.as_ref())
        .filter_map(|playlist| playlist.basic.as_ref())
        .filter(|basic| basic.tid > 0 || basic.dirid > 0)
        .take(limit)
        .map(map::playlist_from_square)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::qq::auth::QqAuth;
    use crate::qq::live::QqLiveConfig;

    #[test]
    fn liked_playlist_uses_dirid_201() {
        let config = QqLiveConfig::new(
            "https://example.invalid",
            QqAuth::from_cookie("uin=o123; qm_keyst=k; euin=ENC"),
            false,
        );
        let client = QqClient::new(config).expect("client");
        let body = envelope(&client, "201", 0, 10).expect("envelope");
        assert_eq!(body["req_0"]["param"]["disstid"], 0);
        assert_eq!(body["req_0"]["param"]["dirid"], LIKED_DIRID);
        assert_eq!(body["req_0"]["param"]["enc_host_uin"], "ENC");
    }

    #[test]
    fn normal_playlist_uses_disstid() {
        let config = QqLiveConfig::new("https://example.invalid", QqAuth::default(), false);
        let client = QqClient::new(config).expect("client");
        let body = envelope(&client, "1169459379", 20, 10).expect("envelope");
        assert_eq!(body["req_0"]["param"]["disstid"], 1169459379i64);
        assert_eq!(body["req_0"]["param"]["dirid"], 0);
        assert_eq!(body["req_0"]["param"]["song_begin"], 20);
    }
}
