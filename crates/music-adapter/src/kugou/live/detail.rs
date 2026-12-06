//! 酷狗歌曲、专辑与歌手详情。
//!
//! 详情走社区 KMR 路由，字段按真实响应的大小写与层级做容错映射。
//! 端点签名仍由 `KugouClient` 统一完成；本模块只构造业务参数。

use super::client::{now_secs, value_i64, KugouClient};
use super::config::LiveConfig;
use super::extract;
use super::sign::sign_meta;
use super::ID;
use music_core::{
    Album, AlbumDetail, ArtistDetail, ArtistItem, Credits, PlatformError, SearchCategory,
    SearchQuery, Track,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub const ENDPOINT_SONG: &str = "/v1/audio/audio";
pub const ENDPOINT_ALBUM: &str = "/kmr/v2/albums";
pub const ENDPOINT_ALBUM_TRACKS: &str = "/v1/album_audio/lite";
pub const ENDPOINT_ARTIST: &str = "/kmr/v3/author";
pub const ENDPOINT_ARTIST_TRACKS: &str = "/openapi/kmr/v2/audio_group/author";
pub const ENDPOINT_ARTIST_ALBUMS: &str = "/kmr/v1/author/albums";

pub const ROUTER_KMR: &str = "kmr.service.kugou.com";
pub const ROUTER_OPENAPI: &str = "openapi.kugou.com";
const TID_ALBUM: &str = "255";
const TID_ARTIST: &str = "36";

const ALBUM_FIELDS: &str = "album_id,album_name,publish_date,sizable_cover,intro,language,is_publish,heat,type,quality,authors,exclusive,author_name,trans_param";

/// 歌曲详情与社区写操作需要的隐式 id。
#[derive(Debug, Clone)]
pub struct SongMeta {
    pub track: Track,
    pub album_id: Option<String>,
    pub mixsongid: Option<String>,
}

pub async fn song(
    client: &KugouClient,
    config: &LiveConfig,
    track: &Track,
) -> Result<SongMeta, PlatformError> {
    let hash = track.source_id.trim().to_ascii_lowercase();
    if hash.is_empty() {
        return Err(PlatformError::bad_response(ID, "酷狗曲目缺少 hash"));
    }
    let clienttime = now_millis();
    let mut body = Map::new();
    body.insert("appid".into(), json!(config.appid));
    body.insert("clienttime".into(), json!(clienttime));
    body.insert("clientver".into(), json!(config.clientver));
    body.insert("data".into(), json!([{ "hash": hash, "audio_id": 0 }]));
    body.insert("dfid".into(), json!(config.device.dfid));
    body.insert(
        "key".into(),
        json!(sign_meta(
            &clienttime.to_string(),
            &config.appid,
            &config.clientver,
            &config.sign_salt
        )),
    );
    body.insert("mid".into(), json!(config.device.mid));
    if let Some(token) = &config.token {
        body.insert("token".into(), json!(token));
    }
    if let Some(userid) = &config.userid {
        body.insert("userid".into(), json!(userid));
    }

    let envelope = client
        .post(
            ENDPOINT_SONG,
            BTreeMap::new(),
            &Value::Object(body),
            Some(ROUTER_KMR),
        )
        .await?;
    let record = extract::first_object(&envelope.data)
        .ok_or_else(|| PlatformError::unavailable(ID, format!("酷狗歌曲 {hash} 不存在")))?;
    let mut mapped =
        extract::song_track(&Value::Object(record.clone())).unwrap_or_else(|| track.clone());
    mapped.source_id = mapped.source_id.trim().to_ascii_lowercase();
    if mapped.source_id.is_empty() {
        mapped.source_id = hash;
    }
    if mapped.title.trim().is_empty() {
        mapped.title = track.title.clone();
    }
    if mapped.artists.is_empty() {
        mapped.artists = track.artists.clone();
    }
    if let Some((prefix, rest)) = mapped.title.split_once(" - ") {
        if mapped
            .artists
            .iter()
            .any(|artist| prefix.trim().contains(artist.name.as_str()))
            && !rest.trim().is_empty()
        {
            mapped.title = rest.trim().to_string();
        }
    }
    if mapped.album.is_none() {
        mapped.album = track.album.clone();
    }
    if mapped.cover_url.is_none() {
        mapped.cover_url = track.cover_url.clone();
    }
    mapped.credits = credits(record);

    Ok(SongMeta {
        album_id: id_field(record, &["album_id", "AlbumID", "albumid"]),
        mixsongid: id_field(
            record,
            &["mixsongid", "MixSongID", "album_audio_id", "AlbumAudioID"],
        ),
        track: mapped,
    })
}

/// 解析评论、相似歌曲与歌单写入需要的 `mixsongid`。
///
/// KMR 的单曲详情只返回 `audio_id`，社区接口要求的是搜索结果里的
/// `MixSongID`。这里按 hash 在搜索结果中精确匹配，避免把 `audio_id`
/// 误当成 `mixsongid`。
pub async fn mixsongid(
    client: &KugouClient,
    config: &LiveConfig,
    meta: &SongMeta,
) -> Result<String, PlatformError> {
    if let Some(id) = meta
        .mixsongid
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Ok(id.to_string());
    }

    let mut keyword = meta.track.title.trim().to_string();
    if let Some(artist) = meta.track.artists.first() {
        keyword.push(' ');
        keyword.push_str(artist.name.trim());
    }
    let query = SearchQuery::new(keyword.trim(), SearchCategory::Song, 30);
    let endpoint = super::search::endpoint(SearchCategory::Song).ok_or(
        PlatformError::UnsupportedCategory {
            platform: ID,
            category: SearchCategory::Song,
        },
    )?;
    let params = super::search::params(SearchCategory::Song, &query, config);
    let envelope = client
        .get(endpoint, params, Some(super::search::ROUTER_HEADER))
        .await?;

    for object in extract::objects(&envelope.data) {
        let value = Value::Object(object.clone());
        let Some(hash) = extract::text(&value, &["Hash", "FileHash", "file_hash", "hash"]) else {
            continue;
        };
        if !hash.eq_ignore_ascii_case(&meta.track.source_id) {
            continue;
        }
        if let Some(id) = extract::text(
            &value,
            &["MixSongID", "mixsongid", "mix_song_id", "album_audio_id"],
        ) {
            return Ok(id);
        }
    }

    Err(PlatformError::bad_response(
        ID,
        format!(
            "无法从搜索结果解析 mixsongid（hash={}）",
            meta.track.source_id
        ),
    ))
}

