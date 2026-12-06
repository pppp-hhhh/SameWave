//! 酷狗歌曲评论（只读）。
//!
//! 评论池以 `mixsongid` 为键；这里先取歌曲详情补 id，再拉评论。
//! 评论内容只用于本地展示，不缓存、不转发。

use super::client::{value_i64, KugouClient};
use super::config::LiveConfig;
use super::detail;
use super::extract;
use super::ID;
use music_core::{Comment, CommentSort, PlatformError, Track};
use serde_json::Value;
use std::collections::BTreeMap;

pub const ENDPOINT: &str = "/mcomment/v1/cmtlist";

pub async fn fetch(
    client: &KugouClient,
    config: &LiveConfig,
    track: &Track,
    sort: CommentSort,
    limit: usize,
) -> Result<Vec<Comment>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let meta = detail::song(client, config, track).await?;
    let mixsongid = detail::mixsongid(client, config, &meta).await?;

    let mut params = BTreeMap::from([
        ("ver".to_string(), "6".to_string()),
        ("mixsongid".to_string(), mixsongid.clone()),
        ("need_show_image".to_string(), "1".to_string()),
        ("p".to_string(), "1".to_string()),
        ("pagesize".to_string(), limit.min(100).to_string()),
        ("show_classify".to_string(), "1".to_string()),
        ("show_hotword_list".to_string(), "1".to_string()),
        ("extdata".to_string(), "0".to_string()),
        (
            "sort".to_string(),
            if sort == CommentSort::New { "2" } else { "1" }.to_string(),
        ),
    ]);
    // 评论池的公开 `code` 是接口约定的固定值，不属于签名材料。
    params.insert(
        "code".to_string(),
        "fc4be23b4e972707f36b8a828a93ba8a".to_string(),
    );

    let envelope = client.post(ENDPOINT, params, &Value::Null, None).await?;
    let payload = envelope.payload();
    let mut comments = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for object in extract::objects(&payload) {
        let value = Value::Object(object.clone());
        let Some(id) = extract::text(&value, &["id", "comment_id", "cid", "tid"]) else {
            continue;
        };
        if !seen.insert(id.clone()) {
            continue;
        }
        let content = extract::text(&value, &["content", "comment", "text"])
            .unwrap_or_default()
            .trim()
            .to_string();
        if content.is_empty() {
            continue;
        }
        comments.push(Comment {
            source: ID,
            comment_id: id,
            target_id: mixsongid.clone(),
            user_name: extract::text(&value, &["nickname", "user_name", "username", "nick"])
                .unwrap_or_else(|| "酷狗用户".into()),
            avatar_url: extract::cover_url(
                &value,
                &["user_pic", "avatar", "user_avatar", "headimg"],
            ),
            content,
            liked_count: extract::integer(
                &value,
                &["like_count", "liked_count", "praise_count", "like_num"],
            )
            .and_then(|value| u32::try_from(value).ok())
            .unwrap_or(0),
            time_ms: comment_time(&value),
            reply_to: extract::text(&value, &["reply_user", "reply_nickname", "to_user"]),
            attached: None,
        });
        if comments.len() >= limit {
            break;
        }
    }
    Ok(comments)
}

fn comment_time(value: &Value) -> u64 {
    if let Some(ms) = extract::timestamp_ms(
        value,
        &["addtime", "create_time", "time", "ctime", "add_time"],
    ) {
        return ms;
    }
    value
        .as_object()
        .and_then(|map| {
            ["addtime", "create_time", "time", "ctime"]
                .iter()
                .find_map(|key| map.get(*key))
        })
        .and_then(value_i64)
        .map(|value| {
            if value < 10_000_000_000 {
                value.saturating_mul(1000) as u64
            } else {
                value as u64
            }
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_flexible_comment_shape() {
        let value = json!({
            "id": "c1",
            "content": "好听",
            "nickname": "小明",
            "like_count": "7",
            "addtime": 1700000000
        });
        assert!(extract::text(&value, &["id"]).is_some());
    }
}
