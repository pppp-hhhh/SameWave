//! 网页版 DTO -> 统一领域模型。

use super::dto::{
    WebAlbumHit, WebAlbumRecord, WebArtist, WebArtistHit, WebArtistRecord, WebComment, WebMvHit,
    WebMvRecord, WebPlaylist, WebPlaylistHit, WebSong,
};
use crate::netease::ID;
use music_core::{
    Album, AlbumDetail, Artist, ArtistDetail, ArtistItem, Comment, LyricHit, MvDetail, MvItem,
    MvQuality, Playlist, PlaylistDetail, Track,
};

pub fn track_from_song(song: WebSong) -> Track {
    let WebSong {
        id,
        name,
        ar,
        artists,
        al,
        album,
        dt,
        duration,
    } = song;

    let album = al.or(album);
    let album_id = album
        .as_ref()
        .and_then(|value| value.id.as_ref())
        .map(|id| id.as_string());
    Track {
        source: ID,
        source_id: id.as_string(),
        title: name,
        artists: names_from(&ar, &artists),
        album: album
            .as_ref()
            .and_then(|value| value.name.clone())
            .filter(|name| !name.trim().is_empty()),
        album_id,
        duration_secs: duration_secs(dt.or(duration)),
        cover_url: album
            .and_then(|value| value.pic_url)
            .filter(|url| !url.trim().is_empty()),
        credits: Default::default(),
    }
}

pub fn lyric_hit_from_song(song: WebSong) -> LyricHit {
    let track = track_from_song(song);
    LyricHit {
        source: ID,
        song_id: track.source_id,
        title: track.title,
        artists: track.artists,
        snippet: None,
    }
}

pub fn album_from_hit(hit: WebAlbumHit) -> Album {
    Album {
        source: ID,
        album_id: hit.id.as_string(),
        title: hit.name,
        artists: names_from(&hit.artists, &[]),
        cover_url: hit.pic_url.filter(|url| !url.trim().is_empty()),
        song_count: hit.size,
    }
}

pub fn album_detail_from_record(record: WebAlbumRecord, songs: Vec<WebSong>) -> AlbumDetail {
    let tracks: Vec<Track> = songs.into_iter().map(track_from_song).collect();
    let song_count = record
        .size
        .or_else(|| (!tracks.is_empty()).then(|| tracks.len().min(u32::MAX as usize) as u32));
    let album = Album {
        source: ID,
        album_id: record.id.as_string(),
        title: record.name,
        artists: names(&record.artists),
        cover_url: clean_url(record.pic_url.as_deref()),
        song_count,
    };

    AlbumDetail {
        album,
        aliases: clean_tags(record.alias),
        description: clean_text(record.description),
        publish_time_ms: record.publish_time.map(|value| value.max(0) as u64),
        company: clean_text(record.company),
        tracks,
    }
}

pub fn artist_detail_from_record(
    record: WebArtistRecord,
    hot_songs: Vec<WebSong>,
    hot_songs_more: bool,
    albums: Vec<Album>,
    albums_more: bool,
) -> ArtistDetail {
    let artist = ArtistItem {
        source: ID,
        artist_id: record.id.as_string(),
        name: record.name,
        cover_url: clean_url(record.pic_url.as_deref()),
    };

    ArtistDetail {
        artist,
        aliases: clean_tags(record.alias),
        description: clean_text(record.brief_desc),
        followed: record.followed,
        music_count: record.music_size,
        album_count: record.album_size,
        mv_count: record.mv_size,
        hot_songs: hot_songs.into_iter().map(track_from_song).collect(),
        hot_songs_more,
        albums,
        albums_more,
    }
}

pub fn artist_from_hit(hit: WebArtistHit) -> ArtistItem {
    ArtistItem {
        source: ID,
        artist_id: hit.id.as_string(),
        name: hit.name,
        cover_url: hit.pic_url.filter(|url| !url.trim().is_empty()),
    }
}

pub fn playlist_from_hit(hit: WebPlaylistHit) -> Playlist {
    Playlist {
        source: ID,
        playlist_id: hit.id.as_string(),
        title: hit.name,
        creator: hit
            .creator
            .and_then(|creator| creator.nickname)
            .filter(|name| !name.trim().is_empty()),
        cover_url: hit.cover_img_url.filter(|url| !url.trim().is_empty()),
        track_count: hit.track_count,
    }
}

pub fn playlist_from_record(record: &WebPlaylist) -> Playlist {
    Playlist {
        source: ID,
        playlist_id: record.id.as_string(),
        title: record.name.clone(),
        creator: creator_name(record),
        cover_url: clean_url(record.cover_img_url.as_deref()),
        track_count: record.track_count.or_else(|| {
            (!record.track_ids.is_empty())
                .then(|| record.track_ids.len().min(u32::MAX as usize) as u32)
        }),
    }
}

pub fn playlist_detail_from_record(record: WebPlaylist) -> PlaylistDetail {
    let playlist = playlist_from_record(&record);
    let track_ids: Vec<String> = record
        .track_ids
        .iter()
        .map(|item| item.id.as_string())
        .filter(|id| !id.trim().is_empty())
        .collect();
    let tracks = record.tracks.into_iter().map(track_from_song).collect();

    PlaylistDetail {
        playlist,
        description: record
            .description
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty()),
        tags: clean_tags(record.tags),
        subscribed: record.subscribed,
        is_private: record.privacy.unwrap_or(0) > 0,
        creator_id: record
            .creator
            .as_ref()
            .and_then(|creator| creator.id.as_ref())
            .map(|id| id.as_string())
            .filter(|id| !id.trim().is_empty())
            .or_else(|| {
                record
                    .user_id
                    .as_ref()
                    .map(|id| id.as_string())
                    .filter(|id| !id.trim().is_empty())
            }),
        play_count: record.play_count,
        track_ids,
        tracks,
    }
}

