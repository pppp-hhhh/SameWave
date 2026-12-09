//! QQ 响应 DTO -> 统一领域模型。
//!
//! QQ 的字段命名在搜索、详情、旧 Web 路由之间不统一，
//! 这里集中处理别名与缺失值，避免上层感知平台差异。

use super::dto::{
    AlbumBasicInfo, AlbumCompany, LongAudioItem, PlaylistBasic, QqAlbum, QqMv, QqPlaylist,
    QqSinger, RadioStation, SearchSong, SingerAlbum, UserPlaylist,
};
use crate::qq::ID;
use music_core::{
    Album, AlbumDetail, Artist, ArtistItem, Credits, LyricHit, MvItem, Playlist, Radio, Track,
};

pub fn track_from_song(song: &SearchSong) -> Track {
    let album_id = song
        .album
        .as_ref()
        .map(|album| album.mid.trim())
        .filter(|mid| !mid.is_empty())
        .map(str::to_string);
    Track {
        source: ID,
        source_id: song.mid.clone(),
        title: clean_text(&song_title(song)),
        artists: song_artists(&song.singers),
        album: song
            .album
            .as_ref()
            .map(|album| clean_text(album.display_name()))
            .filter(|name| !name.is_empty()),
        album_id,
        duration_secs: song.interval.unwrap_or(0),
        cover_url: song
            .album
            .as_ref()
            .and_then(|album| album_cover(&album.mid).or_else(|| non_empty(&album.pic))),
        credits: credits_from_desc(song.desc.as_deref()),
    }
}

/// 从搜索结果的 `desc` 提取词曲编。
///
/// 实测形如「作词: <em>方文山</em>」「作曲: <em>陈小霞</em>」
/// 「编曲: <em>钟兴民</em>」；多段之间可能用空格或分号分隔。
fn credits_from_desc(desc: Option<&str>) -> Credits {
    let Some(desc) = desc else {
        return Credits::default();
    };
    let text = clean_text(desc);
    let mut credits = Credits::default();
    push_credit(&text, "作词", &mut credits.lyricists);
    push_credit(&text, "作曲", &mut credits.composers);
    push_credit(&text, "编曲", &mut credits.arrangers);
    credits
}

fn push_credit(text: &str, label: &str, out: &mut Vec<String>) {
    let Some(pos) = text.find(label) else {
        return;
    };
    let rest = text[pos + label.len()..]
        .trim_start_matches([':', '：', ' '])
        .trim_start();
    let end = ["作词", "作曲", "编曲"]
        .iter()
        .filter_map(|next| rest.find(next))
        .min()
        .unwrap_or(rest.len());
    let value = rest[..end]
        .trim()
        .trim_end_matches([';', '；', ',', '，', ' ']);

    for name in value.split(['/', '、', ',', '，']) {
        let name = name.trim();
        if !name.is_empty() && !out.iter().any(|existing| existing == name) {
            out.push(name.to_string());
        }
    }
}

pub fn album_from_record(album: &QqAlbum, singers: &[QqSinger]) -> Album {
    let artists = if singers.is_empty() {
        split_artists(&album.singer_name)
    } else {
        song_artists(singers)
    };

    Album {
        source: ID,
        album_id: album.mid.clone(),
        title: clean_text(album.display_name()),
        artists,
        cover_url: album_cover(&album.mid).or_else(|| non_empty(&album.pic)),
        song_count: album.song_count,
    }
}

pub fn artist_from_record(singer: &QqSinger) -> ArtistItem {
    ArtistItem {
        source: ID,
        artist_id: singer.mid.clone(),
        name: clean_text(singer.display_name()),
        cover_url: artist_cover(&singer.mid).or_else(|| singer.pic.clone()),
    }
}

pub fn playlist_from_record(record: &QqPlaylist) -> Playlist {
    Playlist {
        source: ID,
        playlist_id: record.id.clone(),
        title: clean_text(record.display_name()),
        creator: record
            .creator
            .as_ref()
            .map(|creator| creator.display_name().to_string())
            .or_else(|| Some(record.creator_name.trim().to_string()))
            .map(|name| clean_text(&name))
            .filter(|name| !name.is_empty()),
        cover_url: record.cover.clone().filter(|value| !value.is_empty()),
        track_count: record.song_count,
    }
}

