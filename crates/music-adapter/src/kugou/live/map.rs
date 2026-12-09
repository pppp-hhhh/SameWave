//! 酷狗社区 DTO -> 统一领域模型。

use super::client::now_secs;
use super::config::Edition;
use super::dto::{
    AlbumRecord, ArtistRecord, AuthorDto, LyricRecord, MvRecord, PlaylistRecord, PrivilegeData,
    SongRecord, UrlData,
};
use music_core::{
    Album, Artist, ArtistItem, Availability, LyricHit, MvItem, Playlist, Quality, Track,
};
use serde_json::Value;

const KUGOU: music_core::PlatformId = music_core::PlatformId::Kugou;

pub fn track_from_song(record: SongRecord) -> Track {
    let artists = artists_from(
        record.singername.as_deref(),
        record.author_name.as_deref(),
        parse_authors(record.authors.as_ref()),
        parse_authors(record.singerinfo.as_ref()),
    );
    let title = title_from(&record, &artists);
    let duration_secs = duration_secs_from(record.duration, record.timelen, record.time_length);
    let album =
        clean(record.album_name).or_else(|| object_text(record.albuminfo.as_ref(), &["name"]));
    let album_id = value_text(&record.album_id);
    let cover_url = cover_url(
        record.sizable_cover.as_deref(),
        record.album_img.as_deref().or(record.cover.as_deref()),
        record.trans_param.as_ref(),
    );

    Track {
        source: KUGOU,
        source_id: record.hash.unwrap_or_default().trim().to_lowercase(),
        title,
        artists,
        album,
        album_id,
        duration_secs,
        cover_url,
        credits: Default::default(),
    }
}

pub fn album_from_record(record: AlbumRecord) -> Album {
    let artists = artists_from(
        record.singername.as_deref(),
        record.author_name.as_deref(),
        parse_authors(record.authors.as_ref()),
        Vec::new(),
    );

    Album {
        source: KUGOU,
        album_id: value_text(&record.album_id).unwrap_or_default(),
        title: clean(record.album_name).unwrap_or_else(|| "未知专辑".into()),
        artists,
        cover_url: cover_url(
            record.sizable_cover.as_deref(),
            record.cover.as_deref(),
            None,
        ),
        song_count: record
            .songcount
            .as_ref()
            .and_then(value_i64)
            .and_then(|value| u32::try_from(value).ok()),
    }
}

pub fn artist_from_record(record: ArtistRecord) -> ArtistItem {
    ArtistItem {
        source: KUGOU,
        artist_id: value_text(&record.author_id).unwrap_or_default(),
        name: clean(record.author_name).unwrap_or_else(|| "未知歌手".into()),
        cover_url: cover_url(record.imgurl.as_deref(), None, None),
    }
}

pub fn playlist_from_record(record: PlaylistRecord) -> Playlist {
    Playlist {
        source: KUGOU,
        playlist_id: value_text(&record.special_id).unwrap_or_default(),
        title: clean(record.special_name).unwrap_or_else(|| "未知歌单".into()),
        creator: clean(record.nickname),
        cover_url: cover_url(record.image.as_deref(), None, None),
        track_count: record
            .songcount
            .as_ref()
            .and_then(value_i64)
            .and_then(|value| u32::try_from(value).ok()),
    }
}

pub fn mv_from_record(record: MvRecord) -> MvItem {
    let artists = artists_from(
        record.singername.as_deref(),
        None,
        parse_authors(record.authors.as_ref()),
        Vec::new(),
    );

    MvItem {
        source: KUGOU,
        mv_id: value_text(&record.mv_id).unwrap_or_default(),
        title: clean(record.title).unwrap_or_else(|| "未知 MV".into()),
        artists,
        cover_url: cover_url(record.image.as_deref(), None, None),
        duration_secs: duration_secs_from(record.duration, record.time_length, None),
    }
}

pub fn lyric_from_record(record: LyricRecord) -> LyricHit {
    LyricHit {
        source: KUGOU,
        song_id: record.hash.unwrap_or_default().trim().to_lowercase(),
        title: clean(record.songname).unwrap_or_else(|| "未知歌曲".into()),
        artists: artists_from(
            record.singername.as_deref(),
            None,
            parse_authors(record.authors.as_ref()),
            Vec::new(),
        ),
        snippet: None,
    }
}

