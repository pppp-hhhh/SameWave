//! 网易云网页版搜索。
//!
//! 实测网页直连端点是 `POST /api/cloudsearch/pc`，表单字段为
//! `s/type/limit/offset`；匿名即可使用，不要求扫码登录。

use super::client::{ensure_ok, WebClient};
use super::dto::CloudSearchResponse;
use super::map;
use crate::netease::ID;
use music_core::{
    PlatformCategorySupport, PlatformError, Playlist, SearchCategory, SearchHit, SearchQuery,
};
use std::time::Duration;

pub const ENDPOINT: &str = "/api/cloudsearch/pc";
const SEARCH_ATTEMPTS: usize = 3;
const SEARCH_BACKOFF_STEP: Duration = Duration::from_millis(800);

/// 统一分类 -> 网页 cloudsearch 的 type 参数。
pub const CATEGORIES: &[(SearchCategory, &str, &str)] = &[
    (SearchCategory::Song, "1", "POST /api/cloudsearch/pc"),
    (SearchCategory::Album, "10", "type=10"),
    (SearchCategory::Artist, "100", "type=100"),
    (SearchCategory::Playlist, "1000", "type=1000"),
    (SearchCategory::Mv, "1004", "type=1004"),
    (SearchCategory::Lyric, "1006", "type=1006，返回歌曲命中"),
];

pub fn support() -> Vec<PlatformCategorySupport> {
    CATEGORIES
        .iter()
        .map(|(category, param, note)| PlatformCategorySupport::new(*category, param, note))
        .collect()
}

pub fn type_param(category: SearchCategory) -> Option<&'static str> {
    CATEGORIES
        .iter()
        .find(|(candidate, _, _)| *candidate == category)
        .map(|(_, param, _)| *param)
}

pub fn build_params_with_offset(query: &SearchQuery, offset: usize) -> Vec<(String, String)> {
    let mut params = vec![
        ("s".to_string(), query.keyword.clone()),
        ("limit".to_string(), query.limit.to_string()),
        ("offset".to_string(), offset.to_string()),
        ("total".to_string(), "true".to_string()),
    ];
    if let Some(kind) = type_param(query.category) {
        params.push(("type".to_string(), kind.to_string()));
    }
    params
}

pub async fn search(
    client: &WebClient,
    query: &SearchQuery,
) -> Result<Vec<SearchHit>, PlatformError> {
    search_page(client, query, 0).await
}

pub async fn search_page(
    client: &WebClient,
    query: &SearchQuery,
    offset: usize,
) -> Result<Vec<SearchHit>, PlatformError> {
    let mut last_error = None;
    for attempt in 0..SEARCH_ATTEMPTS {
        match search_page_once(client, query, offset).await {
            Err(error)
                if attempt + 1 < SEARCH_ATTEMPTS
                    && matches!(&error, PlatformError::RiskControl { .. }) =>
            {
                tokio::time::sleep(SEARCH_BACKOFF_STEP * (attempt as u32 + 1)).await;
                last_error = Some(error);
            }
            result => return result,
        }
    }
    Err(last_error.unwrap_or_else(|| PlatformError::RiskControl {
        platform: ID,
        message: "网页搜索重试后仍被限流".into(),
    }))
}

async fn search_page_once(
    client: &WebClient,
    query: &SearchQuery,
    offset: usize,
) -> Result<Vec<SearchHit>, PlatformError> {
    let kind = type_param(query.category).ok_or(PlatformError::UnsupportedCategory {
        platform: ID,
        category: query.category,
    })?;
    let mut params = build_params_with_offset(query, offset);
    if !params.iter().any(|(name, _)| name == "type") {
        params.push(("type".to_string(), kind.to_string()));
    }

    let response: CloudSearchResponse = client.post_form_json(ENDPOINT, &params).await?;
    ensure_ok(response.code, &response.message)?;
    let result = response.result.ok_or_else(|| PlatformError::BadResponse {
        platform: ID,
        message: "网页搜索响应缺少 result".into(),
    })?;

    let hits = match query.category {
        SearchCategory::Song => result
            .songs
            .into_iter()
            .map(map::track_from_song)
            .map(SearchHit::Track)
            .collect(),
        SearchCategory::Album => result
            .albums
            .into_iter()
            .map(map::album_from_hit)
            .map(SearchHit::Album)
            .collect(),
        SearchCategory::Artist => result
            .artists
            .into_iter()
            .map(map::artist_from_hit)
            .map(SearchHit::Artist)
            .collect(),
        SearchCategory::Playlist => result
            .playlists
            .into_iter()
            .map(map::playlist_from_hit)
            .map(SearchHit::Playlist)
            .collect(),
        SearchCategory::Mv => result
            .mvs
            .into_iter()
            .map(map::mv_from_hit)
            .map(SearchHit::Mv)
            .collect(),
        SearchCategory::Lyric => result
            .songs
            .into_iter()
            .map(map::lyric_hit_from_song)
            .map(SearchHit::Lyric)
            .collect(),
    };
    Ok(hits)
}

/// 只搜索网易云歌单。全局 `search -c playlist` 使用相同接口，但这里允许 offset。
pub async fn search_playlists(
    client: &WebClient,
    keyword: &str,
    limit: usize,
    offset: usize,
) -> Result<Vec<Playlist>, PlatformError> {
    let query = SearchQuery::new(keyword, SearchCategory::Playlist, limit);
    let hits = search_page(client, &query, offset).await?;
    Ok(hits
        .into_iter()
        .filter_map(|hit| match hit {
            SearchHit::Playlist(playlist) => Some(playlist),
            _ => None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_form_without_login_token() {
        let params =
            build_params_with_offset(&SearchQuery::new("五月天", SearchCategory::Song, 3), 0);
        assert_eq!(
            params,
            vec![
                ("s".to_string(), "五月天".into()),
                ("limit".to_string(), "3".into()),
                ("offset".to_string(), "0".into()),
                ("total".to_string(), "true".into()),
                ("type".to_string(), "1".into())
            ]
        );
    }

    #[test]
    fn builds_playlist_search_with_offset() {
        let query = SearchQuery::new("Mayday", SearchCategory::Playlist, 5);
        assert_eq!(
            build_params_with_offset(&query, 20),
            vec![
                ("s".to_string(), "Mayday".into()),
                ("limit".to_string(), "5".into()),
                ("offset".to_string(), "20".into()),
                ("total".to_string(), "true".into()),
                ("type".to_string(), "1000".into())
            ]
        );
    }
}
