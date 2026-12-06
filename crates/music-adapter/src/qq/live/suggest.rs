//! QQ 社区 Web 搜索建议与热搜。
//!
//! - 搜索建议：`music.smartboxCgi.SmartBoxCgi/GetSmartBoxResult`；
//! - 热搜：`music.musicsearch.HotkeyService/GetHotkeyForQQMusicMobile`。
//!
//! 两个接口匿名可用；结果只返回纯文本，供 CLI/TUI 直接展示。

use super::client::{comm, QqClient};
use super::dto::{HotKeyData, SmartBoxData};
use crate::qq::ID;
use music_core::PlatformError;
use serde_json::{json, Value};

pub const SMARTBOX_MODULE: &str = "music.smartboxCgi.SmartBoxCgi";
pub const SMARTBOX_METHOD: &str = "GetSmartBoxResult";
pub const HOTKEY_MODULE: &str = "music.musicsearch.HotkeyService";
pub const HOTKEY_METHOD: &str = "GetHotkeyForQQMusicMobile";

/// 输入联想。返回去重后的提示文本。
pub async fn suggestions(
    client: &QqClient,
    keyword: &str,
    limit: usize,
) -> Result<Vec<String>, PlatformError> {
    let keyword = keyword.trim();
    if keyword.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }

    let body = json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": SMARTBOX_MODULE,
            "method": SMARTBOX_METHOD,
            "param": {
                "search_id": super::search::search_id(),
                "query": keyword,
                "num_per_page": limit,
                "page_idx": 0
            }
        }
    });
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    let data: SmartBoxData =
        serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("搜索建议结构异常: {error}"),
        })?;

    let mut hints = Vec::new();
    for item in data.items {
        let hint = item.hint.trim();
        if hint.is_empty() {
            continue;
        }
        if !hints.iter().any(|existing| existing == hint) {
            hints.push(hint.to_string());
        }
        if hints.len() >= limit {
            break;
        }
    }
    Ok(hints)
}

/// 热搜词。
pub async fn hot_searches(client: &QqClient, limit: usize) -> Result<Vec<String>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }

    let body = json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": HOTKEY_MODULE,
            "method": HOTKEY_METHOD,
            "param": {
                "search_id": super::search::search_id()
            }
        }
    });
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").cloned().unwrap_or(Value::Null);
    let data: HotKeyData =
        serde_json::from_value(data).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("热搜结构异常: {error}"),
        })?;

    Ok(data
        .vec_hotkey
        .into_iter()
        .map(|item| item.query.trim().to_string())
        .filter(|query| !query.is_empty())
        .take(limit)
        .collect())
}