pub async fn album(
    client: &KugouClient,
    _config: &LiveConfig,
    album_id: &str,
) -> Result<AlbumDetail, PlatformError> {
    let album_id = require_id(album_id, "专辑 id")?;
    let body = json!({
        "data": [{ "album_id": album_id }],
        "is_buy": 0,
        "fields": ALBUM_FIELDS,
    });
    let envelope = client
        .post_with_tid(
            ENDPOINT_ALBUM,
            BTreeMap::new(),
            &body,
            Some(ROUTER_OPENAPI),
            TID_ALBUM,
        )
        .await?;
    let record_value = Value::Object(
        extract::first_object(&envelope.data)
            .ok_or_else(|| PlatformError::unavailable(ID, format!("酷狗专辑 {album_id} 不存在")))?
            .clone(),
    );
    let record = record_value
        .as_object()
        .ok_or_else(|| PlatformError::unavailable(ID, format!("酷狗专辑 {album_id} 不存在")))?;

    let album = album_from(record, album_id);
    let description = extract::text(&record_value, &["intro", "description", "desc"]);
    let publish_time_ms = extract::timestamp_ms(
        &record_value,
        &["publish_date", "publish_time", "release_time", "pub_time"],
    );
    let company = extract::text(&record_value, &["company", "publish_company", "label"]);
    let aliases = extract::string_list(&record_value, &["alias", "aliases", "language"]);
    let tracks = album_tracks(client, album_id).await?;

    Ok(AlbumDetail {
        album,
        aliases,
        description,
        publish_time_ms,
        company,
        tracks,
    })
}