/// 权益查询结果 -> 可用性。
///
/// 社区接口对每个音质返回一条 `relate_goods`：
/// `status=1` 可播、`privilege=0` 免费；`privilege!=0` 表示需要会员/付费。
/// 概念版对标准音质有单独的免费听策略，因此 `Edition::Lite` 下
/// 128k 的付费条目仍按可播处理。
pub const NEEDS_ACCOUNT_HINT: &str = "该歌曲需要会员/付费；若账号已是 VIP，可能是设备验证未通过";

pub fn availability_from_privileges(records: &[PrivilegeData], edition: Edition) -> Availability {
    let goods = records
        .iter()
        .flat_map(|record| record.relate_goods.iter())
        .collect::<Vec<_>>();

    if goods.is_empty() {
        return Availability::Unavailable {
            reason: "权益接口未返回可播放音质".into(),
        };
    }

    let mut has_free = false;
    let mut has_vip = false;
    let mut has_lite_free = false;
    let mut fail_reason = None;

    for good in goods {
        let status = good.status.as_ref().and_then(value_i64).unwrap_or(0);
        let privilege = good.privilege.as_ref().and_then(value_i64).unwrap_or(1);
        let pay_type = good.pay_type.as_ref().and_then(value_i64).unwrap_or(0);

        if status == 0 {
            if privilege > 0 && pay_type > 0 {
                has_vip = true;
            } else if let Some(reason) = fail_reason_text(good.fail_process.as_ref()) {
                fail_reason.get_or_insert(reason);
            }
            continue;
        }

        if privilege == 0 {
            has_free = true;
            continue;
        }

        has_vip = true;
        if edition == Edition::Lite && quality_text(good.quality.as_ref()).as_deref() == Some("128")
        {
            has_lite_free = true;
        }
    }

    if has_free || has_lite_free {
        return Availability::Playable;
    }
    if has_vip {
        return Availability::NeedsAccount {
            hint: NEEDS_ACCOUNT_HINT.into(),
        };
    }

    Availability::Unavailable {
        reason: fail_reason.unwrap_or_else(|| "当前账号不可播放（无版权或权限不足）".into()),
    }
}

/// 取流结果 -> 可用性。用于探测试听片段。
pub fn availability_from_url(data: &UrlData, track_duration_secs: u32) -> Availability {
    if first_url(data).is_none() {
        return Availability::Unavailable {
            reason: "取流接口未返回播放地址".into(),
        };
    }

    if preview_flag(data) {
        return Availability::Preview {
            seconds: preview_seconds(data).unwrap_or(30),
        };
    }

    if let Some(seconds) = data
        .time_length
        .as_ref()
        .and_then(value_i64)
        .and_then(normalized_duration)
    {
        if track_duration_secs > 0 && seconds.saturating_add(2) < track_duration_secs {
            return Availability::Preview { seconds };
        }
    }

    Availability::Playable
}

pub fn first_url(data: &UrlData) -> Option<String> {
    let mut candidates = Vec::new();
    push_urls(&mut candidates, data.url.as_ref());
    push_urls(&mut candidates, data.backup_url.as_ref());
    candidates
        .into_iter()
        .find(|url| url.starts_with("http://") || url.starts_with("https://"))
}

pub fn url_expires_in(url: &str) -> Option<u64> {
    let query = url.split_once('?')?.1;
    let expires = query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        if key.eq_ignore_ascii_case("expires") {
            value.parse::<i64>().ok()
        } else {
            None
        }
    })?;
    let remaining = expires.saturating_sub(now_secs());
    (remaining > 0).then_some(remaining as u64)
}

fn push_urls(out: &mut Vec<String>, value: Option<&Value>) {
    match value {
        Some(Value::String(url)) => {
            let url = url.trim();
            if !url.is_empty() {
                out.push(url.to_string());
            }
        }
        Some(Value::Array(items)) => {
            for item in items {
                if let Some(url) = item.as_str() {
                    let url = url.trim();
                    if !url.is_empty() {
                        out.push(url.to_string());
                    }
                }
            }
        }
        _ => {}
    }
}

fn preview_flag(data: &UrlData) -> bool {
    flag_is_active(data.free_trail.as_ref()) || flag_is_active(data.is_free_part.as_ref())
}

fn preview_seconds(data: &UrlData) -> Option<u32> {
    if let Some(seconds) = data
        .time_length
        .as_ref()
        .and_then(value_i64)
        .and_then(normalized_duration)
    {
        if (1..=600).contains(&seconds) {
            return Some(seconds);
        }
    }
    None
}

