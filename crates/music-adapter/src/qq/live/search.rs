//! QQ 社区 Web 搜索。
//!
//! 当前 Web 通道统一使用综合搜索：
//! `music.adaptor.SearchAdaptor / do_search_v2`。
//! 它一次返回 `item_song / singer / item_album / item_songlist / item_mv`
//! 等 section，本模块按统一分类选取对应 section。
//!
//! 这样不再向 live 请求混发旧族 `client_search_cp` 的 `t`，
//! 也不再依赖当前经常返回 `2001` 的分类搜索 `DoSearchForQQMusicDesktop`。
//! `CATEGORIES` 仍保留各分类的新族码，用于 `categories` 展示与响应归类。

use super::client::QqClient;
use super::dto::SearchData;
use super::map;
use crate::qq::ID;
use music_core::{PlatformError, SearchCategory, SearchHit, SearchQuery};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MODULE: &str = "music.adaptor.SearchAdaptor";
pub const METHOD: &str = "do_search_v2";
pub const LYRIC_MODULE: &str = "music.search.SearchCgiService";
pub const LYRIC_METHOD: &str = "DoSearchForQQMusicDesktop";

/// 综合搜索固定值；具体分类由响应 section 决定。
pub const GENERAL_SEARCH_TYPE: i64 = 100;

/// 新族搜索分类码。歌词检索走独立的 `SearchCgiService`，但分类码仍是 7。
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

pub fn search_type(category: SearchCategory) -> Option<&'static str> {
    CATEGORIES
        .iter()
        .find(|(item, _, _)| *item == category)
        .map(|(_, value, _)| *value)
}

/// 构造综合搜索信封。key 与 module 同名，且不带顶层 `comm`。
pub fn envelope(query: &SearchQuery) -> Result<Value, PlatformError> {
    if query.category == SearchCategory::Lyric {
        return lyric_envelope(query);
    }

    search_type(query.category).ok_or(PlatformError::UnsupportedCategory {
        platform: ID,
        category: query.category,
    })?;

    Ok(json!({
        MODULE: {
            "module": MODULE,
            "method": METHOD,
            "param": {
                "searchid": search_id(),
                "search_type": GENERAL_SEARCH_TYPE,
                "query": query.keyword,
                "page_num": query.limit,
                "page_id": 1,
                "highlight": false,
                "grp": true
            }
        }
    }))
}

/// 歌词检索信封：分类码 7 + `SearchCgiService`。
pub fn lyric_envelope(query: &SearchQuery) -> Result<Value, PlatformError> {
    if query.category != SearchCategory::Lyric {
        return Err(PlatformError::UnsupportedCategory {
            platform: ID,
            category: query.category,
        });
    }

    Ok(json!({
        LYRIC_MODULE: {
            "module": LYRIC_MODULE,
            "method": LYRIC_METHOD,
            "param": {
                "searchid": search_id(),
                "query": query.keyword,
                "search_type": 7,
                "num_per_page": query.limit,
                "page_num": 1,
                "grp": 1,
                "remoteplace": "txt.newclient.top"
            }
        }
    }))
}

/// 社区 Web 通道使用的搜索会话 ID。
///
/// 综合搜索带 18 位会话 ID，生成方式对齐社区实现：
/// `随机段 * 18014398509481984 + 随机段 * 4294967296 + 当日毫秒`。
pub(crate) fn search_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mixed = nanos
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(seq.wrapping_mul(1_442_695_040_888_963_407));

    // 社区实现取 1..=20；这里固定取 10..=19，保证结果始终是 18 位，
    // 实测部分 17 位 searchid 会被 MV 分类拒绝为 2001。
    let head = (mixed % 10) + 10;
    let middle = (mixed >> 8) % 4_194_305;
    let ms_of_day = (nanos / 1_000_000) % 86_400_000;
    let value = head * 18_014_398_509_481_984 + middle * 4_294_967_296 + ms_of_day;
    value.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_id_is_numeric_and_long() {
        let value = search_id();
        assert!(value.chars().all(|ch| ch.is_ascii_digit()));
        assert_eq!(value.len(), 18);
    }

    #[test]
    fn section_total_reads_total_num() {
        let section: super::super::dto::SearchSection<super::super::dto::SearchSong> =
            serde_json::from_value(json!({
                "items": [],
                "total_num": 1003
            }))
            .expect("section 应可反序列化");

        assert_eq!(section.total(), Some(1003));
    }
}

