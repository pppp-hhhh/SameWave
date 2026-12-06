//! 三平台歌单读取、管理和通用列表渲染。

use super::account::kugou_error;
use crate::{render, PlaylistCommand};
use anyhow::{anyhow, Result};
use music_core::{Platform, PlatformId, Playlist, PlaylistDetail, Track};

/// 歌单命令：默认网易云网页版；酷狗与 QQ 支持完整读写。
pub async fn cmd_playlist(platform: &str, action: PlaylistCommand) -> Result<()> {
    match platform.trim().to_ascii_lowercase().as_str() {
        "netease" => cmd_playlist_netease(action).await,
        "kugou" => cmd_playlist_kugou(action).await,
        "qq" => cmd_playlist_qq(action).await,
        other => Err(anyhow!(
            "未知歌单平台: {other}（可用: netease | kugou | qq）"
        )),
    }
}

/// 网易云网页版歌单命令。
async fn cmd_playlist_netease(action: PlaylistCommand) -> Result<()> {
    let platform = music_adapter::netease::web::NeteaseWebPlatform::from_env()
        .map_err(|error| anyhow!("网易云网页版初始化失败: {error}"))?;

    match action {
        PlaylistCommand::Search {
            keyword,
            limit,
            offset,
        } => {
            let playlists = platform
                .search_playlists(&keyword, limit, offset)
                .await
                .map_err(|error| anyhow!("搜索歌单「{keyword}」失败: {error}"))?;
            render::header(&format!("歌单搜索: {keyword}"));
            if playlists.is_empty() {
                render::note("（没有结果）");
            } else {
                render_playlists(&playlists, offset);
            }
            println!();
        }
        PlaylistCommand::Show { id } => {
            let detail = platform
                .playlist_detail(&id)
                .await
                .map_err(|error| anyhow!("读取歌单 {id} 失败: {error}"))?;
            render_playlist_detail(&detail);
        }
        PlaylistCommand::Tracks { id, limit, offset } => {
            let tracks = platform
                .playlist_tracks(&id, offset, limit)
                .await
                .map_err(|error| anyhow!("读取歌单 {id} 曲目失败: {error}"))?;
            render::header(&format!("歌单曲目: {id}"));
            if tracks.is_empty() {
                render::note("（没有可显示的曲目）");
            } else {
                render_tracks(&tracks, offset);
            }
            println!();
        }
        PlaylistCommand::Mine { limit, offset } => {
            let playlists = platform
                .my_playlists(limit, offset)
                .await
                .map_err(|error| anyhow!("读取我的歌单失败: {error}"))?;
            render::header("我的网易云歌单");
            if playlists.is_empty() {
                render::note("（没有歌单；请先确认已登录）");
            } else {
                render_playlists(&playlists, offset);
            }
            println!();
        }
        PlaylistCommand::Square {
            cat,
            order,
            limit,
            offset,
        } => {
            if !matches!(order.as_str(), "hot" | "new") {
                return Err(anyhow!("歌单广场排序只支持 hot | new"));
            }
            let playlists = platform
                .playlist_square(&cat, &order, limit, offset)
                .await
                .map_err(|error| anyhow!("读取歌单广场失败: {error}"))?;
            render::header(&format!("歌单广场: {cat} / {order}"));
            if playlists.is_empty() {
                render::note("（没有结果）");
            } else {
                render_playlists(&playlists, offset);
            }
            println!();
        }
        PlaylistCommand::Toplist { limit } => {
            let playlists = platform
                .toplist()
                .await
                .map_err(|error| anyhow!("读取榜单列表失败: {error}"))?;
            render::header("网易云官方榜单");
            if playlists.is_empty() {
                render::note("（没有榜单）");
            } else {
                render_playlists(&playlists[..playlists.len().min(limit)], 0);
            }
            println!();
        }
        PlaylistCommand::Liked { limit, offset } => {
            let tracks = platform
                .liked_songs(offset, limit)
                .await
                .map_err(|error| anyhow!("读取我喜欢的音乐失败: {error}"))?;
            render::header("我喜欢的音乐");
            if tracks.is_empty() {
                render::note("（喜欢列表为空，或已到达末尾）");
            } else {
                render_tracks(&tracks, offset);
            }
            println!();
        }
        PlaylistCommand::Like { song_id } => {
            platform
                .set_track_liked(&song_id, true)
                .await
                .map_err(|error| anyhow!("为歌曲 {song_id} 点红心失败: {error}"))?;
            render::note(&format!("已为歌曲 {song_id} 点红心"));
        }
        PlaylistCommand::Unlike { song_id } => {
            platform
                .set_track_liked(&song_id, false)
                .await
                .map_err(|error| anyhow!("取消歌曲 {song_id} 红心失败: {error}"))?;
            render::note(&format!("已取消歌曲 {song_id} 的红心"));
        }
        PlaylistCommand::Create { name, private } => {
            let playlist = platform
                .create_playlist(&name, private)
                .await
                .map_err(|error| anyhow!("创建歌单失败: {error}"))?;
            render::header("创建歌单成功");
            render_playlists(std::slice::from_ref(&playlist), 0);
            println!();
        }
        PlaylistCommand::Rename { id, name } => {
            platform
                .rename_playlist(&id, &name)
                .await
                .map_err(|error| anyhow!("重命名歌单 {id} 失败: {error}"))?;
            render::note(&format!("歌单 {id} 已重命名为「{name}」"));
        }
        PlaylistCommand::Desc { id, text } => {
            platform
                .set_playlist_desc(&id, &text)
                .await
                .map_err(|error| anyhow!("修改歌单 {id} 描述失败: {error}"))?;
            render::note(&format!("歌单 {id} 的描述已更新"));
        }
        PlaylistCommand::Tags { id, tags } => {
            platform
                .set_playlist_tags(&id, &tags)
                .await
                .map_err(|error| anyhow!("修改歌单 {id} 标签失败: {error}"))?;
            render::note(&format!("歌单 {id} 的标签已更新: {}", tags.join(", ")));
        }
        PlaylistCommand::Add { id, song_ids } => {
            platform
                .add_playlist_tracks(&id, &song_ids)
                .await
                .map_err(|error| anyhow!("向歌单 {id} 添加歌曲失败: {error}"))?;
            render::note(&format!(
                "已向歌单 {id} 添加 {} 首歌曲: {}",
                song_ids.len(),
                song_ids.join(", ")
            ));
        }
        PlaylistCommand::Del { id, song_ids } => {
            platform
                .del_playlist_tracks(&id, &song_ids)
                .await
                .map_err(|error| anyhow!("从歌单 {id} 移除歌曲失败: {error}"))?;
            render::note(&format!(
                "已从歌单 {id} 移除 {} 首歌曲: {}",
                song_ids.len(),
                song_ids.join(", ")
            ));
        }
        PlaylistCommand::Delete { id, yes } => {
            if !yes {
                return Err(anyhow!(
                    "删除歌单不可撤销；确认后执行: music playlist delete {id} --yes"
                ));
            }
            platform
                .remove_playlist(&id)
                .await
                .map_err(|error| anyhow!("删除歌单 {id} 失败: {error}"))?;
            render::note(&format!("歌单 {id} 已删除"));
        }
        PlaylistCommand::Subscribe { id } => {
            platform
                .set_playlist_subscribed(&id, true)
                .await
                .map_err(|error| anyhow!("收藏歌单 {id} 失败: {error}"))?;
            render::note(&format!("已收藏歌单 {id}"));
        }
        PlaylistCommand::Unsubscribe { id } => {
            platform
                .set_playlist_subscribed(&id, false)
                .await
                .map_err(|error| anyhow!("取消收藏歌单 {id} 失败: {error}"))?;
            render::note(&format!("已取消收藏歌单 {id}"));
        }
    }
    Ok(())
}

