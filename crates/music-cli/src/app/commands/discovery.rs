//! 推荐流、电台与搜索建议命令。

use super::super::{parse_platform, platforms_for};
use super::playlist::{render_playlists, render_tracks};
use crate::{render, RadioCommand, RecommendCommand};
use anyhow::{anyhow, Result};
use music_core::{PlatformId, Radio};

/// 推荐流：每日推荐、私人 FM、推荐歌单。
pub async fn cmd_recommend(platform: &str, action: RecommendCommand) -> Result<()> {
    let id = parse_platform(platform)?;
    let platforms = platforms_for(false)?;
    let platform = platforms
        .get(&id)
        .ok_or_else(|| anyhow!("{} 未注册适配器", id.display_name()))?;

    match action {
        RecommendCommand::Daily { limit } => {
            let tracks = platform
                .daily_recommendations(limit)
                .await
                .map_err(|error| anyhow!("读取每日推荐失败: {error}"))?;
            render::header("每日推荐");
            if tracks.is_empty() {
                render::note("（没有推荐；请确认已登录且账号可用）");
            } else {
                render_tracks(&tracks, 0);
            }
            println!();
        }
        RecommendCommand::Fm { limit } => {
            let tracks = platform
                .personal_fm(limit)
                .await
                .map_err(|error| anyhow!("读取私人 FM 失败: {error}"))?;
            render::header("私人 FM");
            if tracks.is_empty() {
                render::note("（没有推荐；请确认已登录且账号可用）");
            } else {
                render_tracks(&tracks, 0);
            }
            println!();
        }
        RecommendCommand::Playlists { limit, offset } => {
            let playlists = platform
                .recommended_playlists(limit, offset)
                .await
                .map_err(|error| anyhow!("读取推荐歌单失败: {error}"))?;
            render::header("推荐歌单");
            if playlists.is_empty() {
                render::note("（没有推荐歌单）");
            } else {
                render_playlists(&playlists, offset);
            }
            println!();
        }
        RecommendCommand::Scene {
            scene_id,
            module_id,
            tag,
            limit,
        } => {
            if id != PlatformId::Kugou {
                return Err(anyhow!("场景音乐目前仅支持酷狗（-p kugou）"));
            }
            let kugou = music_adapter::kugou::live::KugouLivePlatform::from_env()
                .map_err(|error| anyhow!("酷狗初始化失败: {error}"))?;
            let tracks = kugou
                .scene_tracks(&scene_id, module_id.as_deref(), tag.as_deref(), limit)
                .await
                .map_err(|error| anyhow!("读取场景音乐失败: {error}"))?;
            render::header(&format!("场景音乐: {scene_id}"));
            if tracks.is_empty() {
                render::note("（没有可显示的曲目）");
            } else {
                render_tracks(&tracks, 0);
            }
            println!();
        }
    }
    Ok(())
}

