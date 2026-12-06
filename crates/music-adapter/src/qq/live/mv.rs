//! QQ MV 详情与播放直链。
//!
//! 详情走 `video.VideoDataServer/get_video_info_batch`，播放档位走
//! `gosrf.Stream.MvUrlProxy/GetMvUrls`。`GetMvUrls` 的 `url[]` 通常是 CDN
//! 基址，不能直接播放；优先使用同一档位的 `freeflow_url[]` 完整地址。
//!
//! 清晰度按 `mp4[].filetype` 映射：10/20/30/40/50/60 -> 360/480/720/1080/1440/2160。
//! 请求档位没有对应档位时回退到不高于它的最高档；连最低档都没有时回退最高档。

use super::client::{comm, QqClient, REFERER};
use super::dto::code_i64;
use super::map::clean_text;
use crate::qq::ID;
use music_core::{Artist, MvDetail, MvItem, MvPlayUrl, MvQuality, PlatformError};
use serde_json::{json, Value};

pub const DETAIL_MODULE: &str = "video.VideoDataServer";
pub const DETAIL_METHOD: &str = "get_video_info_batch";
pub const URL_MODULE: &str = "gosrf.Stream.MvUrlProxy";
pub const URL_METHOD: &str = "GetMvUrls";

const DETAIL_FIELDS: &[&str] = &[
    "vid",
    "type",
    "sid",
    "cover_pic",
    "duration",
    "singers",
    "video_switch",
    "msg",
    "name",
    "desc",
    "playcnt",
    "pubdate",
    "isfav",
    "gmid",
];

/// 详情需要同时取元数据和可播档位；元数据与取流响应分开处理。
pub async fn detail(client: &QqClient, mv_id: &str) -> Result<MvDetail, PlatformError> {
    let mv_id = ensure_id(mv_id)?;
    let item = fetch_detail_item(client, mv_id).await?;
    let qualities = match fetch_streams(client, mv_id).await {
        Ok(streams) => qualities(&streams),
        Err(PlatformError::Unauthorized { .. } | PlatformError::Unavailable { .. }) => Vec::new(),
        Err(error) => return Err(error),
    };
    Ok(detail_from_value(mv_id, &item, qualities))
}

/// 取 MV 直链。`br=0` 表示最高可用清晰度。
pub async fn play_url(
    client: &QqClient,
    mv_id: &str,
    requested_br: u32,
) -> Result<MvPlayUrl, PlatformError> {
    let mv_id = ensure_id(mv_id)?;
    let streams = fetch_streams(client, mv_id).await?;
    let selected = select_stream(&streams, requested_br).ok_or_else(|| {
        let logged_in = client.config().auth.is_logged_in();
        if logged_in {
            PlatformError::unavailable(
                ID,
                "QQ MV 未返回可用播放档位（可能无版权、需要会员或清晰度受限）",
            )
        } else {
            PlatformError::Unauthorized { platform: ID }
        }
    })?;

    Ok(MvPlayUrl {
        url: selected.url.clone(),
        br: selected.br,
        size: selected.size,
        expires_in: selected.expires_in,
        referer: Some(REFERER.to_string()),
        user_agent: Some(client.config().user_agent.clone()),
    })
}

fn ensure_id(mv_id: &str) -> Result<&str, PlatformError> {
    let mv_id = mv_id.trim();
    if mv_id.is_empty() {
        Err(PlatformError::bad_response(ID, "MV id 不能为空"))
    } else {
        Ok(mv_id)
    }
}

async fn fetch_detail_item(client: &QqClient, mv_id: &str) -> Result<Value, PlatformError> {
    let body = json!({
        "comm": comm(&client.config().auth),
        "mvinfo": {
            "module": DETAIL_MODULE,
            "method": DETAIL_METHOD,
            "param": {
                "vidlist": [mv_id],
                "required": DETAIL_FIELDS
            }
        }
    });
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["mvinfo", "req_0", "req"])?;
    let data = block
        .get("data")
        .and_then(Value::as_object)
        .ok_or_else(|| PlatformError::bad_response(ID, "MV 详情响应缺少 data"))?;
    data.get(mv_id)
        .filter(|item| item.is_object())
        .cloned()
        .ok_or_else(|| PlatformError::bad_response(ID, format!("MV {mv_id} 不存在或缺少详情")))
}

