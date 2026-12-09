//! 酷狗响应字段的容错提取。
//!
//! 酷狗不同端点、标准版与概念版之间字段大小写和层级并不统一。
//! 这里只做“取值”这一件事，业务映射仍留在各模块。

use super::dto::AuthorDto;
use music_core::{Artist, PlatformId};
use serde_json::Value;

const KUGOU: PlatformId = PlatformId::Kugou;
const HASH_KEYS: &[&str] = &[
    "hash",
    "Hash",
    "filehash",
    "FileHash",
    "file_hash",
    "audio_hash",
    "hash_128",
    "hash_320",
    "hash_flac",
    "hash_high",
];

/// 深度优先找第一条对象；只沿常见的包装键向下，避免误取无关对象。
pub fn first_object(value: &Value) -> Option<&serde_json::Map<String, Value>> {
    match value {
        Value::Object(map) => {
            for key in [
                "data", "info", "list", "lists", "items", "result", "song", "audio", "album",
                "author", "artist", "video", "mv",
            ] {
                if let Some(child) = map.get(key) {
                    if let Some(found) = first_object(child) {
                        return Some(found);
                    }
                }
            }
            Some(map)
        }
        Value::Array(items) => items.iter().find_map(first_object),
        _ => None,
    }
}

/// 深度优先收集对象数组。
pub fn objects(value: &Value) -> Vec<&serde_json::Map<String, Value>> {
    match value {
        Value::Array(items) => items.iter().filter_map(|item| item.as_object()).collect(),
        Value::Object(map) => {
            for key in [
                "lists",
                "list",
                "info",
                "items",
                "songs",
                "song_list",
                "songlist",
                "audios",
                "authors",
                "albums",
                "videos",
                "comments",
                "hot_comments",
                "data_list",
                "album_list",
                "data",
            ] {
                if let Some(child) = map.get(key) {
                    let mut found = objects(child);
                    if !found.is_empty() {
                        found.extend(
                            map.values()
                                .filter(|other| !std::ptr::eq(*other, child))
                                .flat_map(objects),
                        );
                        return found;
                    }
                }
            }
            vec![map]
        }
        _ => Vec::new(),
    }
}

/// 递归收集真正带 hash 的歌曲对象。
///
/// 私人 FM 等接口把歌曲藏在 `data[].rcmdlist[]`，榜单藏在
/// `data.songlist[]`；与 `objects` 不同，这里只返回可映射成 Track 的层级。
pub fn song_objects(value: &Value) -> Vec<&serde_json::Map<String, Value>> {
    let mut out = Vec::new();
    collect_song_objects(value, &mut out);
    out
}

fn collect_song_objects<'a>(value: &'a Value, out: &mut Vec<&'a serde_json::Map<String, Value>>) {
    match value {
        Value::Array(items) => {
            for item in items {
                collect_song_objects(item, out);
            }
        }
        Value::Object(map) => {
            if song_object_has_hash(map) {
                out.push(map);
            } else {
                for child in map.values() {
                    if child.is_array() || child.is_object() {
                        collect_song_objects(child, out);
                    }
                }
            }
        }
        _ => {}
    }
}

fn song_object_has_hash(map: &serde_json::Map<String, Value>) -> bool {
    let value = Value::Object(map.clone());
    text(&value, HASH_KEYS).is_some()
        || nested(&value, &["audio_info", "audioinfo"])
            .and_then(|audio| text(audio, HASH_KEYS))
            .is_some()
        || nested(&value, &["base"])
            .and_then(|base| text(base, HASH_KEYS))
            .is_some()
}

/// 电台条目可能藏在 `data.class_list[].fmlist[]`，按 `fmid` 字段递归收集。
pub fn radio_objects(value: &Value) -> Vec<&serde_json::Map<String, Value>> {
    let mut out = Vec::new();
    collect_radio_objects(value, &mut out);
    out
}

fn collect_radio_objects<'a>(value: &'a Value, out: &mut Vec<&'a serde_json::Map<String, Value>>) {
    match value {
        Value::Array(items) => {
            for item in items {
                collect_radio_objects(item, out);
            }
        }
        Value::Object(map) => {
            let is_radio = map.keys().any(|key| key.eq_ignore_ascii_case("fmid"));
            if is_radio {
                out.push(map);
            } else {
                for child in map.values() {
                    if child.is_array() || child.is_object() {
                        collect_radio_objects(child, out);
                    }
                }
            }
        }
        _ => {}
    }
}