/// 音乐电台列表与曲目。
pub async fn cmd_radio(platform: &str, action: RadioCommand) -> Result<()> {
    let platform_id = parse_platform(platform)?;
    let platforms = platforms_for(false)?;
    let platform = platforms
        .get(&platform_id)
        .ok_or_else(|| anyhow!("{} 未注册适配器", platform_id.display_name()))?;

    match action {
        RadioCommand::List { limit } => {
            let radios = platform
                .radios(limit)
                .await
                .map_err(|error| anyhow!("读取电台列表失败: {error}"))?;
            render::header("音乐电台");
            if radios.is_empty() {
                render::note("（没有电台）");
            } else {
                render_radios(&radios);
            }
            println!();
        }
        RadioCommand::Tracks { id, limit } => {
            let tracks = platform
                .radio_tracks(&id, limit)
                .await
                .map_err(|error| anyhow!("读取电台 {id} 曲目失败: {error}"))?;
            render::header(&format!("电台曲目: {id}"));
            if tracks.is_empty() {
                render::note("（没有可显示的曲目）");
            } else {
                render_tracks(&tracks, 0);
            }
            println!();
        }
        RadioCommand::LongAudio { limit } => {
            match platform_id {
                PlatformId::Kugou => {
                    let kugou = music_adapter::kugou::live::KugouLivePlatform::from_env()
                        .map_err(|error| anyhow!("酷狗初始化失败: {error}"))?;
                    let playlists = kugou
                        .long_audio_playlists(limit)
                        .await
                        .map_err(|error| anyhow!("读取长音频列表失败: {error}"))?;
                    render::header("酷狗长音频");
                    if playlists.is_empty() {
                        render::note("（没有可显示的长音频）");
                    } else {
                        render_playlists(&playlists, 0);
                    }
                }
                PlatformId::QQ => {
                    let podcasts = platform
                        .podcasts(limit)
                        .await
                        .map_err(|error| anyhow!("读取 QQ 长音频列表失败: {error}"))?;
                    render::header("QQ 长音频 / 播客");
                    if podcasts.is_empty() {
                        render::note("（没有可显示的长音频）");
                    } else {
                        render_radios(&podcasts);
                    }
                }
                other => {
                    return Err(anyhow!(
                        "长音频目前支持酷狗与 QQ，不支持 {}",
                        other.display_name()
                    ))
                }
            }
            println!();
        }
        RadioCommand::LongAudioTracks { id, limit } => {
            if platform_id == PlatformId::QQ {
                let tracks = platform
                    .podcast_tracks(&id, limit)
                    .await
                    .map_err(|error| anyhow!("读取 QQ 长音频 {id} 节目失败: {error}"))?;
                render::header(&format!("QQ 长音频节目: {id}"));
                if tracks.is_empty() {
                    render::note("（没有可显示的节目）");
                } else {
                    render_tracks(&tracks, 0);
                }
                println!();
            } else {
                return Err(anyhow!("长音频节目目前仅支持 QQ（-p qq）"));
            }
        }
    }
    Ok(())
}

/// 搜索建议与热搜。
pub async fn cmd_suggest(
    platform: &str,
    keyword: Option<&str>,
    hot: bool,
    default: bool,
    limit: usize,
) -> Result<()> {
    let id = parse_platform(platform)?;
    let platforms = platforms_for(false)?;
    let platform = platforms
        .get(&id)
        .ok_or_else(|| anyhow!("{} 未注册适配器", id.display_name()))?;

    if default {
        if id != PlatformId::Kugou {
            return Err(anyhow!("默认搜索词目前仅支持酷狗（-p kugou）"));
        }
        let kugou = music_adapter::kugou::live::KugouLivePlatform::from_env()
            .map_err(|error| anyhow!("酷狗初始化失败: {error}"))?;
        let word = kugou
            .default_search_keyword()
            .await
            .map_err(|error| anyhow!("读取默认搜索词失败: {error}"))?;
        render::header("默认搜索词");
        match word {
            Some(word) => println!("  {word}"),
            None => render::note("（上游没有返回默认词）"),
        }
        println!();
        return Ok(());
    }

    if hot {
        let words = platform
            .hot_searches(limit)
            .await
            .map_err(|error| anyhow!("读取热搜失败: {error}"))?;
        render::header("热搜");
        if words.is_empty() {
            render::note("（没有热搜）");
        } else {
            for (index, word) in words.iter().enumerate() {
                println!("  {:>2}. {}", index + 1, word);
            }
        }
        println!();
        return Ok(());
    }

    let keyword = keyword
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| anyhow!("请输入关键词，或使用 --hot 查看热搜"))?;
    let hints = platform
        .search_suggestions(keyword, limit)
        .await
        .map_err(|error| anyhow!("读取搜索建议失败: {error}"))?;
    render::header(&format!("搜索建议: {keyword}"));
    if hints.is_empty() {
        render::note("（没有建议）");
    } else {
        for (index, hint) in hints.iter().enumerate() {
            println!("  {:>2}. {}", index + 1, hint);
        }
    }
    println!();
    Ok(())
}

fn render_radios(radios: &[Radio]) {
    for (index, radio) in radios.iter().enumerate() {
        let description = radio.description.as_deref().unwrap_or("");
        if description.is_empty() {
            println!("  {:>3}. {}  id={}", index + 1, radio.name, radio.radio_id);
        } else {
            println!(
                "  {:>3}. {}  {}  id={}",
                index + 1,
                radio.name,
                description,
                radio.radio_id
            );
        }
    }
}