pub async fn search(
    client: &QqClient,
    query: &SearchQuery,
) -> Result<Vec<SearchHit>, PlatformError> {
    if query.category == SearchCategory::Lyric {
        return lyric_search(client, query).await;
    }

    let body = envelope(query)?;
    let block = post_with_transient_retry(client, &body).await?;
    let data_value = block.get("data").cloned().unwrap_or(Value::Null);
    let data: SearchData =
        serde_json::from_value(data_value).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("搜索响应结构异常: {error}"),
        })?;
    let body = data.body.ok_or_else(|| PlatformError::BadResponse {
        platform: ID,
        message: "搜索响应缺少 data.body".into(),
    })?;
    let limit = query.limit;

    let (hits, total): (Vec<SearchHit>, Option<usize>) = match query.category {
        SearchCategory::Song => {
            let total = body.song.total();
            let hits = body
                .song
                .into_items()
                .into_iter()
                .take(limit)
                .map(|song| map::track_from_song(&song))
                .map(SearchHit::Track)
                .collect();
            Ok((hits, total))
        }
        SearchCategory::Artist => {
            let total = body.singer.total();
            let hits = body
                .singer
                .into_items()
                .into_iter()
                .take(limit)
                .map(|artist| map::artist_from_record(&artist))
                .map(SearchHit::Artist)
                .collect();
            Ok((hits, total))
        }
        SearchCategory::Album => {
            let total = body.album.total();
            let hits = body
                .album
                .into_items()
                .into_iter()
                .take(limit)
                .map(|album| map::album_from_record(&album, &album.singer_list))
                .map(SearchHit::Album)
                .collect();
            Ok((hits, total))
        }
        SearchCategory::Playlist => {
            let total = body.songlist.total();
            let hits = body
                .songlist
                .into_items()
                .into_iter()
                .take(limit)
                .map(|playlist| map::playlist_from_record(&playlist))
                .map(SearchHit::Playlist)
                .collect();
            Ok((hits, total))
        }
        SearchCategory::Mv => {
            let total = body.mv.total();
            let hits = body
                .mv
                .into_items()
                .into_iter()
                .take(limit)
                .map(|mv| map::mv_from_record(&mv))
                .map(SearchHit::Mv)
                .collect();
            Ok((hits, total))
        }
        SearchCategory::Lyric => unreachable!("歌词检索已在上方分流"),
    }?;

    if let Some(total) = total {
        if hits.len() < query.limit && total > hits.len() {
            tracing::warn!(
                requested = query.limit,
                returned = hits.len(),
                total,
                "QQ 社区综合搜索不提供翻页，上游只返回预览结果"
            );
        }
    }

    Ok(hits)
}

async fn lyric_search(
    client: &QqClient,
    query: &SearchQuery,
) -> Result<Vec<SearchHit>, PlatformError> {
    if query.limit == 0 {
        return Ok(Vec::new());
    }

    let body = lyric_envelope(query)?;
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &[LYRIC_MODULE, "req_0", "req"])?;
    let data_value = block.get("data").cloned().unwrap_or(Value::Null);
    let data: SearchData =
        serde_json::from_value(data_value).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("歌词检索响应结构异常: {error}"),
        })?;
    let body = data.body.ok_or_else(|| PlatformError::BadResponse {
        platform: ID,
        message: "歌词检索响应缺少 data.body".into(),
    })?;

    Ok(body
        .song
        .into_items()
        .into_iter()
        .take(query.limit)
        .filter(|song| !song.mid.trim().is_empty())
        .map(|song| map::lyric_hit_from_song(&song))
        .map(SearchHit::Lyric)
        .collect())
}

/// QQ 搜索偶发返回 `2001`，社区实测间隔后重试即可恢复。
/// 最多尝试 5 次（含首次），仍失败则返回明确错误。
async fn post_with_transient_retry(
    client: &QqClient,
    body: &Value,
) -> Result<Value, PlatformError> {
    const MAX_ATTEMPTS: usize = 5;

    for attempt in 0..MAX_ATTEMPTS {
        match fetch_block(client, body).await {
            Ok(value) => return Ok(value),
            Err(error) => {
                let retryable = matches!(
                    &error,
                    PlatformError::RiskControl { message, .. } if message.contains("code=2001")
                );
                if !retryable || attempt + 1 == MAX_ATTEMPTS {
                    return Err(error);
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
        }
    }

    unreachable!("MAX_ATTEMPTS 必须大于 0")
}

async fn fetch_block(client: &QqClient, body: &Value) -> Result<Value, PlatformError> {
    let value = client.post(body).await?;
    Ok(client
        .pick_block(&value, &[MODULE, "req_0", "req"])?
        .clone())
}