/// QQ 歌单读取、广场/榜单与写操作。
async fn cmd_playlist_qq(action: PlaylistCommand) -> Result<()> {
    let platform = music_adapter::qq::live::QqLivePlatform::from_env()
        .map_err(|error| anyhow!("QQ 音乐初始化失败: {error}"))?;

    match action {
        PlaylistCommand::Search {
            keyword,
            limit,
            offset,
        } => {
            let playlists = platform
                .search_playlists(&keyword, limit, offset)
                .await
                .map_err(|error| anyhow!("搜索 QQ 歌单「{keyword}」失败: {error}"))?;
            render::header(&format!("QQ 歌单搜索: {keyword}"));
            if playlists.is_empty() {
                render::note("（没有结果）");
            } else {
                render_playlists(&playlists, offset);
            }
            println!();
        }
        PlaylistCommand::Show { id } => {
            let detail = platform
                .playlist_detail(&id)
                .await
                .map_err(|error| anyhow!("读取 QQ 歌单 {id} 失败: {error}"))?;
            render_playlist_detail(&detail);
        }
        PlaylistCommand::Tracks { id, limit, offset } => {
            let tracks = platform
                .playlist_tracks(&id, offset, limit)
                .await
                .map_err(|error| anyhow!("读取 QQ 歌单 {id} 曲目失败: {error}"))?;
            render::header(&format!("QQ 歌单曲目: {id}"));
            if tracks.is_empty() {
                render::note("（没有可显示的曲目）");
            } else {
                render_tracks(&tracks, offset);
            }
            println!();
        }
        PlaylistCommand::Mine { limit, offset } => {
            let playlists = platform
                .my_playlists(limit, offset)
                .await
                .map_err(|error| anyhow!("读取我的 QQ 歌单失败: {error}"))?;
            render::header("我的 QQ 音乐歌单");
            if playlists.is_empty() {
                render::note("（没有歌单；请先确认已登录）");
            } else {
                render_playlists(&playlists, offset);
            }
            println!();
        }
        PlaylistCommand::Square {
            cat,
            order,
            limit,
            offset,
        } => {
            if !matches!(order.as_str(), "hot" | "new") {
                return Err(anyhow!("歌单广场排序只支持 hot | new"));
            }
            if cat != "全部" || order != "hot" {
                render::note("QQ 社区歌单广场只有一条推荐流，分类/排序参数会被忽略");
            }
            let playlists = platform
                .playlist_square(limit, offset)
                .await
                .map_err(|error| anyhow!("读取 QQ 歌单广场失败: {error}"))?;
            render::header(&format!("QQ 歌单广场: {cat} / {order}"));
            if playlists.is_empty() {
                render::note("（没有结果）");
            } else {
                render_playlists(&playlists, offset);
            }
            println!();
        }
        PlaylistCommand::Toplist { limit } => {
            let playlists = platform
                .toplist()
                .await
                .map_err(|error| anyhow!("读取 QQ 榜单失败: {error}"))?;
            render::header("QQ 音乐官方榜单");
            if playlists.is_empty() {
                render::note("（没有榜单）");
            } else {
                render_playlists(&playlists[..playlists.len().min(limit)], 0);
            }
            println!();
        }
        PlaylistCommand::Liked { limit, offset } => {
            let tracks = platform
                .liked_songs(offset, limit)
                .await
                .map_err(|error| anyhow!("读取 QQ 我喜欢的音乐失败: {error}"))?;
            render::header("QQ 我喜欢的音乐");
            if tracks.is_empty() {
                render::note("（喜欢列表为空，或已到达末尾）");
            } else {
                render_tracks(&tracks, offset);
            }
            println!();
        }
        PlaylistCommand::Like { song_id } => {
            platform
                .set_track_liked(&song_id, true)
                .await
                .map_err(|error| anyhow!("为 QQ 歌曲 {song_id} 点红心失败: {error}"))?;
            render::note(&format!("已为 QQ 歌曲 {song_id} 点红心（songmid）"));
        }
        PlaylistCommand::Unlike { song_id } => {
            platform
                .set_track_liked(&song_id, false)
                .await
                .map_err(|error| anyhow!("取消 QQ 歌曲 {song_id} 红心失败: {error}"))?;
            render::note(&format!("已取消 QQ 歌曲 {song_id} 的红心（songmid）"));
        }
        PlaylistCommand::Create { name, private } => {
            let playlist = platform
                .create_playlist(&name, private)
                .await
                .map_err(|error| anyhow!("创建 QQ 歌单失败: {error}"))?;
            render::header("创建 QQ 歌单成功");
            render_playlists(std::slice::from_ref(&playlist), 0);
            println!();
        }
        PlaylistCommand::Rename { id, name } => {
            platform
                .rename_playlist(&id, &name)
                .await
                .map_err(|error| anyhow!("重命名 QQ 歌单 {id} 失败: {error}"))?;
            render::note(&format!("QQ 歌单 {id} 已重命名为「{name}」"));
        }
        PlaylistCommand::Desc { id, text } => {
            platform
                .set_playlist_desc(&id, &text)
                .await
                .map_err(|error| anyhow!("修改 QQ 歌单 {id} 描述失败: {error}"))?;
            render::note(&format!("QQ 歌单 {id} 的描述已更新"));
        }
        PlaylistCommand::Tags { id, tags } => {
            platform
                .set_playlist_tags(&id, &tags)
                .await
                .map_err(|error| anyhow!("修改 QQ 歌单 {id} 标签失败: {error}"))?;
            render::note(&format!(
                "QQ 歌单 {id} 的标签已更新: {}（可直接使用数字标签 ID）",
                tags.join(", ")
            ));
        }
        PlaylistCommand::Add { id, song_ids } => {
            platform
                .add_playlist_tracks(&id, &song_ids)
                .await
                .map_err(|error| anyhow!("向 QQ 歌单 {id} 添加歌曲失败: {error}"))?;
            render::note(&format!(
                "已向 QQ 歌单 {id} 添加 {} 首歌曲（songmid）: {}",
                song_ids.len(),
                song_ids.join(", ")
            ));
        }
        PlaylistCommand::Del { id, song_ids } => {
            platform
                .del_playlist_tracks(&id, &song_ids)
                .await
                .map_err(|error| anyhow!("从 QQ 歌单 {id} 移除歌曲失败: {error}"))?;
            render::note(&format!(
                "已从 QQ 歌单 {id} 移除 {} 首歌曲（songmid）: {}",
                song_ids.len(),
                song_ids.join(", ")
            ));
        }
        PlaylistCommand::Delete { id, yes } => {
            if !yes {
                return Err(anyhow!(
                    "删除 QQ 歌单不可撤销；确认后执行: music playlist -p qq delete {id} --yes"
                ));
            }
            platform
                .remove_playlist(&id)
                .await
                .map_err(|error| anyhow!("删除 QQ 歌单 {id} 失败: {error}"))?;
            render::note(&format!("QQ 歌单 {id} 已删除"));
        }
        PlaylistCommand::Subscribe { id } => {
            platform
                .set_playlist_subscribed(&id, true)
                .await
                .map_err(|error| anyhow!("收藏 QQ 歌单 {id} 失败: {error}"))?;
            render::note(&format!("已收藏 QQ 歌单 {id}"));
        }
        PlaylistCommand::Unsubscribe { id } => {
            platform
                .set_playlist_subscribed(&id, false)
                .await
                .map_err(|error| anyhow!("取消收藏 QQ 歌单 {id} 失败: {error}"))?;
            render::note(&format!("已取消收藏 QQ 歌单 {id}"));
        }
    }
    Ok(())
}

