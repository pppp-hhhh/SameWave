//! 酷狗 —— 搜索分类映射。
//!
//! 默认实现使用公开移动端接口，匿名即可搜索：
//!   song -> /api/v3/search/song，album -> /api/v3/search/album，
//!   singer -> /api/v3/search/singer，special -> /api/v3/search/special，
//!   mv -> /api/v3/search/mv；歌词走 lyrics.kugou.com/search。
//!
//! 社区网关仍保留在 `live/`，只有在外部签名材料齐全时才使用。

use music_core::{SearchCategory, SearchQuery};

pub const CATEGORIES: &[(SearchCategory, &str, &str)] = &[
    (SearchCategory::Song, "song", "GET /api/v3/search/song"),
    (SearchCategory::Album, "album", "GET /api/v3/search/album"),
    (
        SearchCategory::Artist,
        "singer",
        "GET /api/v3/search/singer",
    ),
    (
        SearchCategory::Playlist,
        "special",
        "GET /api/v3/search/special",
    ),
    (SearchCategory::Mv, "mv", "GET /api/v3/search/mv"),
    (
        SearchCategory::Lyric,
        "lyric",
        "GET https://lyrics.kugou.com/search",
    ),
];

/// 旧社区网关的 host 路由头；仅签名模式使用。
pub const ROUTER_HEADER: &str = "complexsearch.kugou.com";

pub fn type_param(category: SearchCategory) -> Option<&'static str> {
    CATEGORIES
        .iter()
        .find(|(c, _, _)| *c == category)
        .map(|(_, p, _)| *p)
}

/// 公开移动端搜索路径。
pub fn endpoint_for(category: SearchCategory) -> Option<&'static str> {
    match category {
        SearchCategory::Song => Some("/api/v3/search/song"),
        SearchCategory::Album => Some("/api/v3/search/album"),
        SearchCategory::Artist => Some("/api/v3/search/singer"),
        SearchCategory::Playlist => Some("/api/v3/search/special"),
        SearchCategory::Mv => Some("/api/v3/search/mv"),
        SearchCategory::Lyric => None,
    }
}

/// 构造公开移动端搜索参数。
pub fn build_params(q: &SearchQuery) -> Vec<(String, String)> {
    vec![
        ("format".to_string(), "json".to_string()),
        ("keyword".to_string(), q.keyword.clone()),
        ("page".to_string(), "1".to_string()),
        ("pagesize".to_string(), q.limit.max(1).to_string()),
    ]
}
