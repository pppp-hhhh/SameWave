//! 酷狗社区网关的响应结构。
//!
//! 社区接口的字段名在标准版、概念版与不同端点之间并不完全一致，
//! 因此这里对同一语义保留多个别名；数字/字符串混用一律用 `Value`
//! 接住，再由映射层统一转换。

#![allow(dead_code)]

use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// 搜索分页的原始响应。数组字段可能是 `lists`、`list` 或 `info`。
#[derive(Debug, Clone, Deserialize, Default)]
pub struct RawPage {
    #[serde(default)]
    pub total: Option<i64>,
    #[serde(default)]
    pub lists: Option<Value>,
    #[serde(default)]
    pub list: Option<Value>,
    #[serde(default)]
    pub info: Option<Value>,
    #[serde(default)]
    pub songs: Option<Value>,
    #[serde(default)]
    pub albums: Option<Value>,
    #[serde(default)]
    pub authors: Option<Value>,
    #[serde(default)]
    pub special_list: Option<Value>,
}

impl RawPage {
    /// 按常见键顺序取第一个数组。
    pub fn array(&self) -> Option<&Vec<Value>> {
        [
            self.lists.as_ref(),
            self.list.as_ref(),
            self.info.as_ref(),
            self.songs.as_ref(),
            self.albums.as_ref(),
            self.authors.as_ref(),
            self.special_list.as_ref(),
        ]
        .into_iter()
        .flatten()
        .find_map(|value| value.as_array().filter(|items| !items.is_empty()))
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct AuthorDto {
    #[serde(
        default,
        alias = "AuthorId",
        alias = "author_id",
        alias = "singerid",
        alias = "singer_id"
    )]
    pub id: Option<Value>,
    #[serde(
        default,
        alias = "AuthorName",
        alias = "author_name",
        alias = "singername",
        alias = "singer_name",
        alias = "name"
    )]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SongRecord {
    #[serde(
        default,
        alias = "FileHash",
        alias = "fileHash",
        alias = "HASH",
        alias = "Hash"
    )]
    pub hash: Option<String>,
    #[serde(default, alias = "SongName", alias = "song_name")]
    pub songname: Option<String>,
    /// 公开歌单曲目接口使用 `name`，值是“歌手 - 歌名”。
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, alias = "FileName", alias = "file_name")]
    pub filename: Option<String>,
    #[serde(default)]
    pub audio_name: Option<String>,
    #[serde(default, alias = "SingerName")]
    pub singername: Option<String>,
    #[serde(default, alias = "AuthorName")]
    pub author_name: Option<String>,
    #[serde(default)]
    pub authors: Option<Value>,
    #[serde(default)]
    pub singerinfo: Option<Value>,
    #[serde(default, alias = "AlbumName", alias = "albumname")]
    pub album_name: Option<String>,
    /// 公开歌单曲目接口把专辑放在 `albuminfo.name`。
    #[serde(default)]
    pub albuminfo: Option<Value>,
    #[serde(default, alias = "AlbumID", alias = "albumid")]
    pub album_id: Option<Value>,
    #[serde(default, alias = "MixSongID", alias = "mixsongid")]
    pub album_audio_id: Option<Value>,
    #[serde(default, alias = "Duration")]
    pub duration: Option<Value>,
    #[serde(default)]
    pub timelen: Option<Value>,
    #[serde(
        default,
        alias = "TimeLength",
        alias = "timeLength",
        alias = "time_length",
        alias = "timelength"
    )]
    pub time_length: Option<Value>,
    #[serde(default)]
    pub sizable_cover: Option<String>,
    #[serde(default)]
    pub album_img: Option<String>,
    /// 公开歌单曲目接口的封面字段。
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub trans_param: Option<Value>,
    #[serde(default)]
    pub privilege: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct AlbumRecord {
    #[serde(default, alias = "AlbumID", alias = "albumid", alias = "id")]
    pub album_id: Option<Value>,
    #[serde(default, alias = "AlbumName", alias = "albumname", alias = "name")]
    pub album_name: Option<String>,
    #[serde(default, alias = "SingerName")]
    pub singername: Option<String>,
    #[serde(default, alias = "AuthorName", alias = "author_name")]
    pub author_name: Option<String>,
    #[serde(default, alias = "singer")]
    pub authors: Option<Value>,
    #[serde(default)]
    pub sizable_cover: Option<String>,
    #[serde(default, alias = "album_img", alias = "img")]
    pub cover: Option<String>,
    #[serde(default, alias = "song_count")]
    pub songcount: Option<Value>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ArtistRecord {
    #[serde(
        default,
        alias = "AuthorId",
        alias = "author_id",
        alias = "authorid",
        alias = "singerid",
        alias = "singer_id",
        alias = "id"
    )]
    pub author_id: Option<Value>,
    #[serde(
        default,
        alias = "AuthorName",
        alias = "author_name",
        alias = "authorname",
        alias = "singername",
        alias = "name"
    )]
    pub author_name: Option<String>,
    #[serde(
        default,
        alias = "Avatar",
        alias = "author_img",
        alias = "singer_img",
        alias = "sizable_cover",
        alias = "image",
        alias = "avatar"
    )]
    pub imgurl: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct PlaylistRecord {
    pub special_id: Option<Value>,
    pub special_name: Option<String>,
    pub image: Option<String>,
    pub nickname: Option<String>,
    pub songcount: Option<Value>,
}

