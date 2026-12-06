//! 网易云 —— 搜索。
//!
//! 这里只负责把统一分类翻译成网易云参数。
//! 真实网页版请求在 `web/search.rs`，本文件用于分类展示与参数核对。

use music_core::{SearchCategory, SearchQuery};

/// 统一分类 -> 网易云 type 参数。
///
/// 取值来自 NeteaseCloudMusicApi 文档：
/// 1 单曲 / 10 专辑 / 100 歌手 / 1000 歌单 / 1004 MV / 1006 歌词。
pub const CATEGORIES: &[(SearchCategory, &str, &str)] = &[
    (SearchCategory::Song, "1", "/cloudsearch?type=1"),
    (SearchCategory::Album, "10", "type=10"),
    (SearchCategory::Artist, "100", "type=100"),
    (SearchCategory::Playlist, "1000", "type=1000"),
    (SearchCategory::Mv, "1004", "type=1004"),
    (SearchCategory::Lyric, "1006", "type=1006"),
];

/// 搜索入口。cloudsearch 比 search 返回更全。
pub const ENDPOINT: &str = "/cloudsearch";

/// 取某个分类对应的 type 参数。
pub fn type_param(category: SearchCategory) -> Option<&'static str> {
    CATEGORIES
        .iter()
        .find(|(c, _, _)| *c == category)
        .map(|(_, p, _)| *p)
}

/// 构造搜索请求参数。
///
/// 这里只做明文构造，便于分类展示与单测；网页版实际请求参数见
/// `web/search.rs::build_params_with_offset`。
pub fn build_params(q: &SearchQuery) -> Vec<(String, String)> {
    let mut params = vec![
        ("s".to_string(), q.keyword.clone()),
        ("limit".to_string(), q.limit.to_string()),
        ("offset".to_string(), "0".to_string()),
    ];
    if let Some(t) = type_param(q.category) {
        params.push(("type".to_string(), t.to_string()));
    }
    params
}
