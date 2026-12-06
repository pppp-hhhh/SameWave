//! QQ音乐 —— 搜索分类映射（参数构造 + 能力展示）。
//!
//! 对外分类码采用新族 `search_type=0/1/2/3/4/7`，用于 `categories` 展示
//! 与参数构造。live 搜索使用综合搜索
//! `music.adaptor.SearchAdaptor / do_search_v2`，再按响应 section 归类，
//! 不会把分类码混发进真实请求；歌词检索是唯一例外，走
//! `SearchCgiService + search_type=7`。
//!
//! 不再使用旧族 `client_search_cp` 的 `t`，也不要再混用两套分类码。

use music_core::{SearchCategory, SearchQuery};

/// 新族搜索分类码。
pub const CATEGORIES: &[(SearchCategory, &str, &str)] = &[
    (SearchCategory::Song, "0", "新族分类码 0；live 取 item_song"),
    (SearchCategory::Artist, "1", "新族分类码 1；live 取 singer"),
    (
        SearchCategory::Album,
        "2",
        "新族分类码 2；live 取 item_album",
    ),
    (
        SearchCategory::Playlist,
        "3",
        "新族分类码 3；live 取 item_songlist",
    ),
    (SearchCategory::Mv, "4", "新族分类码 4；live 取 item_mv"),
    (
        SearchCategory::Lyric,
        "7",
        "新族分类码 7；live 走 SearchCgiService + search_type=7",
    ),
];

/// 新族搜索端点。
pub const ENDPOINT: &str = "https://u.y.qq.com/cgi-bin/musicu.fcg";

/// module / method，live 与文档共用。
pub const MODULE: &str = "music.search.SearchCgiService";
pub const METHOD: &str = "DoSearchForQQMusicDesktop";

pub fn type_param(category: SearchCategory) -> Option<&'static str> {
    CATEGORIES
        .iter()
        .find(|(c, _, _)| *c == category)
        .map(|(_, p, _)| *p)
}

/// 构造新族搜索参数（明文形态，便于文档/调试对照）。
pub fn build_params(q: &SearchQuery) -> Vec<(String, String)> {
    let mut params = vec![
        ("query".to_string(), q.keyword.clone()),
        ("page_num".to_string(), "1".to_string()),
        ("num_per_page".to_string(), q.limit.to_string()),
    ];
    if let Some(search_type) = type_param(q.category) {
        params.push(("search_type".to_string(), search_type.to_string()));
    }
    params
}
