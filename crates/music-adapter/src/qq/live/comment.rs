//! QQ 社区 Web 歌曲评论。
//!
//! 只读：`music.globalComment.CommentRead / GetHotCommentList` 与
//! `GetNewCommentList`。业务 ID 必须使用数字 `song_id`，不能传 songmid。

use super::client::{comm, QqClient};
use crate::qq::ID;
use music_core::{Comment, CommentSort, PlatformError};
use serde_json::{json, Value};

pub const MODULE: &str = "music.globalComment.CommentRead";
pub const METHOD_HOT: &str = "GetHotCommentList";
pub const METHOD_NEW: &str = "GetNewCommentList";
pub const BIZ_TYPE_SONG: i64 = 1;
pub const BIZ_SUB_TYPE_SONG: i64 = 2;

pub fn envelope(client: &QqClient, song_id: i64, sort: CommentSort, limit: usize) -> Value {
    let method = match sort {
        CommentSort::Hot => METHOD_HOT,
        CommentSort::New => METHOD_NEW,
    };
    let mut param = json!({
        "BizType": BIZ_TYPE_SONG,
        "BizSubType": BIZ_SUB_TYPE_SONG,
        "BizId": song_id.to_string(),
        "PageSize": limit,
        "PageNum": 0,
        "LastCommentSeqNo": "",
        "PicEnable": 1,
        "AudioEnable": 1
    });
    if sort == CommentSort::Hot {
        param["HotType"] = json!(1);
        param["WithAirborne"] = json!(0);
    } else {
        param["HashTagID"] = json!("");
        param["SelfSeeEnable"] = json!(1);
    }

    json!({
        "comm": comm(&client.config().auth),
        "req_0": {
            "module": MODULE,
            "method": method,
            "param": param
        }
    })
}

pub async fn fetch(
    client: &QqClient,
    song_id: i64,
    sort: CommentSort,
    limit: usize,
) -> Result<Vec<Comment>, PlatformError> {
    let value = client.post(&envelope(client, song_id, sort, limit)).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    let data = block.get("data").unwrap_or(block);
    Ok(parse_comments(data, song_id, limit))
}

fn parse_comments(data: &Value, song_id: i64, limit: usize) -> Vec<Comment> {
    let Some(items) = comment_array(data) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| parse_comment(item, song_id))
        .take(limit)
        .collect()
}

fn comment_array(data: &Value) -> Option<&Vec<Value>> {
    for pointer in [
        "/CommentList/Comments",
        "/comments",
        "/Comments",
        "/CommentList",
    ] {
        match data.pointer(pointer) {
            Some(Value::Array(items)) => return Some(items),
            Some(Value::Object(map)) => {
                if let Some(Value::Array(items)) = map.get("Comments") {
                    return Some(items);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_comment(item: &Value, song_id: i64) -> Option<Comment> {
    let comment_id = string_field(item, &["CmId", "cmid"])?;
    let content = string_field(item, &["Content", "content"])?
        .trim()
        .to_string();
    if content.is_empty() {
        return None;
    }
    let user_name =
        string_field(item, &["Nick", "nick", "UserName"]).unwrap_or_else(|| "QQ音乐用户".into());
    let avatar_url = string_field(item, &["Avatar", "avatar"]);
    let liked_count = integer_field(item, &["PraiseNum", "praiseNum", "LikeCount"])
        .unwrap_or(0)
        .clamp(0, u32::MAX as i64) as u32;
    let raw_time = integer_field(item, &["PubTime", "pubTime", "CreateTime"]).unwrap_or(0);
    let time_ms = if raw_time > 0 && raw_time < 10_000_000_000 {
        (raw_time as u64) * 1000
    } else {
        raw_time.max(0) as u64
    };
    let reply_to = string_field(item, &["ReplyTo", "replyTo"]);

    Some(Comment {
        source: ID,
        comment_id,
        target_id: song_id.to_string(),
        user_name,
        avatar_url,
        content,
        liked_count,
        time_ms,
        reply_to,
        attached: None,
    })
}

fn string_field(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        let value = value.get(*key)?;
        match value {
            Value::String(text) => {
                let text = text.trim();
                (!text.is_empty()).then(|| text.to_string())
            }
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        }
    })
}

fn integer_field(value: &Value, keys: &[&str]) -> Option<i64> {
    keys.iter().find_map(|key| {
        let value = value.get(*key)?;
        match value {
            Value::Number(number) => number.as_i64(),
            Value::String(text) => text.trim().parse().ok(),
            _ => None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_comment_fields_and_seconds_timestamp() {
        let data = json!({
            "CommentList": {
                "Comments": [{
                    "CmId": "c1",
                    "Nick": "小明",
                    "Avatar": "https://example.invalid/a.jpg",
                    "Content": "好听",
                    "PraiseNum": 7,
                    "PubTime": 1700000000
                }]
            }
        });

        let comments = parse_comments(&data, 42, 10);
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].comment_id, "c1");
        assert_eq!(comments[0].target_id, "42");
        assert_eq!(comments[0].liked_count, 7);
        assert_eq!(comments[0].time_ms, 1_700_000_000_000);
    }
}
