//! 网易云 —— 详情（歌曲 / 专辑 / 歌手）。
//!
//! 只负责单个实体的信息，歌单见 playlist.rs，账户见 user.rs。
//! 当前只保留参数构造；真实执行由平台客户端负责。

/// 歌曲详情。
pub const ENDPOINT_SONG: &str = "/song/detail";

/// 专辑详情。
pub const ENDPOINT_ALBUM: &str = "/album";

/// 歌手详情。
pub const ENDPOINT_ARTIST: &str = "/artists";

/// 歌手热门歌曲。
pub const ENDPOINT_ARTIST_TOP: &str = "/artist/top/song";

/// 相似歌手。
pub const ENDPOINT_SIMILAR_ARTIST: &str = "/simi/artist";

/// 相似歌单。
pub const ENDPOINT_SIMILAR_PLAYLIST: &str = "/simi/playlist";

/// 构造歌曲详情参数。网易云支持一次查多首，用逗号分隔。
pub fn build_song_params(ids: &[&str]) -> Vec<(String, String)> {
    vec![("ids".to_string(), ids.join(","))]
}

pub fn build_album_params(id: &str) -> Vec<(String, String)> {
    vec![("id".to_string(), id.to_string())]
}

pub fn build_artist_params(id: &str) -> Vec<(String, String)> {
    vec![("id".to_string(), id.to_string())]
}

pub fn build_artist_top_params(id: &str, limit: usize) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), id.to_string()),
        ("limit".to_string(), limit.to_string()),
    ]
}

/// 相似歌手。社区对外路由 `/simi/artist` 收 `id`；
/// 其底层原始接口使用 `artistid`，真实接入时不要混用。
pub fn build_similar_artist_params(artist_id: &str) -> Vec<(String, String)> {
    vec![("id".to_string(), artist_id.to_string())]
}

/// 相似歌单。社区对外路由 `/simi/playlist` 收 `id`，
/// 但这里的语义是**歌曲 id**，不是歌单 id；
/// 底层原始接口使用 `songid`，真实接入时不要混用。
pub fn build_similar_playlist_params(song_id: &str) -> Vec<(String, String)> {
    vec![("id".to_string(), song_id.to_string())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_song_detail_params() {
        let params = build_song_params(&["186016", "1330348068"]);
        assert_eq!(
            params,
            vec![("ids".to_string(), "186016,1330348068".into())]
        );
    }

    #[test]
    fn builds_similar_params_with_documented_keys() {
        assert_eq!(
            build_similar_artist_params("6452"),
            vec![("id".to_string(), "6452".into())]
        );
        assert_eq!(
            build_similar_playlist_params("186016"),
            vec![("id".to_string(), "186016".into())]
        );
    }
}