pub async fn artist(
    client: &KugouClient,
    config: &LiveConfig,
    artist_id: &str,
) -> Result<ArtistDetail, PlatformError> {
    let artist_id = require_id(artist_id, "歌手 id")?;
    let body = json!({ "author_id": artist_id });
    let envelope = client
        .post_with_tid(
            ENDPOINT_ARTIST,
            BTreeMap::new(),
            &body,
            Some(ROUTER_OPENAPI),
            TID_ARTIST,
        )
        .await?;
    let record_value = Value::Object(
        extract::first_object(&envelope.data)
            .ok_or_else(|| PlatformError::unavailable(ID, format!("酷狗歌手 {artist_id} 不存在")))?
            .clone(),
    );
    let record = record_value
        .as_object()
        .ok_or_else(|| PlatformError::unavailable(ID, format!("酷狗歌手 {artist_id} 不存在")))?;

    let name = extract::text(
        &record_value,
        &["author_name", "AuthorName", "singer_name", "name"],
    )
    .unwrap_or_else(|| "未知歌手".into());
    let artist = ArtistItem {
        source: ID,
        artist_id: artist_id.to_string(),
        name,
        cover_url: extract::cover_url(
            &record_value,
            &[
                "avatar",
                "Avatar",
                "sizable_cover",
                "imgurl",
                "image",
                "cover",
            ],
        ),
    };

    let hot_songs = artist_tracks(client, config, artist_id)
        .await
        .unwrap_or_default();
    let albums = artist_albums(client, config, artist_id)
        .await
        .unwrap_or_default();
    Ok(ArtistDetail {
        description: extract::text(&record_value, &["intro", "description", "desc", "profile"]),
        aliases: extract::string_list(&record_value, &["alias", "aliases", "english_name"]),
        followed: extract::boolean(&record_value, &["followed", "is_follow", "is_followed"])
            .unwrap_or(false),
        music_count: count_field(record, &["music_count", "song_count", "audio_count"]),
        album_count: count_field(record, &["album_count", "albums_count"]),
        mv_count: count_field(record, &["mv_count", "video_count"]),
        hot_songs_more: false,
        albums_more: false,
        artist,
        hot_songs,
        albums,
    })
}

async fn album_tracks(client: &KugouClient, album_id: &str) -> Result<Vec<Track>, PlatformError> {
    let mut tracks = Vec::new();
    for page in 1..=20 {
        let body = json!({
            "album_id": album_id,
            "is_buy": "",
            "page": page,
            "pagesize": 30,
        });
        let envelope = client
            .post_with_tid(
                ENDPOINT_ALBUM_TRACKS,
                BTreeMap::new(),
                &body,
                Some(ROUTER_OPENAPI),
                TID_ALBUM,
            )
            .await?;
        let mut page_tracks = envelope
            .data
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter_map(extract::song_track)
            .collect::<Vec<_>>();
        if page_tracks.is_empty() {
            page_tracks = extract::song_objects(&envelope.data)
                .into_iter()
                .filter_map(|value| extract::song_track(&Value::Object(value.clone())))
                .collect();
        }
        let count = page_tracks.len();
        tracks.extend(page_tracks);
        if count < 30 {
            break;
        }
    }
    Ok(tracks)
}

async fn artist_tracks(
    client: &KugouClient,
    _config: &LiveConfig,
    artist_id: &str,
) -> Result<Vec<Track>, PlatformError> {
    let params = BTreeMap::from([
        ("author_id".to_string(), artist_id.to_string()),
        ("area_code".to_string(), "all".to_string()),
        ("sort".to_string(), "1".to_string()),
        ("page".to_string(), "1".to_string()),
        ("pagesize".to_string(), "30".to_string()),
        ("replace_api_version".to_string(), "1".to_string()),
        ("mvdata_need".to_string(), "1".to_string()),
        ("show_audio_honor".to_string(), "1".to_string()),
        ("show_audio_tag".to_string(), "1".to_string()),
        ("replace_need".to_string(), "1".to_string()),
    ]);
    let envelope = client
        .get_with_tid(ENDPOINT_ARTIST_TRACKS, params, None, TID_ARTIST)
        .await?;
    Ok(track_values(&envelope.data))
}

