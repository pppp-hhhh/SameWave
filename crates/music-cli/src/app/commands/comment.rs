//! QQ 歌曲评论写操作。
//!
//! 写接口必须登录；未登录时由平台层在发请求前返回 `Unauthorized`。
//! 这里只做命令编排，不读取或打印 Cookie。

use crate::{render, CommentCommand};
use anyhow::{anyhow, Result};
use music_core::{Platform, PlatformId, SearchCategory, SearchHit, SearchQuery, Track};

pub async fn cmd_comment(action: CommentCommand) -> Result<()> {
    match action {
        CommentCommand::Post {
            keyword,
            content,
            pick,
            platform,
        } => {
            ensure_qq(&platform)?;
            let keyword = keyword.trim();
            if keyword.is_empty() {
                return Err(anyhow!("搜索关键词不能为空"));
            }
            if pick == 0 {
                return Err(anyhow!("--pick 从 1 开始"));
            }
            if content.trim().is_empty() {
                return Err(anyhow!("--content 不能为空"));
            }

            let qq = qq_platform()?;
            let track = search_track(&qq, keyword, pick).await?;
            let comment_id = qq
                .post_comment(&track, &content)
                .await
                .map_err(|error| anyhow!("发表 QQ 评论失败: {error}"))?;

            render::header("发表评论成功");
            println!("  歌曲: {} - {}", track.title, track.artist_names());
            println!("  评论 ID: {comment_id}");
            println!();
        }
        CommentCommand::Delete {
            comment_id,
            platform,
        } => {
            ensure_qq(&platform)?;
            qq_platform()?
                .delete_comment(&comment_id)
                .await
                .map_err(|error| anyhow!("删除 QQ 评论失败: {error}"))?;
            render::note(&format!("已删除评论 {comment_id}"));
        }
        CommentCommand::Like {
            comment_id,
            undo,
            platform,
        } => {
            ensure_qq(&platform)?;
            qq_platform()?
                .set_comment_liked(&comment_id, !undo)
                .await
                .map_err(|error| anyhow!("操作 QQ 评论点赞失败: {error}"))?;
            if undo {
                render::note(&format!("已取消评论 {comment_id} 的赞"));
            } else {
                render::note(&format!("已点赞评论 {comment_id}"));
            }
        }
    }
    Ok(())
}

fn ensure_qq(platform: &str) -> Result<()> {
    let id = platform
        .trim()
        .parse::<PlatformId>()
        .map_err(|error| anyhow!(error))?;
    if id != PlatformId::QQ {
        return Err(anyhow!("评论写操作目前仅支持 QQ（-p qq）"));
    }
    Ok(())
}

fn qq_platform() -> Result<music_adapter::qq::live::QqLivePlatform> {
    music_adapter::qq::live::QqLivePlatform::from_env()
        .map_err(|error| anyhow!("QQ 音乐初始化失败: {error}"))
}

async fn search_track(
    qq: &music_adapter::qq::live::QqLivePlatform,
    keyword: &str,
    pick: usize,
) -> Result<Track> {
    let query = SearchQuery::new(keyword, SearchCategory::Song, pick.max(10));
    let hits = qq
        .search(&query)
        .await
        .map_err(|error| anyhow!("QQ 搜索失败: {error}"))?;
    let tracks: Vec<Track> = hits
        .into_iter()
        .filter_map(|hit| match hit {
            SearchHit::Track(track) => Some(track),
            _ => None,
        })
        .collect();
    let count = tracks.len();
    tracks
        .into_iter()
        .nth(pick - 1)
        .ok_or_else(|| anyhow!("QQ 只返回 {count} 条结果，无法选择第 {pick} 首"))
}