impl<'de> Deserialize<'de> for PlaylistRecord {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = Value::deserialize(deserializer)?;
        let map = value
            .as_object()
            .ok_or_else(|| serde::de::Error::custom("playlist record 不是对象"))?;
        Ok(Self {
            special_id: value_any(
                map,
                &[
                    "gid",
                    "global_collection_id",
                    "globalCollectionId",
                    "specialid",
                    "special_id",
                    "listid",
                    "list_id",
                    "id",
                ],
            ),
            special_name: text_any(
                map,
                &[
                    "specialname",
                    "special_name",
                    "listname",
                    "list_name",
                    "collection_name",
                    "name",
                    "title",
                ],
            ),
            image: text_any(
                map,
                &[
                    "imgurl",
                    "pic",
                    "cover",
                    "cover_url",
                    "list_pic",
                    "image",
                    "sizable_cover",
                    "img",
                ],
            ),
            nickname: text_any(
                map,
                &[
                    "username",
                    "owner_name",
                    "creator",
                    "list_create_username",
                    "create_user_name",
                    "user_name",
                    "nickname",
                ],
            ),
            songcount: value_any(
                map,
                &[
                    "song_count",
                    "songcount",
                    "count",
                    "track_count",
                    "trackCount",
                    "total",
                    "file_count",
                ],
            ),
        })
    }
}

fn value_any(map: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<Value> {
    keys.iter()
        .filter_map(|key| map.get(*key))
        .find(|value| !value.is_null())
        .cloned()
}

fn text_any(map: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| match map.get(*key)? {
        Value::String(text) => {
            let text = text.trim();
            (!text.is_empty()).then(|| text.to_string())
        }
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    })
}

#[derive(Debug, Clone, Default)]
pub struct MvRecord {
    pub mv_id: Option<Value>,
    pub title: Option<String>,
    pub image: Option<String>,
    pub singername: Option<String>,
    pub authors: Option<Value>,
    pub duration: Option<Value>,
    pub time_length: Option<Value>,
}

impl<'de> Deserialize<'de> for MvRecord {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = Value::deserialize(deserializer)?;
        let map = value
            .as_object()
            .ok_or_else(|| serde::de::Error::custom("mv record 不是对象"))?;
        Ok(Self {
            mv_id: value_any(map, &["MvID", "mv_id", "mvid", "video_id"]),
            title: text_any(
                map,
                &["MvName", "mv_name", "name", "title", "FileName", "filename"],
            ),
            image: text_any(map, &["Pic", "pic", "sizable_cover", "cover", "imgurl"]),
            singername: text_any(
                map,
                &["SingerName", "author_name", "singer_name", "singername"],
            ),
            authors: value_any(map, &["authors", "singers", "singer"]),
            duration: value_any(map, &["Duration", "duration"]),
            time_length: value_any(map, &["TimeLength", "time_length", "timelength"]),
        })
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct LyricRecord {
    #[serde(default, alias = "FileHash")]
    pub hash: Option<String>,
    #[serde(default, alias = "SongName")]
    pub songname: Option<String>,
    #[serde(default, alias = "SingerName")]
    pub singername: Option<String>,
    #[serde(default)]
    pub authors: Option<Value>,
    #[serde(default, alias = "Duration")]
    pub duration: Option<Value>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct PrivilegeData {
    #[serde(default)]
    pub hash: Option<Value>,
    #[serde(default, alias = "albumid")]
    pub album_id: Option<Value>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub singername: Option<String>,
    #[serde(default, alias = "albumname")]
    pub album_name: Option<String>,
    #[serde(default)]
    pub relate_goods: Vec<RelateGood>,
    #[serde(default)]
    pub trans_param: Option<Value>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct RelateGood {
    #[serde(default)]
    pub quality: Option<Value>,
    #[serde(default)]
    pub level: Option<Value>,
    #[serde(default)]
    pub privilege: Option<Value>,
    #[serde(default)]
    pub status: Option<Value>,
    #[serde(default)]
    pub pay_type: Option<Value>,
    #[serde(default)]
    pub fail_process: Option<Value>,
    #[serde(default)]
    pub hash: Option<String>,
    #[serde(default)]
    pub info: Option<GoodInfo>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct GoodInfo {
    #[serde(default)]
    pub filesize: Option<Value>,
    #[serde(default)]
    pub extname: Option<String>,
    #[serde(default)]
    pub bitrate: Option<Value>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct UrlData {
    #[serde(default)]
    pub url: Option<Value>,
    #[serde(default, alias = "backupUrl")]
    pub backup_url: Option<Value>,
    #[serde(default, alias = "extName", alias = "extname")]
    pub ext: Option<String>,
    #[serde(default, alias = "bitRate")]
    pub bitrate: Option<Value>,
    #[serde(default, alias = "fileSize")]
    pub file_size: Option<Value>,
    #[serde(
        default,
        alias = "timeLength",
        alias = "time_length",
        alias = "timelength"
    )]
    pub time_length: Option<Value>,
    #[serde(default, alias = "freeTrail")]
    pub free_trail: Option<Value>,
    #[serde(default, alias = "freePart", alias = "free_part")]
    pub is_free_part: Option<Value>,
    #[serde(default)]
    pub fail_process: Option<Value>,
}
