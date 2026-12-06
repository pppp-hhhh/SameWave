//! 网易云网页版歌曲评论。
//!
//! 直连 `GET /api/v1/resource/comments/R_SO_4_<song_id>`。同一响应里同时
//! 返回 `hotComments` 与 `comments`；`hotComments` 不受 `limit` 约束，这里
//! 统一按调用方要求的条数截断。

use super::client::{ensure_ok, WebClient};
use super::dto::CommentsResponse;
use super::map;
use music_core::{Comment, CommentSort, PlatformError};

pub const ENDPOINT_COMMENTS: &str = "/api/v1/resource/comments/R_SO_4_";

pub fn build_params(limit: usize, offset: usize) -> Vec<(String, String)> {
    vec![
        ("limit".to_string(), limit.to_string()),
        ("offset".to_string(), offset.to_string()),
    ]
}

pub async fn fetch(
    client: &WebClient,
    song_id: &str,
    sort: CommentSort,
    limit: usize,
) -> Result<Vec<Comment>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }

    let path = format!("{ENDPOINT_COMMENTS}{song_id}");
    let response: CommentsResponse = client.get_json(&path, &build_params(limit, 0)).await?;
    ensure_ok(response.code, &response.message)?;

    let items = match sort {
        CommentSort::Hot => response.hot_comments,
        CommentSort::New => response.comments,
    };
    Ok(items
        .into_iter()
        .filter_map(|item| map::comment_from_web(item, song_id))
        .take(limit)
        .collect())
}