/// 酷狗歌单读取、广场/榜单与写操作。
async fn cmd_playlist_kugou(action: PlaylistCommand) -> Result<()> {
    let platform = music_adapter::kugou::live::KugouLivePlatform::from_env()
        .map_err(|error| anyhow!("酷狗初始化失败: {error}"))?;

    match action {
        PlaylistCommand::Search {
            keyword,
            limit,
            offset,
        } => {
            let playlists = platform
                .search_playlists(&keyword, limit, offset)
                .await
                .map_err(|error| anyhow!("搜索酷狗歌单「{keyword}」失败: {error}"))?;
            render::header(&format!("酷狗歌单搜索: {keyword}"));
            if playlists.is_empty() {
                render::note("（没有结果）");
            } else {
                render_playlists(&playlists, offset);
            }
            println!();
        }
        PlaylistCommand::Show { id } => {
            let detail = platform
                .playlist_detail(&id)
                .await
                .map_err(|error| anyhow!("读取酷狗歌单 {id} 失败: {error}"))?;
            render_playlist_detail(&detail);
        }
        PlaylistCommand::Tracks { id, limit, offset } => {
            let tracks = platform
                .playlist_tracks(&id, offset, limit)
                .await
                .map_err(|error| anyhow!("读取酷狗歌单 {id} 曲目失败: {error}"))?;
            render::header(&format!("酷狗歌单曲目: {id}"));
            if tracks.is_empty() {
                render::note("（没有可显示的曲目）");
            } else {
                render_tracks(&tracks, offset);
            }
            println!();
        }
        PlaylistCommand::Mine { limit, offset } => {
            let playlists = platform
                .my_playlists(limit, offset)
                .await
                .map_err(|error| kugou_error("读取我的酷狗歌单失败", error))?;
            render::header("我的酷狗歌单");
            if playlists.is_empty() {
                render::note("（没有歌单；请先确认已登录）");
            } else {
                render_playlists(&playlists, offset);
            }
            println!();
        }
        PlaylistCommand::Square {
            cat,
            order,
            limit,
            offset,
        } => {
            let playlists = platform
                .playlist_square(&cat, &order, limit, offset)
                .await
                .map_err(|error| anyhow!("读取酷狗歌单广场失败: {error}"))?;
            render::header(&format!("酷狗歌单广场: {cat} / {order}"));
            if playlists.is_empty() {
                render::note("（没有结果）");
            } else {
                render_playlists(&playlists, offset);
            }
            println!();
        }
        PlaylistCommand::Toplist { limit } => {
            let playlists = platform
                .toplist()
                .await
                .map_err(|error| anyhow!("读取酷狗榜单失败: {error}"))?;
            render::header("酷狗官方榜单");
            if playlists.is_empty() {
                render::note("（没有榜单）");
            } else {
                render_playlists(&playlists[..playlists.len().min(limit)], 0);
            }
            println!();
        }
        PlaylistCommand::Create { name, private } => {
            let playlist = platform
                .create_playlist(&name, private)
                .await
                .map_err(|error| kugou_error("创建酷狗歌单失败", error))?;
            render::header("创建酷狗歌单成功");
            render_playlists(std::slice::from_ref(&playlist), 0);
            println!();
        }
        PlaylistCommand::Rename { id, name } => {
            platform
                .rename_playlist(&id, &name)
                .await
                .map_err(|error| kugou_error("重命名酷狗歌单失败", error))?;
            render::note(&format!("酷狗歌单 {id} 已重命名为「{name}」"));
        }
        PlaylistCommand::Desc { id, text } => {
            platform
                .set_playlist_desc(&id, &text)
                .await
                .map_err(|error| kugou_error("修改酷狗歌单描述失败", error))?;
            render::note(&format!("酷狗歌单 {id} 的描述已更新"));
        }
        PlaylistCommand::Tags { id, tags } => {
            platform
                .set_playlist_tags(&id, &tags)
                .await
                .map_err(|error| kugou_error("修改酷狗歌单标签失败", error))?;
            render::note(&format!("酷狗歌单 {id} 的标签已更新: {}", tags.join(", ")));
        }
        PlaylistCommand::Add { id, song_ids } => {
            platform
                .add_playlist_tracks(&id, &song_ids)
                .await
                .map_err(|error| kugou_error("向酷狗歌单添加歌曲失败", error))?;
            render::note(&format!(
                "已向酷狗歌单 {id} 添加 {} 首歌曲: {}",
                song_ids.len(),
                song_ids.join(", ")
            ));
        }
        PlaylistCommand::Del { id, song_ids } => {
            platform
                .del_playlist_tracks(&id, &song_ids)
                .await
                .map_err(|error| kugou_error("从酷狗歌单移除歌曲失败", error))?;
            render::note(&format!(
                "已从酷狗歌单 {id} 移除 {} 首歌曲: {}",
                song_ids.len(),
                song_ids.join(", ")
            ));
        }
        PlaylistCommand::Delete { id, yes } => {
            if !yes {
                return Err(anyhow!(
                    "删除酷狗歌单不可撤销；确认后执行: music playlist -p kugou delete {id} --yes"
                ));
            }
            platform
                .remove_playlist(&id)
                .await
                .map_err(|error| kugou_error("删除酷狗歌单失败", error))?;
            render::note(&format!("酷狗歌单 {id} 已删除"));
        }
        PlaylistCommand::Subscribe { id } => {
            platform
                .set_playlist_subscribed(&id, true)
                .await
                .map_err(|error| kugou_error("收藏酷狗歌单失败", error))?;
            render::note(&format!("已收藏酷狗歌单 {id}"));
        }
        PlaylistCommand::Unsubscribe { id } => {
            platform
                .set_playlist_subscribed(&id, false)
                .await
                .map_err(|error| kugou_error("取消收藏酷狗歌单失败", error))?;
            render::note(&format!("已取消收藏酷狗歌单 {id}"));
        }
        PlaylistCommand::Liked { .. }
        | PlaylistCommand::Like { .. }
        | PlaylistCommand::Unlike { .. } => {
            return Err(anyhow!("酷狗红心与喜欢列表尚未接入"));
        }
    }
    Ok(())
}

