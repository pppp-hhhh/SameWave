//! QQ 社区 Web 歌曲评论。
//!
//! 只读：`music.globalComment.CommentRead / GetHotCommentList` 与
//! `GetNewCommentList`。业务 ID 必须使用数字 `song_id`，不能传 songmid。
//!
//! 写操作走旧版 H5 GET：
//! - 发评论 / 删除评论：`fcg_global_comment_h5.fcg`，`cmd=1` / `cmd=3`；
//! - 点赞 / 取消赞：`fcg_global_comment_praise_h5.fcg`，`cmd=1` / `cmd=2`。
//!
//! 旧 H5 路由不需要 zzc/ag-1 签名。未登录一律在发请求前返回
//! `Unauthorized`；写接口的 `code=1000` 同样按未登录处理。

use super::client::{comm, QqClient};
use crate::qq::ID;
use music_core::{Comment, CommentSort, PlatformError};
use serde_json::{json, Value};

pub const MODULE: &str = "music.globalComment.CommentRead";
pub const METHOD_HOT: &str = "GetHotCommentList";
pub const METHOD_NEW: &str = "GetNewCommentList";
pub const BIZ_TYPE_SONG: i64 = 1;
pub const BIZ_SUB_TYPE_SONG: i64 = 2;
pub const MAX_CONTENT_CHARS: usize = 300;

pub const CMD_ADD: &str = "1";
pub const CMD_DELETE: &str = "3";
pub const CMD_LIKE: &str = "1";
pub const CMD_UNLIKE: &str = "2";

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

/// 发表评论，返回新评论 ID。
pub async fn add(client: &QqClient, song_id: i64, content: &str) -> Result<String, PlatformError> {
    ensure_write_login(client)?;
    if song_id <= 0 {
        return Err(PlatformError::bad_response(ID, "数字 song_id 必须大于 0"));
    }
    let content = content.trim();
    if content.is_empty() {
        return Err(PlatformError::bad_response(ID, "评论内容不能为空"));
    }
    if content.chars().count() > MAX_CONTENT_CHARS {
        return Err(PlatformError::bad_response(
            ID,
            format!("评论内容最多 {MAX_CONTENT_CHARS} 字"),
        ));
    }

    let mut params = base_write_params(client, CMD_ADD);
    params.extend([
        ("reqtype".into(), "2".into()),
        ("biztype".into(), BIZ_TYPE_SONG.to_string()),
        ("topid".into(), song_id.to_string()),
        ("content".into(), content.to_string()),
    ]);
    let value = client
        .get_json(&client.config().comment_endpoint, &params)
        .await?;
    ensure_write_result(&value)?;

    added_comment_id(&value)
        .ok_or_else(|| PlatformError::bad_response(ID, "评论发送成功但响应缺少 newcommentid"))
}

/// 删除自己的评论。
pub async fn delete(client: &QqClient, comment_id: &str) -> Result<(), PlatformError> {
    ensure_write_login(client)?;
    let comment_id = numeric_id(comment_id, "评论 ID")?;

    let mut params = base_write_params(client, CMD_DELETE);
    params.push(("commentid".into(), comment_id));
    let value = client
        .get_json(&client.config().comment_endpoint, &params)
        .await?;
    ensure_write_result(&value)
}

/// 点赞 / 取消赞。
pub async fn set_liked(
    client: &QqClient,
    comment_id: &str,
    liked: bool,
) -> Result<(), PlatformError> {
    ensure_write_login(client)?;
    let comment_id = numeric_id(comment_id, "评论 ID")?;

    let mut params = base_write_params(client, if liked { CMD_LIKE } else { CMD_UNLIKE });
    params.extend([
        ("reqtype".into(), "2".into()),
        ("commentid".into(), comment_id),
    ]);
    let value = client
        .get_json(&client.config().comment_praise_endpoint, &params)
        .await?;
    ensure_write_result(&value)
}

fn base_write_params(client: &QqClient, cmd: &str) -> Vec<(String, String)> {
    let auth = &client.config().auth;
    vec![
        ("g_tk".into(), auth.g_tk().to_string()),
        ("loginUin".into(), auth.uin_or_zero()),
        ("hostUin".into(), "0".into()),
        ("format".into(), "json".into()),
        ("inCharset".into(), "utf8".into()),
        ("outCharset".into(), "GB2312".into()),
        ("cmd".into(), cmd.into()),
    ]
}

fn ensure_write_login(client: &QqClient) -> Result<(), PlatformError> {
    if client.config().auth.is_logged_in() {
        Ok(())
    } else {
        Err(PlatformError::Unauthorized { platform: ID })
    }
}

fn numeric_id(value: &str, label: &str) -> Result<String, PlatformError> {
    let value = value.trim();
    if value.is_empty() || !value.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(PlatformError::bad_response(
            ID,
            format!("{label} 必须是数字: {value}"),
        ));
    }
    Ok(value.to_string())
}

/// 检查 H5 写接口的返回码。兼容根级 `code` 与 `result.code`。
fn ensure_write_result(value: &Value) -> Result<(), PlatformError> {
    let codes = [
        code_from(value, "code"),
        value
            .get("result")
            .and_then(|result| code_from(result, "code")),
    ];
    let codes: Vec<i64> = codes.into_iter().flatten().collect();
    if codes.is_empty() {
        return Err(PlatformError::bad_response(ID, "评论写接口响应缺少 code"));
    }
    let Some(code) = codes.iter().copied().find(|code| *code != 0) else {
        return Ok(());
    };

    let message = value
        .get("msg")
        .and_then(Value::as_str)
        .or_else(|| {
            value
                .get("result")
                .and_then(|result| result.get("msg"))
                .and_then(Value::as_str)
        })
        .unwrap_or("评论写操作失败");
    Err(super::error::map_code(code, message))
}

fn code_from(value: &Value, key: &str) -> Option<i64> {
    match value.get(key)? {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn added_comment_id(value: &Value) -> Option<String> {
    for key in ["newcommentid", "newCommentId", "commentid"] {
        if let Some(id) = value.get(key) {
            let text = match id {
                Value::String(text) => text.trim().to_string(),
                Value::Number(number) => number.to_string(),
                _ => continue,
            };
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    value
        .get("result")
        .and_then(|result| result.get("newcommentid"))
        .and_then(|id| match id {
            Value::String(text) => Some(text.trim().to_string()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        })
        .filter(|id| !id.is_empty())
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