/// 从取流响应推断实际音质。
///
/// 社区 `/v5/url` 返回的 `ext`/`bitrate` 不能可靠区分 16bit 与 24bit
/// FLAC，因此 FLAC 统一回传 `Flac`，不声称收到的是 24bit；MP3 按码率
/// 区分 128k 与 320k。无法判断时返回 `None`，由调用方保留请求档位。
pub fn actual_quality(data: &UrlData) -> Option<Quality> {
    let ext = data
        .ext
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase);
    let bitrate = data
        .bitrate
        .as_ref()
        .and_then(value_i64)
        .map(normalize_bitrate);

    match ext.as_deref() {
        Some("mp3" | "m4a" | "aac" | "ogg") => match bitrate {
            Some(value) if value >= 256_000 => Some(Quality::High320),
            Some(value) if value > 0 => Some(Quality::Low128),
            _ => None,
        },
        Some("flac" | "ape" | "wav") => Some(Quality::Flac),
        Some("hires" | "hi-res") => Some(Quality::HiRes),
        Some("viper_atmos" | "viperatmos" | "atmos") => Some(Quality::ViperAtmos),
        Some("viper_clear" | "viperclear" | "clear") => Some(Quality::ViperClear),
        Some("viper_tape" | "vipertape" | "tape") => Some(Quality::ViperTape),
        Some("dsd" | "super" | "sacd") => Some(Quality::Dsd),
        _ => match bitrate {
            Some(value) if value >= 900_000 => Some(Quality::Flac),
            Some(value) if value >= 256_000 => Some(Quality::High320),
            Some(value) if value > 0 => Some(Quality::Low128),
            _ => None,
        },
    }
}

fn flag_is_active(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_i64().is_some_and(|value| value != 0),
        Some(Value::String(text)) => {
            let text = text.trim();
            !text.is_empty() && text != "0" && !text.eq_ignore_ascii_case("false")
        }
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
        _ => false,
    }
}

/// 公开移动端返回 `bitRate=128/320`，社区网关返回 `128000/320000`。
fn normalize_bitrate(value: i64) -> i64 {
    if (1..10_000).contains(&value) {
        value * 1000
    } else {
        value
    }
}

fn fail_reason_text(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text.clone()),
        Some(Value::Number(number)) => Some(format!("服务端失败码 {number}")),
        Some(Value::Array(items)) if !items.is_empty() => {
            Some(format!("服务端失败码 {}", items.len()))
        }
        _ => None,
    }
}

fn quality_text(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) => Some(text.trim().to_ascii_lowercase()),
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

fn artists_from(
    singername: Option<&str>,
    author_name: Option<&str>,
    authors: Vec<AuthorDto>,
    singerinfo: Vec<AuthorDto>,
) -> Vec<Artist> {
    let names = |items: Vec<AuthorDto>| {
        items
            .into_iter()
            .filter_map(|artist| {
                let name = clean(artist.name)?;
                let artist_id = value_text(&artist.id);
                Some(Artist::with_id(name, artist_id))
            })
            .collect::<Vec<_>>()
    };

    let primary = names(authors);
    if !primary.is_empty() {
        return primary;
    }
    let fallback = names(singerinfo);
    if !fallback.is_empty() {
        return fallback;
    }

    split_names(singername)
        .or_else(|| split_names(author_name))
        .unwrap_or_default()
}

fn split_names(value: Option<&str>) -> Option<Vec<Artist>> {
    let value = clean(value.map(str::to_string))?;
    let artists = value
        .split(['、', '&', ',', '，', ';', '；'])
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(Artist::new)
        .collect::<Vec<_>>();
    (!artists.is_empty()).then_some(artists)
}