/// 在对象中按大小写不敏感键名取文本；数字与布尔值也转成字符串。
pub fn text(value: &Value, keys: &[&str]) -> Option<String> {
    let map = value.as_object()?;
    keys.iter().find_map(|key| {
        map.iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .and_then(|(_, value)| scalar_text(value))
    })
}

/// 取整数；接受数字和数字字符串。
pub fn integer(value: &Value, keys: &[&str]) -> Option<i64> {
    let map = value.as_object()?;
    keys.iter().find_map(|key| {
        map.iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .and_then(|(_, value)| scalar_i64(value))
    })
}

/// 取布尔；`1/0`、`true/false` 都兼容。
pub fn boolean(value: &Value, keys: &[&str]) -> Option<bool> {
    let map = value.as_object()?;
    keys.iter().find_map(|key| {
        map.iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .and_then(|(_, value)| match value {
                Value::Bool(flag) => Some(*flag),
                Value::Number(number) => number.as_i64().map(|flag| flag != 0),
                Value::String(text) => match text.trim().to_ascii_lowercase().as_str() {
                    "1" | "true" | "yes" => Some(true),
                    "0" | "false" | "no" => Some(false),
                    _ => None,
                },
                _ => None,
            })
    })
}

/// 取时长（秒）。超过 10000 的数值按毫秒处理。
pub fn duration_secs(value: &Value, keys: &[&str]) -> Option<u32> {
    integer(value, keys).and_then(|raw| {
        if raw <= 0 {
            return None;
        }
        let secs = if raw > 10_000 { raw / 1000 } else { raw };
        (secs > 0).then_some(secs.min(u32::MAX as i64) as u32)
    })
}

/// 取时间戳（毫秒）。字符串支持 `YYYY-MM-DD` 与 `YYYY-MM-DD HH:MM:SS`。
pub fn timestamp_ms(value: &Value, keys: &[&str]) -> Option<u64> {
    let map = value.as_object()?;
    keys.iter().find_map(|key| {
        map.iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .and_then(|(_, value)| match value {
                Value::Number(number) => number.as_i64().and_then(normalize_epoch),
                Value::String(text) => normalize_epoch_text(text),
                _ => None,
            })
    })
}

/// 封面地址：支持 `{size}` 模板、协议相对地址和 `//` 前缀。
pub fn cover_url(value: &Value, keys: &[&str]) -> Option<String> {
    let map = value.as_object()?;
    for key in keys {
        let Some((_, value)) = map.iter().find(|(name, _)| name.eq_ignore_ascii_case(key)) else {
            continue;
        };
        let Some(raw) = scalar_text(value) else {
            continue;
        };
        let raw = raw.replace("{size}", "400");
        if let Some(rest) = raw.strip_prefix("//") {
            return Some(format!("https://{rest}"));
        }
        if raw.starts_with("http://") || raw.starts_with("https://") {
            return Some(raw);
        }
    }
    None
}

/// `authors` / `singer` / `singerinfo` 数组转统一歌手。
pub fn artists(value: &Value, keys: &[&str]) -> Vec<Artist> {
    let Some(map) = value.as_object() else {
        return Vec::new();
    };
    let Some(raw) = keys
        .iter()
        .find_map(|key| map.iter().find(|(name, _)| name.eq_ignore_ascii_case(key)))
        .map(|(_, value)| value)
    else {
        return Vec::new();
    };

    match raw {
        Value::Array(items) => items.iter().filter_map(author_from_value).collect(),
        Value::Object(_) => author_from_value(raw).into_iter().collect(),
        Value::String(names) => split_names(names),
        _ => Vec::new(),
    }
}

/// 作者对象既可能是 `{author_name: ...}`，也可能把字段包在 `base` 里。
fn author_from_value(value: &Value) -> Option<Artist> {
    let parse = |value: &Value| {
        let author = serde_json::from_value::<AuthorDto>(value.clone()).ok()?;
        let name = author.name?.trim().to_string();
        (!name.is_empty()).then(|| Artist::with_id(name, author_id(&author.id)))
    };
    parse(value).or_else(|| value.get("base").and_then(parse))
}

fn author_id(value: &Option<Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) => {
            let text = text.trim();
            (!text.is_empty()).then(|| text.to_string())
        }
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

/// 按大小写不敏感键名取直接子对象。
fn nested<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    let map = value.as_object()?;
    keys.iter().find_map(|key| {
        map.iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value)
            .filter(|value| value.is_object())
    })
}

/// 名称串按常见分隔符拆分。
pub fn split_names(value: &str) -> Vec<Artist> {
    value
        .split(['、', '&', ',', '，', ';', '；', '|', '/'])
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(Artist::new)
        .collect()
}

