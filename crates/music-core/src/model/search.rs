//! 搜索分类、请求与结果。

use super::{Album, Artist, ArtistItem, LyricHit, MvItem, PlatformId, Playlist, Track};
use serde::{Deserialize, Serialize};
use std::fmt;

/// 统一的搜索分类。
///
/// 三家平台的分类体系各不相同，这里抽象成六个通用类别，
/// 每个平台在各自的 adapter 里维护「统一类别 -> 平台参数」的映射表。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SearchCategory {
    Song,
    Album,
    Artist,
    Playlist,
    Mv,
    Lyric,
}

impl SearchCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            SearchCategory::Song => "song",
            SearchCategory::Album => "album",
            SearchCategory::Artist => "artist",
            SearchCategory::Playlist => "playlist",
            SearchCategory::Mv => "mv",
            SearchCategory::Lyric => "lyric",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            SearchCategory::Song => "单曲",
            SearchCategory::Album => "专辑",
            SearchCategory::Artist => "歌手",
            SearchCategory::Playlist => "歌单",
            SearchCategory::Mv => "MV",
            SearchCategory::Lyric => "歌词",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "song" | "songs" | "曲" | "单曲" => Some(SearchCategory::Song),
            "album" | "专辑" => Some(SearchCategory::Album),
            "artist" | "singer" | "歌手" => Some(SearchCategory::Artist),
            "playlist" | "sheet" | "special" | "歌单" => Some(SearchCategory::Playlist),
            "mv" | "video" => Some(SearchCategory::Mv),
            "lyric" | "歌词" => Some(SearchCategory::Lyric),
            _ => None,
        }
    }

    pub fn all() -> [SearchCategory; 6] {
        [
            SearchCategory::Song,
            SearchCategory::Album,
            SearchCategory::Artist,
            SearchCategory::Playlist,
            SearchCategory::Mv,
            SearchCategory::Lyric,
        ]
    }
}

impl fmt::Display for SearchCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 一次搜索请求。
#[derive(Debug, Clone)]
pub struct SearchQuery {
    pub keyword: String,
    pub category: SearchCategory,
    pub limit: usize,
}

impl SearchQuery {
    pub fn new(keyword: impl Into<String>, category: SearchCategory, limit: usize) -> Self {
        Self {
            keyword: keyword.into(),
            category,
            limit,
        }
    }
}

/// 一条搜索结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchHit {
    Track(Track),
    Album(Album),
    Artist(ArtistItem),
    Playlist(Playlist),
    Mv(MvItem),
    Lyric(LyricHit),
}

impl SearchHit {
    pub fn source(&self) -> PlatformId {
        match self {
            SearchHit::Track(t) => t.source,
            SearchHit::Album(a) => a.source,
            SearchHit::Artist(a) => a.source,
            SearchHit::Playlist(p) => p.source,
            SearchHit::Mv(m) => m.source,
            SearchHit::Lyric(l) => l.source,
        }
    }

    pub fn display_line(&self) -> String {
        match self {
            SearchHit::Track(t) => {
                let base = match t.duration_secs {
                    0 => format!("{} - {}", t.title, t.artist_names()),
                    d => format!("{} - {}  [{}]", t.title, t.artist_names(), fmt_duration(d)),
                };
                match t.credits.summary() {
                    Some(credits) => format!("{base}  ·  {credits}"),
                    None => base,
                }
            }
            SearchHit::Album(a) => {
                let n = a.song_count.map(|c| format!(" {c} 首")).unwrap_or_default();
                format!("{} - {}{}", a.title, join_artists(&a.artists), n)
            }
            SearchHit::Artist(a) => a.name.clone(),
            SearchHit::Playlist(p) => {
                let creator = p.creator.clone().unwrap_or_else(|| "未知".into());
                let n = p
                    .track_count
                    .map(|c| format!(" {c} 首"))
                    .unwrap_or_default();
                format!("{}  by {}{}", p.title, creator, n)
            }
            SearchHit::Mv(m) => format!(
                "{} - {}  [{}]",
                m.title,
                join_artists(&m.artists),
                fmt_duration(m.duration_secs)
            ),
            SearchHit::Lyric(l) => {
                let base = format!("{} - {}", l.title, join_artists(&l.artists));
                match l
                    .snippet
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(snippet) => format!("{base}  ·  {}", truncate_chars(snippet, 80)),
                    None => base,
                }
            }
        }
    }

    pub fn category(&self) -> SearchCategory {
        match self {
            SearchHit::Track(_) => SearchCategory::Song,
            SearchHit::Album(_) => SearchCategory::Album,
            SearchHit::Artist(_) => SearchCategory::Artist,
            SearchHit::Playlist(_) => SearchCategory::Playlist,
            SearchHit::Mv(_) => SearchCategory::Mv,
            SearchHit::Lyric(_) => SearchCategory::Lyric,
        }
    }
}

fn truncate_chars(value: &str, max: usize) -> String {
    let mut chars = value.chars();
    let mut out: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

fn join_artists(artists: &[Artist]) -> String {
    artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join("/")
}

fn fmt_duration(secs: u32) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}