async fn artist_albums(
    client: &KugouClient,
    config: &LiveConfig,
    artist_id: &str,
) -> Result<Vec<Album>, PlatformError> {
    let clienttime = now_secs();
    let body = json!({
        "appid": config.appid,
        "clientver": config.clientver,
        "mid": config.device.mid,
        "clienttime": clienttime,
        "key": sign_meta(&clienttime.to_string(), &config.appid, &config.clientver, &config.sign_salt),
        "author_id": artist_id,
        "pagesize": 30,
        "page": 1,
        "sort": 3,
        "category": 1,
        "area_code": "all",
    });
    let envelope = client
        .post_with_tid(
            ENDPOINT_ARTIST_ALBUMS,
            BTreeMap::new(),
            &body,
            Some(ROUTER_OPENAPI),
            TID_ARTIST,
        )
        .await?;
    Ok(extract::objects(&envelope.data)
        .into_iter()
        .filter_map(|value| {
            let value = Value::Object(value.clone());
            let id = extract::text(&value, &["album_id", "AlbumID", "albumid", "id"])?;
            Some(Album {
                source: ID,
                album_id: id,
                title: extract::text(&value, &["album_name", "AlbumName", "name"])
                    .unwrap_or_else(|| "未知专辑".into()),
                artists: extract::artists(&value, &["authors", "singer", "author_name"]),
                cover_url: extract::cover_url(
                    &value,
                    &["sizable_cover", "cover", "img", "image", "album_img"],
                ),
                song_count: count_field(value.as_object().unwrap(), &["song_count", "songcount"]),
            })
        })
        .collect())
}

fn album_from(value: &Map<String, Value>, requested_id: &str) -> Album {
    let value = Value::Object(value.clone());
    Album {
        source: ID,
        album_id: extract::text(&value, &["album_id", "AlbumID", "albumid", "id"])
            .unwrap_or_else(|| requested_id.to_string()),
        title: extract::text(
            &value,
            &["album_name", "AlbumName", "albumname", "name", "title"],
        )
        .unwrap_or_else(|| "未知专辑".into()),
        artists: extract::artists(&value, &["authors", "singer", "singername", "author_name"]),
        cover_url: extract::cover_url(
            &value,
            &["sizable_cover", "cover", "img", "image", "album_img"],
        ),
        song_count: value
            .as_object()
            .and_then(|map| count_field(map, &["song_count", "songcount", "song_num"])),
    }
}

fn track_values(data: &Value) -> Vec<Track> {
    let mut seen = std::collections::BTreeSet::new();
    extract::song_objects(data)
        .into_iter()
        .filter_map(|value| extract::song_track(&Value::Object(value.clone())))
        .filter(|track| seen.insert(track.source_id.clone()))
        .collect()
}

fn credits(value: &Map<String, Value>) -> Credits {
    let value = Value::Object(value.clone());
    Credits {
        lyricists: credit_names(&value, &["lyricist", "lyricists", "lyric", "作词"]),
        composers: credit_names(&value, &["composer", "composers", "compose", "作曲"]),
        arrangers: credit_names(&value, &["arranger", "arrangers", "arrange", "编曲"]),
    }
}

fn credit_names(value: &Value, keys: &[&str]) -> Vec<String> {
    let names = extract::string_list(value, keys);
    if names.is_empty() {
        extract::text(value, keys)
            .map(|text| {
                text.split(['、', '&', ',', '，', ';', '；', '/'])
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    } else {
        names
    }
}

fn id_field(value: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    extract::text(&Value::Object(value.clone()), keys)
}

fn count_field(value: &Map<String, Value>, keys: &[&str]) -> Option<u32> {
    keys.iter()
        .find_map(|key| value.get(*key))
        .and_then(value_i64)
        .and_then(|value| u32::try_from(value).ok())
}

fn require_id<'a>(value: &'a str, label: &str) -> Result<&'a str, PlatformError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(PlatformError::bad_response(ID, format!("{label}不能为空")));
    }
    Ok(value)
}

fn now_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default()
}