async fn fetch_streams(client: &QqClient, mv_id: &str) -> Result<Vec<Stream>, PlatformError> {
    let body = json!({
        "comm": comm(&client.config().auth),
        "getMvUrl": {
            "module": URL_MODULE,
            "method": URL_METHOD,
            "param": {
                "vids": [mv_id],
                "request_typet": 10001,
                "addrtype": 3,
                "format": 264
            }
        }
    });
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["getMvUrl", "mvurl", "req_0", "req"])?;
    let data = block
        .get("data")
        .and_then(Value::as_object)
        .ok_or_else(|| PlatformError::bad_response(ID, "MV 播放响应缺少 data"))?;
    let item = data
        .get(mv_id)
        .filter(|item| item.is_object())
        .ok_or_else(|| {
            PlatformError::bad_response(ID, format!("MV {mv_id} 的播放响应缺少 data 条目"))
        })?;
    let mp4 = item
        .get("mp4")
        .and_then(Value::as_array)
        .ok_or_else(|| PlatformError::bad_response(ID, "MV 播放响应缺少 mp4 档位"))?;

    Ok(mp4.iter().filter_map(stream_from_value).collect())
}

#[derive(Debug, Clone)]
struct Stream {
    url: String,
    br: u32,
    size: Option<u64>,
    expires_in: Option<u64>,
}

fn stream_from_value(value: &Value) -> Option<Stream> {
    if code_i64(value, "code")? != 0 {
        return None;
    }
    let br = quality_for_filetype(code_i64(value, "filetype")?)?;
    let url = media_url(value)?;
    let size = positive_u64(value, "fileSize").or_else(|| positive_u64(value, "filesize"));
    let expires_in = positive_u64(value, "expire");

    Some(Stream {
        url,
        br,
        size,
        expires_in,
    })
}

fn quality_for_filetype(filetype: i64) -> Option<u32> {
    match filetype {
        10 => Some(360),
        20 => Some(480),
        30 => Some(720),
        40 => Some(1080),
        50 => Some(1440),
        60 => Some(2160),
        _ => None,
    }
}

fn media_url(value: &Value) -> Option<String> {
    let freeflow = candidate_urls(value.get("freeflow_url"));
    if let Some(url) = freeflow.iter().find(|url| is_file_url(url)) {
        return Some(normalize_url(url));
    }
    if let Some(url) = freeflow.iter().find(|url| is_absolute_url(url)) {
        return Some(normalize_url(url));
    }
    for key in ["comm_url", "url"] {
        for url in candidate_urls(value.get(key)) {
            if is_file_url(&url) {
                return Some(normalize_url(&url));
            }
        }
    }
    None
}

fn candidate_urls(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::String(url)) => vec![url.trim().to_string()]
            .into_iter()
            .filter(|url| !url.is_empty())
            .collect(),
        Some(Value::Array(urls)) => urls
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

fn is_absolute_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// `url[]` 可能只是 `https://host/` 基址；只有带文件路径或 `fname` 才能当直链。
fn is_file_url(url: &str) -> bool {
    if !is_absolute_url(url) {
        return false;
    }
    let rest = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let Some((_, after_host)) = rest.split_once('/') else {
        return false;
    };
    let path = after_host
        .split(['?', '#'])
        .next()
        .unwrap_or(after_host)
        .trim_matches('/');
    let has_extension = path
        .rsplit_once('.')
        .is_some_and(|(_, extension)| !extension.contains('/'));
    let has_fname = url
        .split_once('?')
        .is_some_and(|(_, query)| query.contains("fname="));
    has_extension || has_fname
}

fn normalize_url(url: &str) -> String {
    let url = url.trim();
    if let Some(rest) = url.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        url.to_string()
    }
}

fn select_stream(streams: &[Stream], requested_br: u32) -> Option<&Stream> {
    let selected = if requested_br == 0 {
        streams.iter().max_by_key(|stream| stream.br)
    } else {
        streams
            .iter()
            .filter(|stream| stream.br <= requested_br)
            .max_by_key(|stream| stream.br)
            .or_else(|| streams.iter().max_by_key(|stream| stream.br))
    };
    selected
}

fn qualities(streams: &[Stream]) -> Vec<MvQuality> {
    let mut by_br = streams.to_vec();
    by_br.sort_by_key(|stream| stream.br);
    by_br.dedup_by_key(|stream| stream.br);
    by_br
        .into_iter()
        .map(|stream| MvQuality {
            br: stream.br,
            size: stream.size,
        })
        .collect()
}