fn render_playlist_detail(detail: &PlaylistDetail) {
    let playlist = &detail.playlist;
    render::header(&format!("歌单: {}", playlist.title));
    println!("  id:      {}", playlist.playlist_id);
    println!(
        "  创建者:  {}",
        playlist.creator.as_deref().unwrap_or("未知")
    );
    if let Some(creator_id) = &detail.creator_id {
        println!("  用户 id: {creator_id}");
    }
    println!(
        "  曲目数:  {}",
        playlist
            .track_count
            .map(|count| count.to_string())
            .unwrap_or_else(|| detail.track_ids.len().to_string())
    );
    if let Some(play_count) = detail.play_count {
        println!("  播放量:  {play_count}");
    }
    println!("  已收藏:  {}", if detail.subscribed { "是" } else { "否" });
    println!("  私密:    {}", if detail.is_private { "是" } else { "否" });
    if let Some(cover) = &playlist.cover_url {
        println!("  封面:    {cover}");
    }
    if !detail.tags.is_empty() {
        println!("  标签:    {}", detail.tags.join(", "));
    }
    if let Some(desc) = &detail.description {
        println!("  描述:    {desc}");
    }

    if !detail.tracks.is_empty() {
        render::header("详情预览");
        render_tracks(&detail.tracks, 0);
        let platform_flag = match playlist.source {
            PlatformId::QQ => " --platform qq",
            PlatformId::Kugou => " --platform kugou",
            _ => "",
        };
        render::note(&format!(
            "查看完整曲目: music playlist tracks {}{platform_flag}",
            playlist.playlist_id
        ));
    }
    println!();
}

pub(super) fn render_playlists(playlists: &[Playlist], offset: usize) {
    for (index, playlist) in playlists.iter().enumerate() {
        let creator = playlist.creator.as_deref().unwrap_or("未知");
        let count = playlist
            .track_count
            .map(|count| format!("{count} 首"))
            .unwrap_or_else(|| "曲目未知".into());
        println!(
            "  {:>3}. {}  [{}]  {}  id={}",
            offset + index + 1,
            playlist.title,
            count,
            creator,
            playlist.playlist_id
        );
    }
}

pub(super) fn render_tracks(tracks: &[Track], offset: usize) {
    for (index, track) in tracks.iter().enumerate() {
        println!(
            "  {:>3}. {} - {}  [{}]  id={}",
            offset + index + 1,
            track.title,
            track.artist_names(),
            render::format_duration(track.duration_secs),
            track.source_id
        );
    }
}