pub fn mv_from_hit(hit: WebMvHit) -> MvItem {
    mv_item(
        hit.id,
        hit.name,
        &hit.artists,
        hit.artist_name,
        hit.cover,
        hit.duration,
    )
}

pub fn mv_detail_from_record(record: WebMvRecord) -> MvDetail {
    let mv = mv_item(
        record.id,
        record.name,
        &record.artists,
        record.artist_name,
        record.cover,
        record.duration,
    );
    let qualities = record
        .brs
        .into_iter()
        .filter(|quality| quality.br > 0)
        .map(|quality| MvQuality {
            br: quality.br,
            size: quality.size,
        })
        .collect();

    MvDetail {
        mv,
        description: clean_text(record.desc).or_else(|| clean_text(record.brief_desc)),
        publish_date: clean_text(record.publish_time),
        play_count: record.play_count,
        subscribed_count: record.sub_count,
        share_count: record.share_count,
        comment_count: record.comment_count,
        qualities,
    }
}

fn mv_item(
    id: super::dto::WebId,
    name: String,
    artists: &[super::dto::WebMvArtist],
    artist_name: Option<String>,
    cover: Option<String>,
    duration: Option<i64>,
) -> MvItem {
    let mut names: Vec<Artist> = artists
        .iter()
        .filter_map(|artist| artist.name.as_deref())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(Artist::new)
        .collect();
    if names.is_empty() {
        if let Some(name) = artist_name
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
        {
            names.push(Artist::new(name));
        }
    }

    MvItem {
        source: ID,
        mv_id: id.as_string(),
        title: name,
        artists: names,
        cover_url: clean_url(cover.as_deref()),
        duration_secs: duration_secs(duration),
    }
}

/// 把网页评论映射成统一模型。缺少 id 或正文为空的条目直接丢弃。
pub fn comment_from_web(item: WebComment, target_id: &str) -> Option<Comment> {
    let comment_id = item.comment_id?.as_string();
    let content = item
        .content
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())?;
    let (user_name, avatar_url) = match item.user {
        Some(user) => (
            user.nickname
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "网易云用户".into()),
            clean_url(user.avatar_url.as_deref()),
        ),
        None => ("网易云用户".into(), None),
    };
    let reply_to = item.be_replied.into_iter().find_map(|reply| {
        reply
            .user
            .and_then(|user| user.nickname)
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
    });

    Some(Comment {
        source: ID,
        comment_id,
        target_id: target_id.to_string(),
        user_name,
        avatar_url,
        content,
        liked_count: item.liked_count.unwrap_or(0).clamp(0, u32::MAX as i64) as u32,
        time_ms: item.time.unwrap_or(0).max(0) as u64,
        reply_to,
        attached: None,
    })
}

fn names_from(primary: &[WebArtist], fallback: &[WebArtist]) -> Vec<Artist> {
    let primary_names = names(primary);
    if primary_names.is_empty() {
        names(fallback)
    } else {
        primary_names
    }
}

fn names(artists: &[WebArtist]) -> Vec<Artist> {
    artists
        .iter()
        .filter_map(|artist| {
            let name = artist.name.as_deref()?.trim();
            if name.is_empty() {
                return None;
            }
            let artist_id = artist.id.as_ref().map(|id| id.as_string());
            Some(Artist::with_id(name, artist_id))
        })
        .collect()
}

fn creator_name(record: &WebPlaylist) -> Option<String> {
    record
        .creator
        .as_ref()
        .and_then(|creator| creator.nickname.as_deref())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

fn clean_url(url: Option<&str>) -> Option<String> {
    url.map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
}

fn clean_text(text: Option<String>) -> Option<String> {
    text.map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn clean_tags(tags: Vec<String>) -> Vec<String> {
    tags.into_iter()
        .map(|tag| tag.trim().to_string())
        .filter(|tag| !tag.is_empty())
        .collect()
}

fn duration_secs(duration_ms: Option<i64>) -> u32 {
    duration_ms
        .unwrap_or(0)
        .max(0)
        .checked_div(1000)
        .unwrap_or(0)
        .min(u32::MAX as i64) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_search_song_shape() {
        let song: WebSong = serde_json::from_value(json!({
            "id": 422104138,
            "name": "后来的我们",
            "ar": [{"name": "五月天"}],
            "al": {"name": "自传", "picUrl": "https://example.invalid/cover.jpg"},
            "dt": 346282
        }))
        .unwrap();
        let track = track_from_song(song);
        assert_eq!(track.source_id, "422104138");
        assert_eq!(track.artists[0].name, "五月天");
        assert_eq!(track.album.as_deref(), Some("自传"));
        assert_eq!(track.duration_secs, 346);
    }

    #[test]
    fn maps_detail_song_shape() {
        let song: WebSong = serde_json::from_value(json!({
            "id": 386538,
            "name": "温柔",
            "artists": [{"name": "五月天"}],
            "album": {"name": "我们是五月天"},
            "duration": 269800
        }))
        .unwrap();
        let track = track_from_song(song);
        assert_eq!(track.album.as_deref(), Some("我们是五月天"));
        assert_eq!(track.duration_secs, 269);
    }
}