/// 账户歌单列表里的条目。
///
/// “我喜欢”的目录 ID 固定为 201；对外用 `201` 作为稳定 ID，
/// 其他账户歌单使用可分享的 `tid`。
pub fn playlist_from_user_record(record: &UserPlaylist) -> Playlist {
    let liked = record.dirid == 201;
    let playlist_id = if liked {
        "201".to_string()
    } else {
        record.tid.to_string()
    };
    let creator = if liked {
        Some("我".to_string())
    } else {
        Some(clean_text(&record.nick)).filter(|name| !name.is_empty())
    };
    let cover = if record.big_cover.trim().is_empty() {
        &record.cover
    } else {
        &record.big_cover
    };

    Playlist {
        source: ID,
        playlist_id,
        title: clean_text(&record.title),
        creator,
        cover_url: Some(cover.trim().to_string()).filter(|value| !value.is_empty()),
        track_count: u32::try_from(record.song_count)
            .ok()
            .filter(|count| *count > 0),
    }
}

/// 歌单广场条目 -> 统一歌单模型。
pub fn playlist_from_square(basic: &PlaylistBasic) -> Playlist {
    let playlist_id = if basic.tid > 0 {
        basic.tid.to_string()
    } else {
        basic.dirid.to_string()
    };
    let creator = basic
        .creator
        .as_ref()
        .map(|creator| {
            if creator.nick.trim().is_empty() {
                creator.uin.trim()
            } else {
                creator.nick.trim()
            }
        })
        .map(clean_text)
        .filter(|name| !name.is_empty());

    Playlist {
        source: ID,
        playlist_id,
        title: clean_text(&basic.title),
        creator,
        cover_url: basic.cover.as_ref().and_then(|cover| cover.best()),
        track_count: u32::try_from(basic.song_cnt)
            .ok()
            .filter(|count| *count > 0),
    }
}

/// 音乐电台条目 -> 统一电台模型。
pub fn radio_from_station(station: &RadioStation) -> Radio {
    Radio {
        source: ID,
        radio_id: station.id.trim().to_string(),
        name: clean_text(&station.title),
        host: None,
        cover_url: (!station.pic_url.trim().is_empty()).then(|| station.pic_url.trim().to_string()),
        program_count: None,
        description: Some(clean_text(&station.listen_desc)).filter(|text| !text.is_empty()),
    }
}

/// 长音频 / 播客条目 -> 统一电台模型。
///
/// `cnt` 是播放量而不是节目数，因此不映射到 `program_count`。
pub fn podcast_from_item(item: &LongAudioItem) -> Radio {
    let miscellany = item.miscellany.as_ref();
    let host = miscellany
        .map(|extra| clean_text(&extra.anchor))
        .filter(|name| !name.is_empty())
        .or_else(|| {
            let subtitle = clean_text(&item.subtitle);
            (!subtitle.is_empty()).then_some(subtitle)
        });
    let description = miscellany
        .map(|extra| clean_text(&extra.recommend))
        .filter(|text| !text.is_empty());

    Radio {
        source: ID,
        radio_id: item.id.trim().to_string(),
        name: clean_text(&item.title),
        host,
        cover_url: (!item.cover.trim().is_empty()).then(|| item.cover.trim().to_string()),
        program_count: None,
        description,
    }
}

/// 歌词检索命中 -> `LyricHit`。
pub fn lyric_hit_from_song(song: &SearchSong) -> LyricHit {
    let track = track_from_song(song);
    let snippet = song
        .content
        .as_deref()
        .or(song.lyric.as_deref())
        .map(clean_text)
        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|text| !text.is_empty())
        .map(|text| truncate_chars(&text, 120));

    LyricHit {
        source: ID,
        song_id: if song.mid.trim().is_empty() {
            track.source_id
        } else {
            song.mid.trim().to_string()
        },
        title: track.title,
        artists: track.artists,
        snippet,
    }
}

pub fn mv_from_record(record: &QqMv) -> MvItem {
    MvItem {
        source: ID,
        mv_id: record.id.clone(),
        title: clean_text(record.display_name()),
        artists: split_artists(&clean_text(&record.singer_name)),
        cover_url: record.cover.clone().filter(|value| !value.is_empty()),
        duration_secs: record.duration.unwrap_or(0),
    }
}

pub fn album_cover(mid: &str) -> Option<String> {
    let mid = mid.trim();
    if mid.is_empty() {
        None
    } else {
        Some(format!(
            "https://y.gtimg.cn/music/photo_new/T002R300x300M000{mid}.jpg"
        ))
    }
}

pub(super) fn artist_cover(mid: &str) -> Option<String> {
    let mid = mid.trim();
    if mid.is_empty() {
        None
    } else {
        Some(format!(
            "https://y.gtimg.cn/music/photo_new/T001R300x300M000{mid}.jpg"
        ))
    }
}

