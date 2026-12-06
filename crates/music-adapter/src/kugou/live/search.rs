//! 酷狗社区搜索端点与参数。仅签名模式使用；默认公开接口见 `kugou::search`。

use super::config::LiveConfig;
use music_core::{SearchCategory, SearchQuery};
use std::collections::BTreeMap;

pub const ROUTER_HEADER: &str = "complexsearch.kugou.com";

/// 统一分类 -> 社区网关端点。
const SIGNED_ENDPOINTS: &[(SearchCategory, &str)] = &[
    (SearchCategory::Song, "/v2/search/song"),
    (SearchCategory::Album, "/v1/search/album"),
    (SearchCategory::Artist, "/v1/search/author"),
    (SearchCategory::Playlist, "/v1/search/special"),
    (SearchCategory::Mv, "/v1/search/mv"),
    (SearchCategory::Lyric, "/v1/search/lyric"),
];

pub fn endpoint(category: SearchCategory) -> Option<&'static str> {
    SIGNED_ENDPOINTS
        .iter()
        .find(|(item, _)| *item == category)
        .map(|(_, endpoint)| *endpoint)
}

pub fn params(
    category: SearchCategory,
    query: &SearchQuery,
    config: &LiveConfig,
) -> BTreeMap<String, String> {
    let mut params = BTreeMap::new();
    params.insert("keyword".into(), query.keyword.clone());
    params.insert("page".into(), "1".into());
    params.insert("pagesize".into(), query.limit.max(1).to_string());
    params.insert("platform".into(), "AndroidFilter".into());

    match category {
        SearchCategory::Song => {
            params.insert("iscorrection".into(), "1".into());
            params.insert("privilegefilter".into(), "0".into());
            params.insert("area_code".into(), "1".into());
            params.insert("dopicfull".into(), "1".into());
        }
        SearchCategory::Album => {
            params.insert("iscorrection".into(), "1".into());
            params.insert("category".into(), "1".into());
            params.insert("sorttype".into(), "0".into());
            params.insert("searchsong".into(), "0".into());
        }
        _ => {
            params.insert("albumhide".into(), "0".into());
            params.insert("iscorrection".into(), "1".into());
            params.insert("nocollect".into(), "0".into());
        }
    }

    if let Some(clientver) = &config.search_clientver {
        params.insert("clientver".into(), clientver.clone());
    }

    params
}