/// 字符串数组；也接受以逗号/分号分隔的单个字符串。
pub fn string_list(value: &Value, keys: &[&str]) -> Vec<String> {
    let map = value.as_object();
    let Some(map) = map else {
        return Vec::new();
    };
    let Some(raw) = keys
        .iter()
        .find_map(|key| map.iter().find(|(name, _)| name.eq_ignore_ascii_case(key)))
        .map(|(_, value)| value)
    else {
        return Vec::new();
    };

    match raw {
        Value::Array(items) => items.iter().filter_map(scalar_text).collect::<Vec<_>>(),
        Value::String(text) => text
            .split([',', ';', '|', '、'])
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(str::to_string)
            .collect(),
        Value::Object(_) => Vec::new(),
        _ => scalar_text(raw).into_iter().collect(),
    }
}

/// 输出安全曲目：没有 hash 的记录直接丢弃。
pub fn song_track(value: &Value) -> Option<music_core::Track> {
    let audio = nested(value, &["audio_info", "audioinfo"]);
    let base = nested(value, &["base"]);
    let album_info = nested(value, &["album_info", "albuminfo"]);

    let hash = text(value, HASH_KEYS)
        .or_else(|| audio.and_then(|audio| text(audio, HASH_KEYS)))
        .or_else(|| base.and_then(|base| text(base, HASH_KEYS)))?
        .trim()
        .to_ascii_lowercase();
    if hash.is_empty() {
        return None;
    }

    let mut artists = {
        let primary = artists(value, &["authors", "singer", "singers", "singerinfo"]);
        if !primary.is_empty() {
            primary
        } else {
            text(
                value,
                &["singername", "SingerName", "author_name", "AuthorName"],
            )
            .map(|names| split_names(&names))
            .unwrap_or_default()
        }
    };
    let title_keys = [
        "songname",
        "SongName",
        "name",
        "audio_name",
        "filename",
        "FileName",
        "title",
    ];
    let mut title = text(value, &title_keys)
        .or_else(|| base.and_then(|base| text(base, &title_keys)))
        .or_else(|| audio.and_then(|audio| text(audio, &title_keys)))
        .unwrap_or_else(|| "未知歌曲".into());
    if let Some((prefix, rest)) = title.split_once(" - ") {
        if artists.is_empty() && !rest.trim().is_empty() {
            artists = split_names(prefix);
            title = rest.trim().to_string();
        } else if artists
            .iter()
            .any(|artist| prefix.trim().contains(artist.name.as_str()))
            && !rest.trim().is_empty()
        {
            title = rest.trim().to_string();
        }
    }

    Some(music_core::Track {
        source: KUGOU,
        source_id: hash,
        title,
        artists,
        album: text(value, &["album_name", "AlbumName", "albumname", "album"])
            .or_else(|| base.and_then(|base| text(base, &["album_name", "albumname"])))
            .or_else(|| album_info.and_then(|album| text(album, &["album_name", "name"])))
            .or_else(|| {
                value
                    .get("albuminfo")
                    .and_then(|album| text(album, &["name", "album_name"]))
            }),
        album_id: text(value, &["album_id", "AlbumID", "albumid"])
            .or_else(|| album_info.and_then(|album| text(album, &["album_id", "AlbumID", "id"]))),
        duration_secs: duration_secs(
            value,
            &[
                "audiotime",
                "audio_time",
                "duration",
                "Duration",
                "timelen",
                "time_length",
                "TimeLength",
                "time",
            ],
        )
        .or_else(|| {
            audio.and_then(|audio| {
                duration_secs(
                    audio,
                    &[
                        "duration",
                        "Duration",
                        "duration_128",
                        "duration_320",
                        "duration_flac",
                        "timelen",
                        "timelength",
                        "time_length",
                    ],
                )
            })
        })
        .or_else(|| base.and_then(|base| duration_secs(base, &["duration", "timelen"])))
        .unwrap_or(0),
        cover_url: cover_url(
            value,
            &[
                "sizable_cover",
                "cover",
                "album_img",
                "img",
                "image",
                "cover_url",
            ],
        )
        .or_else(|| {
            value
                .get("trans_param")
                .and_then(|param| cover_url(param, &["union_cover", "cover"]))
        })
        .or_else(|| {
            album_info
                .and_then(|album| cover_url(album, &["cover", "sizable_cover", "img", "image"]))
        })
        .or_else(|| {
            value
                .get("albuminfo")
                .and_then(|album| cover_url(album, &["cover", "img", "image"]))
        }),
        credits: Default::default(),
    })
}