fn parse_authors(value: Option<&Value>) -> Vec<AuthorDto> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| serde_json::from_value(item.clone()).ok())
            .collect(),
        Some(Value::Object(_)) => serde_json::from_value(value.cloned().unwrap_or_default())
            .ok()
            .into_iter()
            .collect(),
        Some(Value::String(name)) => split_names(Some(name))
            .unwrap_or_default()
            .into_iter()
            .map(|artist| AuthorDto {
                id: None,
                name: Some(artist.name),
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn title_from(record: &SongRecord, artists: &[Artist]) -> String {
    if let Some(title) = clean(record.songname.clone())
        .or_else(|| clean(record.name.clone()))
        .or_else(|| clean(record.audio_name.clone()))
    {
        return strip_artist_prefix(&title, artists);
    }

    let filename = clean(record.filename.clone()).unwrap_or_else(|| "未知歌曲".into());
    strip_artist_prefix(&filename, artists)
}

/// 公开歌单接口把歌名写成“歌手 - 歌名”；只有前缀确实命中歌手时才截断，
/// 避免误伤本身带 ` - ` 的标题。
fn strip_artist_prefix(title: &str, artists: &[Artist]) -> String {
    if let Some((prefix, rest)) = title.split_once(" - ") {
        let prefix = prefix.trim();
        if artists
            .iter()
            .any(|artist| prefix.contains(artist.name.as_str()))
        {
            let rest = rest.trim();
            if !rest.is_empty() {
                return rest.to_string();
            }
        }
    }
    title.to_string()
}

fn duration_secs_from(
    duration: Option<Value>,
    timelen: Option<Value>,
    time_length: Option<Value>,
) -> u32 {
    duration
        .as_ref()
        .and_then(value_i64)
        .and_then(normalized_duration)
        .or_else(|| {
            timelen
                .as_ref()
                .and_then(value_i64)
                .and_then(normalized_duration)
        })
        .or_else(|| {
            time_length
                .as_ref()
                .and_then(value_i64)
                .and_then(normalized_duration)
        })
        .unwrap_or(0)
}

/// 酷狗不同端点给秒或毫秒；超过 2.7 小时的数值按毫秒处理。
fn normalized_duration(value: i64) -> Option<u32> {
    if value <= 0 {
        return None;
    }
    let secs = if value > 10_000 { value / 1000 } else { value };
    (secs > 0).then_some(secs.min(u32::MAX as i64) as u32)
}

fn value_i64(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn cover_url(
    sizable: Option<&str>,
    album_img: Option<&str>,
    trans_param: Option<&Value>,
) -> Option<String> {
    let raw = sizable
        .filter(|value| !value.trim().is_empty())
        .or_else(|| album_img.filter(|value| !value.trim().is_empty()))
        .or_else(|| {
            trans_param
                .and_then(|value| value.get("union_cover"))
                .and_then(Value::as_str)
                .filter(|value| !value.trim().is_empty())
        })?;

    let raw = raw.replace("{size}", "400");
    if let Some(rest) = raw.strip_prefix("//") {
        Some(format!("https://{rest}"))
    } else {
        Some(raw)
    }
}

fn object_text(value: Option<&Value>, keys: &[&str]) -> Option<String> {
    let value = value?;
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    })
}

fn value_text(value: &Option<Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) => clean(Some(text.clone())),
        Some(Value::Number(number)) => Some(number.to_string()),
        Some(Value::Bool(flag)) => Some(flag.to_string()),
        _ => None,
    }
}

