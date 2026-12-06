//! 个人账号资料查询与渲染。

use super::login::netease_web_platform;
use super::playlist::render_tracks;
use crate::render;
use anyhow::{anyhow, Result};
use music_core::{Account, PlatformError, VipStatus};

#[derive(Debug, Default, Clone, Copy)]
pub struct AccountOptions {
    pub history: Option<usize>,
    pub cloud: Option<usize>,
    pub follows: Option<usize>,
    pub fans: Option<usize>,
}

/// 个人账号资料、会员状态与歌单统计。
pub async fn cmd_account(platform: &str, options: AccountOptions) -> Result<()> {
    match platform.trim().to_ascii_lowercase().as_str() {
        "netease" => {
            if options.history.is_some()
                || options.cloud.is_some()
                || options.follows.is_some()
                || options.fans.is_some()
            {
                return Err(anyhow!("--history/--cloud/--follows/--fans 目前仅支持酷狗"));
            }
            let platform = netease_web_platform()?;
            let account = platform
                .account()
                .await
                .map_err(|error| anyhow!("读取网易云账号失败: {error}"))?;
            render_account(&account);
            Ok(())
        }
        "qq" => {
            if options.history.is_some()
                || options.cloud.is_some()
                || options.follows.is_some()
                || options.fans.is_some()
            {
                return Err(anyhow!("--history/--cloud/--follows/--fans 目前仅支持酷狗"));
            }
            let platform = music_adapter::qq::live::QqLivePlatform::from_env()
                .map_err(|error| anyhow!("QQ 音乐初始化失败: {error}"))?;
            let account = platform
                .account()
                .await
                .map_err(|error| anyhow!("读取 QQ 账号失败: {error}"))?;
            render_account(&account);
            Ok(())
        }
        "kugou" => {
            let platform = music_adapter::kugou::live::KugouLivePlatform::from_env()
                .map_err(|error| anyhow!("酷狗初始化失败: {error}"))?;
            let account = platform
                .account()
                .await
                .map_err(|error| kugou_error("读取酷狗账号失败", error))?;
            render_account(&account);
            if account.vip == VipStatus::Unknown {
                render::note(
                    "会员状态未能在线刷新；如登录已过期，请运行 music login kugou 重新扫码。",
                );
            }
            match platform.user_profile().await {
                Ok(profile) => render_kugou_profile(&profile),
                Err(error) => render::warn(&format!("扩展资料读取失败: {error}")),
            }
            if let Some(limit) = options.history {
                let tracks = platform
                    .listening_history(limit)
                    .await
                    .map_err(|error| kugou_error("读取听歌历史失败", error))?;
                render::header("酷狗听歌历史");
                if tracks.is_empty() {
                    render::note("（没有记录）");
                } else {
                    render_tracks(&tracks, 0);
                }
                println!();
            }
            if let Some(limit) = options.cloud {
                let tracks = platform
                    .cloud_tracks(limit)
                    .await
                    .map_err(|error| kugou_error("读取云盘失败", error))?;
                render::header("酷狗云盘");
                if tracks.is_empty() {
                    render::note("（云盘为空）");
                } else {
                    render_tracks(&tracks, 0);
                }
                println!();
            }
            if let Some(limit) = options.follows {
                let (artists, _) = platform
                    .followed_artists(1)
                    .await
                    .map_err(|error| kugou_error("读取关注歌手失败", error))?;
                render::header("酷狗关注歌手");
                if artists.is_empty() {
                    render::note("（没有关注歌手）");
                } else {
                    for (index, artist) in artists.iter().take(limit).enumerate() {
                        println!(
                            "  {:>2}. {}  [{}]",
                            index + 1,
                            artist.name,
                            artist.artist_id
                        );
                    }
                }
                println!();
            }
            if let Some(limit) = options.fans {
                let users = platform
                    .followers(limit)
                    .await
                    .map_err(|error| kugou_error("读取粉丝失败", error))?;
                render::header("酷狗粉丝");
                if users.is_empty() {
                    render::note("（没有粉丝）");
                } else {
                    for (index, user) in users.iter().enumerate() {
                        println!("  {:>2}. {}  [{}]", index + 1, user.nickname, user.user_id);
                    }
                }
                println!();
            }
            Ok(())
        }
        other => Err(anyhow!(
            "未知账号平台: {other}（当前支持: netease | kugou | qq）"
        )),
    }
}

fn render_kugou_profile(profile: &music_adapter::kugou::live::UserProfile) {
    render::header("酷狗账号资料");
    if let Some(level) = profile.level {
        println!("  等级:       Lv.{level}");
    }
    if let Some(signature) = &profile.signature {
        println!("  个性签名:   {signature}");
    }
    for (label, value) in [
        ("关注", profile.follow_count),
        ("粉丝", profile.fans_count),
        ("关注歌手", profile.followed_artist_count),
    ] {
        println!(
            "  {label}:       {}",
            value
                .map(|value| value.to_string())
                .unwrap_or_else(|| "未知".into())
        );
    }
    println!();
}

pub(super) fn kugou_error(context: &str, error: PlatformError) -> anyhow::Error {
    match error {
        PlatformError::Unauthorized { .. } => {
            anyhow!("{context}: {error}。请运行 music login kugou 重新扫码登录")
        }
        other => anyhow!("{context}: {other}"),
    }
}

fn render_account(account: &Account) {
    render::header(&format!("{}个人账号", account.source.display_name()));
    println!("  昵称:       {}", account.nickname);
    println!("  用户 ID:    {}", account.user_id);
    println!("  会员:       {}", vip_label(account.vip));
    println!(
        "  歌单数:     {}",
        account
            .playlist_count
            .map(|count| count.to_string())
            .unwrap_or_else(|| "未知".into())
    );
    println!(
        "  我喜欢:     {} 首",
        account
            .liked_count
            .map(|count| count.to_string())
            .unwrap_or_else(|| "未知".into())
    );
    println!(
        "  关注歌手:   {}",
        account
            .followed_artist_count
            .map(|count| count.to_string())
            .unwrap_or_else(|| "未知".into())
    );
    if let Some(avatar) = &account.avatar_url {
        println!("  头像:       {avatar}");
    }
    println!();
}

fn vip_label(vip: VipStatus) -> &'static str {
    match vip {
        VipStatus::Vip => "VIP",
        VipStatus::None => "非会员",
        VipStatus::Unknown => "未知",
    }
}