pub(crate) fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => {
            let text = text.trim();
            (!text.is_empty()).then(|| text.to_string())
        }
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn scalar_i64(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn normalize_epoch(value: i64) -> Option<u64> {
    if value <= 0 {
        return None;
    }
    let millis = if value < 10_000_000_000 {
        value.saturating_mul(1000)
    } else {
        value
    };
    Some(millis as u64)
}

fn normalize_epoch_text(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(number) = text.parse::<i64>() {
        return normalize_epoch(number);
    }

    let date = text.split_whitespace().next()?;
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if !(1970..=2200).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let seconds = days.saturating_mul(86_400);
    Some((seconds as u64).saturating_mul(1000))
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn extracts_case_insensitive_fields() {
        let value =
            json!({"SongName": "晴天", "Duration": "269", "sizable_cover": "//x/{size}.jpg"});
        assert_eq!(text(&value, &["songname"]).as_deref(), Some("晴天"));
        assert_eq!(duration_secs(&value, &["duration"]), Some(269));
        assert_eq!(
            cover_url(&value, &["sizable_cover"]).as_deref(),
            Some("https://x/400.jpg")
        );
    }

    #[test]
    fn maps_nested_album_artist_objects() {
        let value = json!({
            "authors": [{"AuthorName": "周杰伦"}, {"AuthorName": "方文山"}],
            "albuminfo": {"name": "叶惠美", "cover": "https://x/a.jpg"}
        });
        assert_eq!(artists(&value, &["authors"]).len(), 2);
        let track = song_track(&json!({"hash": "A1", "name": "晴天", "album": "叶惠美"})).unwrap();
        assert_eq!(track.source_id, "a1");
    }

    #[test]
    fn extracts_album_audio_lite_shape() {
        let track = song_track(&json!({
            "base": {
                "audio_name": "以父之名",
                "author_name": "周杰伦",
                "album_id": 966846,
                "audio_id": 317031,
                "album_audio_id": 32100648
            },
            "audio_info": {
                "hash": "DBC4A2E1F009A7CE2B3D4E5F6A7B8C9D",
                "bitrate": 128,
                "duration": 342047
            },
            "album_info": {
                "album_name": "叶惠美",
                "cover": "https://img.example/yehuimei.jpg"
            },
            "authors": [{ "author_name": "周杰伦", "author_id": 3520 }]
        }))
        .unwrap();
        assert_eq!(track.source_id, "dbc4a2e1f009a7ce2b3d4e5f6a7b8c9d");
        assert_eq!(track.title, "以父之名");
        assert_eq!(track.artists[0].name, "周杰伦");
        assert_eq!(track.album.as_deref(), Some("叶惠美"));
        assert_eq!(track.duration_secs, 342);
        assert_eq!(
            track.cover_url.as_deref(),
            Some("https://img.example/yehuimei.jpg")
        );
    }

    #[test]
    fn extracts_nested_author_and_ms_duration() {
        let track = song_track(&json!({
            "audio_name": "夜曲",
            "audio_info": { "hash": "B2", "timelength": 226000 },
            "album_info": { "album_name": "十一月的萧邦" },
            "authors": [{ "base": { "author_name": "周杰伦", "author_id": 3520 } }]
        }))
        .unwrap();
        assert_eq!(track.artists[0].name, "周杰伦");
        assert_eq!(track.duration_secs, 226);
        assert_eq!(track.album.as_deref(), Some("十一月的萧邦"));
    }

    #[test]
    fn cover_url_skips_relative_filename() {
        let value = json!({
            "pic": "20200620174316264397.jpg",
            "cover": "http://imge.kugou.com/mvpic/cb/99/cover.jpg"
        });
        assert_eq!(
            cover_url(&value, &["pic", "cover"]).as_deref(),
            Some("http://imge.kugou.com/mvpic/cb/99/cover.jpg")
        );
    }

    #[test]
    fn extracts_rank_audio_128_hash() {
        let track = song_track(&json!({
            "songname": "晴天",
            "author_name": "周杰伦",
            "audio_info": {
                "hash_128": "B3A52A7A958BF0AED0EBFBA2E9A818B7",
                "hash_320": "1B56126A8A03924F1DD066259C095CBC",
                "duration_128": 269000
            },
            "album_info": { "album_name": "叶惠美" },
            "authors": [{ "author_name": "周杰伦" }]
        }))
        .unwrap();
        assert_eq!(track.source_id, "b3a52a7a958bf0aed0ebfba2e9a818b7");
        assert_eq!(track.title, "晴天");
        assert_eq!(track.duration_secs, 269);
        assert_eq!(track.album.as_deref(), Some("叶惠美"));
    }
}