fn detail_from_value(mv_id: &str, item: &Value, qualities: Vec<MvQuality>) -> MvDetail {
    let title = text_field(item, &["name", "title", "mvname"])
        .map(|title| clean_text(&title))
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| "未知 MV".into());
    let artists = mv_artists(item);
    let duration_secs = code_i64(item, "duration")
        .filter(|duration| *duration > 0)
        .and_then(|duration| u32::try_from(duration).ok())
        .unwrap_or(0);

    MvDetail {
        mv: MvItem {
            source: ID,
            mv_id: mv_id.to_string(),
            title,
            artists,
            cover_url: text_field(item, &["cover_pic", "cover", "pic"])
                .map(|url| normalize_url(&url)),
            duration_secs,
        },
        description: text_field(item, &["desc", "description"])
            .map(|desc| clean_text(&desc))
            .filter(|desc| !desc.is_empty()),
        publish_date: item.get("pubdate").and_then(date_from_value),
        play_count: positive_u64(item, "playcnt").or_else(|| positive_u64(item, "play_count")),
        subscribed_count: None,
        share_count: None,
        comment_count: None,
        qualities,
    }
}

fn text_field(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    })
}

fn mv_artists(value: &Value) -> Vec<Artist> {
    let names: Vec<String> = ["singers", "singer"]
        .iter()
        .find_map(|key| {
            value
                .get(*key)
                .and_then(Value::as_array)
                .filter(|singers| !singers.is_empty())
        })
        .map(|singers| {
            singers
                .iter()
                .filter_map(|singer| {
                    singer
                        .get("name")
                        .and_then(Value::as_str)
                        .or_else(|| singer.get("title").and_then(Value::as_str))
                })
                .map(clean_text)
                .filter(|name| !name.is_empty())
                .fold(Vec::new(), |mut names, name| {
                    if !names.iter().any(|existing: &String| existing == &name) {
                        names.push(name);
                    }
                    names
                })
        })
        .unwrap_or_default();

    if names.is_empty() {
        if let Some(name) = text_field(value, &["singername", "singer_name", "singerName"]) {
            return vec![Artist::new(clean_text(&name))];
        }
        vec![Artist::new("未知歌手")]
    } else {
        names.into_iter().map(Artist::new).collect()
    }
}

fn positive_u64(value: &Value, key: &str) -> Option<u64> {
    code_i64(value, key)
        .filter(|number| *number > 0)
        .and_then(|number| u64::try_from(number).ok())
}

/// `pubdate` 实测是 Unix 秒；按北京时间取日期。
fn date_from_value(value: &Value) -> Option<String> {
    let timestamp = match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => {
            let text = text.trim();
            if let Some(date) = text.get(..10).filter(|date| is_date_like(date)) {
                return Some(date.to_string());
            }
            text.parse::<i64>().ok()
        }
        _ => None,
    }?;
    (timestamp > 0).then(|| format_unix_date_beijing(timestamp))
}

fn is_date_like(value: &str) -> bool {
    value.len() == 10
        && value.as_bytes()[4] == b'-'
        && value.as_bytes()[7] == b'-'
        && value
            .bytes()
            .enumerate()
            .all(|(index, byte)| matches!(index, 4 | 7) || byte.is_ascii_digit())
}

fn format_unix_date(timestamp: i64) -> String {
    let days = timestamp.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Unix 秒换算北京时间日期（UTC+8）。
///
/// 跨日边界以 +8 小时后的 UTC 日期计算；不使用本地时区，避免 CI 环境差异。
fn format_unix_date_beijing(timestamp: i64) -> String {
    let utc_plus_eight = timestamp.saturating_add(8 * 60 * 60);
    format_unix_date(utc_plus_eight)
}

/// Howard Hinnant 的 civil_from_days：1970-01-01 起的 UTC 天数 -> 年月日。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    (year, month as u32, day as u32)
}

#[cfg(test)]
mod date_tests {
    use super::{format_unix_date_beijing, is_date_like};

    #[test]
    fn qq_pubdate_uses_beijing_date() {
        assert_eq!(format_unix_date_beijing(1_568_563_200), "2019-09-16");
        assert_eq!(format_unix_date_beijing(1_568_556_000), "2019-09-15");
        assert_eq!(format_unix_date_beijing(1_568_548_800), "2019-09-15");
    }

    #[test]
    fn detects_iso_date_strings() {
        assert!(is_date_like("2019-09-16"));
        assert!(!is_date_like("2019/09/16"));
        assert!(!is_date_like("2019-9-16"));
    }
}