/// 专辑详情基础信息 + 曲目 -> 统一 `AlbumDetail`。
pub fn album_detail_from_parts(
    basic: &AlbumBasicInfo,
    singers: &[QqSinger],
    songs: &[SearchSong],
    total: usize,
    company: Option<&AlbumCompany>,
) -> AlbumDetail {
    let song_count = if total > 0 {
        u32::try_from(total).ok()
    } else {
        None
    };
    let album = album_from_basic(basic, singers, song_count);
    let aliases = [basic.album_tran_name.trim()]
        .into_iter()
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .collect();

    AlbumDetail {
        album,
        aliases,
        description: Some(clean_text(&basic.desc)).filter(|text| !text.is_empty()),
        publish_time_ms: date_to_ms(&basic.publish_date),
        company: company
            .map(|company| clean_text(&company.name))
            .filter(|name| !name.is_empty()),
        tracks: songs.iter().map(track_from_song).collect(),
    }
}

pub fn album_from_basic(
    basic: &AlbumBasicInfo,
    singers: &[QqSinger],
    song_count: Option<u32>,
) -> Album {
    let album_id = if basic.album_mid.trim().is_empty() {
        basic.album_id.to_string()
    } else {
        basic.album_mid.trim().to_string()
    };
    Album {
        source: ID,
        album_id,
        title: clean_text(&basic.album_name),
        artists: song_artists(singers),
        cover_url: album_cover(&basic.album_mid),
        song_count,
    }
}

/// 歌手专辑列表项 -> 统一 `Album`。
pub fn album_from_singer_album(record: &SingerAlbum, artists: &[Artist]) -> Album {
    let album_id = if record.album_mid.trim().is_empty() {
        record.album_id.to_string()
    } else {
        record.album_mid.trim().to_string()
    };
    Album {
        source: ID,
        album_id,
        title: clean_text(&record.album_name),
        artists: artists.to_vec(),
        cover_url: album_cover(&record.album_mid),
        song_count: u32::try_from(record.song_count)
            .ok()
            .filter(|count| *count > 0),
    }
}

/// `YYYY-MM-DD` -> Unix 毫秒时间戳。
fn date_to_ms(value: &str) -> Option<u64> {
    let mut parts = value.trim().split('-');
    let year = parts.next()?.parse::<i64>().ok()?;
    let month = parts.next()?.parse::<u32>().ok()?;
    let day = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    let days = days_from_civil(year, month, day);
    (days >= 0).then(|| days as u64 * 86_400_000)
}

/// Howard Hinnant 的 civil date -> days since 1970-01-01。
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = (i64::from(month) + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn song_title(song: &SearchSong) -> String {
    let name = song.name.trim();
    if !name.is_empty() {
        return name.to_string();
    }
    song.title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .unwrap_or("未知曲目")
        .to_string()
}

pub(super) fn song_artists(singers: &[QqSinger]) -> Vec<Artist> {
    let artists: Vec<Artist> = singers
        .iter()
        .filter_map(|singer| {
            let name = clean_text(singer.display_name());
            if name.is_empty() {
                return None;
            }
            let artist_id = Some(singer.mid.trim())
                .filter(|mid| !mid.is_empty())
                .map(str::to_string);
            Some(Artist::with_id(name, artist_id))
        })
        .collect();

    if artists.is_empty() {
        vec![Artist::new("未知歌手")]
    } else {
        artists
    }
}

fn split_artists(value: &str) -> Vec<Artist> {
    let artists: Vec<Artist> = value
        .split(['/', '、', '&', ','])
        .map(str::trim)
        .map(clean_text)
        .filter(|name| !name.is_empty())
        .map(Artist::new)
        .collect();

    if artists.is_empty() {
        vec![Artist::new("未知歌手")]
    } else {
        artists
    }
}

fn non_empty(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub(super) fn clean_text(value: &str) -> String {
    value
        .replace("<em>", "")
        .replace("</em>", "")
        .replace("<b>", "")
        .replace("</b>", "")
        .replace("&amp;", "&")
        .trim()
        .to_string()
}

fn truncate_chars(value: &str, max: usize) -> String {
    let mut chars = value.chars();
    let mut out: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credits_parse_lyricist_composer_and_arranger() {
        let credits = credits_from_desc(Some(
            "作词: <em>方文山</em> 作曲: <em>周杰伦</em> 编曲: <em>钟兴民</em>",
        ));

        assert_eq!(credits.lyricists, vec!["方文山"]);
        assert_eq!(credits.composers, vec!["周杰伦"]);
        assert_eq!(credits.arrangers, vec!["钟兴民"]);
    }

    #[test]
    fn credits_ignore_empty_and_duplicate_names() {
        assert!(credits_from_desc(Some("")).is_empty());
        assert!(credits_from_desc(None).is_empty());

        let credits = credits_from_desc(Some("作词: <em>方文山</em>; 作词: <em>方文山</em>"));
        assert_eq!(credits.lyricists, vec!["方文山"]);
    }
}