fn clean(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_song_fields_and_strips_artist_prefix() {
        let record: SongRecord = serde_json::from_value(json!({
            "FileHash": "A1B2C3",
            "FileName": "周杰伦 - 晴天",
            "singername": "周杰伦",
            "album_name": "叶惠美",
            "duration": 269,
            "sizable_cover": "https://example.invalid/{size}.jpg"
        }))
        .unwrap();

        let track = track_from_song(record);
        assert_eq!(track.source_id, "a1b2c3");
        assert_eq!(track.title, "晴天");
        assert_eq!(track.artists[0].name, "周杰伦");
        assert_eq!(track.duration_secs, 269);
        assert_eq!(
            track.cover_url.as_deref(),
            Some("https://example.invalid/400.jpg")
        );
    }

    #[test]
    fn maps_public_playlist_song_shape() {
        let record: SongRecord = serde_json::from_value(json!({
            "name": "张信哲 - 别怕我伤心",
            "hash": "4FF6A1B2C3D4E5F6A1B2C3D4E5F6A1B2",
            "timelen": 291866,
            "singerinfo": [{ "name": "张信哲" }],
            "albuminfo": { "name": "等待" },
            "cover": "http://imge.kugou.com/stdmusic/20200101/cover.jpg"
        }))
        .unwrap();

        let track = track_from_song(record);
        assert_eq!(track.title, "别怕我伤心");
        assert_eq!(track.artists[0].name, "张信哲");
        assert_eq!(track.album.as_deref(), Some("等待"));
        assert_eq!(track.duration_secs, 291);
        assert_eq!(
            track.cover_url.as_deref(),
            Some("http://imge.kugou.com/stdmusic/20200101/cover.jpg")
        );
    }

    #[test]
    fn mv_id_prefers_mvid_over_file_hash() {
        let record: MvRecord = serde_json::from_value(json!({
            "MvID": 117613,
            "MvName": "晴天",
            "SingerName": "周杰伦",
            "MvHash": "3B1F32C55F9774501794213C09168A18",
            "Duration": 317,
            "Pic": "https://img.example/mv.jpg"
        }))
        .unwrap();
        let mv = mv_from_record(record);
        assert_eq!(mv.mv_id, "117613");
        assert_eq!(mv.title, "晴天");
        assert_eq!(mv.duration_secs, 317);
    }

    #[test]
    fn maps_privilege_status_and_lite_free_listen() {
        let record: PrivilegeData = serde_json::from_value(json!({
            "hash": "a1",
            "relate_goods": [
                {"quality": "320", "privilege": 10, "status": 1}
            ]
        }))
        .unwrap();
        assert!(matches!(
            availability_from_privileges(std::slice::from_ref(&record), Edition::Standard),
            Availability::NeedsAccount { .. }
        ));
        assert_eq!(
            availability_from_privileges(std::slice::from_ref(&record), Edition::Lite),
            Availability::NeedsAccount {
                hint: NEEDS_ACCOUNT_HINT.into()
            }
        );

        let lite: PrivilegeData = serde_json::from_value(json!({
            "relate_goods": [{"quality": 128, "privilege": 10, "status": 1}]
        }))
        .unwrap();
        assert_eq!(
            availability_from_privileges(std::slice::from_ref(&lite), Edition::Lite),
            Availability::Playable
        );

        let paid: PrivilegeData = serde_json::from_value(json!({
            "relate_goods": [{
                "quality": "320",
                "privilege": 10,
                "status": 0,
                "pay_type": 3,
                "fail_process": 12
            }]
        }))
        .unwrap();
        assert!(matches!(
            availability_from_privileges(std::slice::from_ref(&paid), Edition::Standard),
            Availability::NeedsAccount { .. }
        ));
    }

    #[test]
    fn detects_preview_from_url() {
        let data: UrlData = serde_json::from_value(json!({
            "url": "https://example.invalid/a.mp3",
            "IsFreePart": 1,
            "timeLength": 30
        }))
        .unwrap();
        assert_eq!(
            availability_from_url(&data, 269),
            Availability::Preview { seconds: 30 }
        );

        let truncated: UrlData = serde_json::from_value(json!({
            "url": ["https://example.invalid/a.mp3"],
            "timeLength": 30000
        }))
        .unwrap();
        assert_eq!(
            availability_from_url(&truncated, 269),
            Availability::Preview { seconds: 30 }
        );

        let flag_only: UrlData = serde_json::from_value(json!({
            "url": "https://example.invalid/a.mp3",
            "freeTrail": 1
        }))
        .unwrap();
        assert_eq!(
            availability_from_url(&flag_only, 269),
            Availability::Preview { seconds: 30 }
        );
    }

    #[test]
    fn maps_actual_quality_from_ext_and_bitrate() {
        let mp3: UrlData = serde_json::from_value(json!({
            "url": "https://example.invalid/a.mp3",
            "ext": "mp3",
            "bitrate": 128000
        }))
        .unwrap();
        assert_eq!(actual_quality(&mp3), Some(Quality::Low128));

        let flac: UrlData = serde_json::from_value(json!({
            "url": "https://example.invalid/a.flac",
            "ext": "flac",
            "bitrate": 999000
        }))
        .unwrap();
        assert_eq!(actual_quality(&flac), Some(Quality::Flac));

        let unknown: UrlData = serde_json::from_value(json!({
            "url": "https://example.invalid/a.bin"
        }))
        .unwrap();
        assert_eq!(actual_quality(&unknown), None);
    }

    #[test]
    fn parses_cdn_expiry() {
        let now = now_secs() + 120;
        let url = format!("https://example.invalid/a.mp3?Expires={now}&sign=x");
        assert!(matches!(url_expires_in(&url), Some(value) if (115..=120).contains(&value)));
    }
}
