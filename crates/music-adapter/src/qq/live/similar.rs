//! QQ 社区 Web 相似歌曲。
//!
//! `music.recommend.TrackRelationServer / GetSimilarSongs` 的种子必须是
//! 数字 `song_id`。响应可能按推荐卡片分组，递归取其中带 songmid 的曲目。

use super::client::{comm, QqClient};
use super::dto::SearchSong;
use super::map;
use music_core::{PlatformError, Track};
use serde_json::{json, Value};
use std::collections::HashSet;

pub const MODULE: &str = "music.recommend.TrackRelationServer";
pub const METHOD: &str = "GetSimilarSongs";

pub fn envelope(client: &QqClient, song_id: i64) -> Value {
    json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": MODULE,
            "method": METHOD,
            "param": { "songid": song_id }
        }
    })
}

pub async fn fetch(
    client: &QqClient,
    song_id: i64,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    let value = client.post(&envelope(client, song_id)).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").unwrap_or(block);
    Ok(parse_songs(data, limit))
}

fn parse_songs(data: &Value, limit: usize) -> Vec<Track> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    collect_songs(data, limit, &mut out, &mut seen);
    out
}

fn collect_songs(value: &Value, limit: usize, out: &mut Vec<Track>, seen: &mut HashSet<String>) {
    if out.len() >= limit {
        return;
    }
    match value {
        Value::Array(items) => {
            for item in items {
                collect_songs(item, limit, out, seen);
                if out.len() >= limit {
                    return;
                }
            }
        }
        Value::Object(map) => {
            for key in ["track", "track_info", "song"] {
                if let Some(child) = map.get(key) {
                    collect_song_object(child, limit, out, seen);
                }
            }
            if let Some(child) = map.get("songs") {
                collect_songs(child, limit, out, seen);
            }
            if map.contains_key("mid") || map.contains_key("songmid") {
                collect_song_object(value, limit, out, seen);
            }
            if out.len() < limit {
                for key in ["vecSongNew", "vecSong", "song", "tracks"] {
                    if let Some(child) = map.get(key) {
                        collect_songs(child, limit, out, seen);
                    }
                }
            }
        }
        _ => {}
    }
}

fn collect_song_object(
    value: &Value,
    limit: usize,
    out: &mut Vec<Track>,
    seen: &mut HashSet<String>,
) {
    if out.len() >= limit {
        return;
    }
    let Ok(song) = serde_json::from_value::<SearchSong>(value.clone()) else {
        return;
    };
    if song.mid.trim().is_empty()
        || (song.name.trim().is_empty()
            && song
                .title
                .as_deref()
                .map(str::trim)
                .filter(|title| !title.is_empty())
                .is_none())
    {
        return;
    }
    if seen.insert(song.mid.clone()) {
        out.push(map::track_from_song(&song));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_grouped_similar_song_shape() {
        let data = json!({
            "vecSongNew": [{
                "titleTemplate": "相似歌曲",
                "songs": [{
                    "track": {
                        "mid": "0039MnYb0qxYhV",
                        "name": "晴天",
                        "interval": 269,
                        "singer": [{ "name": "周杰伦" }]
                    }
                }]
            }]
        });

        let tracks = parse_songs(&data, 10);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].source_id, "0039MnYb0qxYhV");
        assert_eq!(tracks[0].title, "晴天");
    }
}
