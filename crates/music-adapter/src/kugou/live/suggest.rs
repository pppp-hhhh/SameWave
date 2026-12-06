//! 酷狗搜索建议、热搜与默认搜索词。

use super::client::KugouClient;
use super::config::LiveConfig;
use super::extract;
use super::ID;
use music_core::PlatformError;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const ENDPOINT_SUGGEST: &str = "/v2/getSearchTip";
pub const ENDPOINT_HOT: &str = "/api/v3/search/hot_tab";
pub const ENDPOINT_DEFAULT: &str = "/searchnofocus/v1/search_no_focus_word";
pub const ROUTER_SUGGEST: &str = "searchtip.kugou.com";
pub const ROUTER_HOT: &str = "msearch.kugou.com";

pub async fn suggestions(
    client: &KugouClient,
    keyword: &str,
    limit: usize,
) -> Result<Vec<String>, PlatformError> {
    let keyword = keyword.trim();
    if keyword.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let params = BTreeMap::from([
        ("keyword".to_string(), keyword.to_string()),
        ("AlbumTipCount".to_string(), limit.to_string()),
        ("CorrectTipCount".to_string(), limit.to_string()),
        ("MVTipCount".to_string(), limit.to_string()),
        ("MusicTipCount".to_string(), limit.to_string()),
        ("radiotip".to_string(), "1".to_string()),
    ]);
    let envelope = client
        .get(ENDPOINT_SUGGEST, params, Some(ROUTER_SUGGEST))
        .await?;
    let mut hints = Vec::new();
    collect_words(&envelope.data, &mut hints, limit);
    if hints.is_empty() {
        collect_strings(&envelope.data, &mut hints, limit);
    }
    Ok(hints)
}

pub async fn hot_searches(
    client: &KugouClient,
    limit: usize,
) -> Result<Vec<String>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let params = BTreeMap::from([
        ("navid".to_string(), "1".to_string()),
        ("plat".to_string(), "2".to_string()),
    ]);
    let envelope = client.get(ENDPOINT_HOT, params, Some(ROUTER_HOT)).await?;
    let mut words = Vec::new();
    collect_words(&envelope.data, &mut words, limit);
    Ok(words)
}

pub async fn default_keyword(
    client: &KugouClient,
    config: &LiveConfig,
) -> Result<Option<String>, PlatformError> {
    let body = json!({
        "plat": 0,
        "userid": config.userid.as_deref().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0),
        "tags": "{}",
        "vip_type": config.vip_type.as_deref().and_then(|v| v.parse::<i64>().ok()).unwrap_or(65530),
        "m_type": 0,
        "own_ads": {},
        "ability": "3",
        "sources": [],
        "bitmap": 2,
        "mode": "normal",
    });
    let params = BTreeMap::from([("clientver".to_string(), "12329".to_string())]);
    let envelope = client.post(ENDPOINT_DEFAULT, params, &body, None).await?;
    let text = extract::text(
        &envelope.data,
        &["keyword", "word", "search_word", "default_word", "name"],
    )
    .or_else(|| envelope.data.get("fallback").and_then(default_word_from))
    .or_else(|| envelope.data.as_str().map(|value| value.trim().to_string()))
    .filter(|value| !value.is_empty());
    Ok(text)
}

fn default_word_from(value: &Value) -> Option<String> {
    if let Some(text) = value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        return Some(text.to_string());
    }
    let map = value.as_object()?;
    for key in [
        "keyword",
        "word",
        "search_word",
        "default_word",
        "name",
        "title",
    ] {
        if let Some(text) = map
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .and_then(|(_, value)| value.as_str())
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            return Some(text.to_string());
        }
    }
    map.iter()
        .find(|(name, _)| {
            name.eq_ignore_ascii_case("fallback")
                || name.eq_ignore_ascii_case("words")
                || name.eq_ignore_ascii_case("list")
        })
        .and_then(|(_, value)| match value {
            Value::Array(items) => items.first().and_then(default_word_from),
            _ => default_word_from(value),
        })
}

fn collect_words(value: &Value, out: &mut Vec<String>, limit: usize) {
    if out.len() >= limit {
        return;
    }
    match value {
        Value::Object(map) => {
            let candidate = [
                "keyword",
                "word",
                "hotword",
                "hot_word",
                "search_word",
                "name",
                "title",
                "HintInfo",
            ]
            .iter()
            .find_map(|key| {
                map.iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case(key))
                    .and_then(|(_, value)| value.as_str())
            })
            .map(str::trim)
            .filter(|word| !word.is_empty() && !word.starts_with("http"));
            if let Some(word) = candidate {
                if !out.iter().any(|existing| existing == word) {
                    out.push(word.to_string());
                }
            }
            for (key, child) in map {
                if key.eq_ignore_ascii_case("keyword")
                    || key.eq_ignore_ascii_case("word")
                    || key.eq_ignore_ascii_case("hotword")
                    || key.eq_ignore_ascii_case("name")
                {
                    continue;
                }
                if child.is_array() || child.is_object() {
                    collect_words(child, out, limit);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_words(item, out, limit);
            }
        }
        _ => {}
    }
}

fn collect_strings(value: &Value, out: &mut Vec<String>, limit: usize) {
    match value {
        Value::Array(items) => {
            for item in items {
                collect_strings(item, out, limit);
            }
        }
        Value::String(text) => {
            let text = text.trim();
            if !text.is_empty()
                && out.len() < limit
                && !text.starts_with("http")
                && !out.iter().any(|existing| existing == text)
            {
                out.push(text.to_string());
            }
        }
        Value::Object(map) => {
            for child in map.values() {
                if child.is_array() || child.is_object() {
                    collect_strings(child, out, limit);
                }
            }
        }
        _ => {}
    }
}

pub fn empty_keyword_error() -> PlatformError {
    PlatformError::bad_response(ID, "搜索关键词不能为空")
}
