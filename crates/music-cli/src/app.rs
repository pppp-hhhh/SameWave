//! CLI 命令共享能力与领域模块入口。
//!
//! 平台注册、搜索顺序、单平台筛选等跨命令能力留在这里；具体命令实现放在
//! `commands/` 下，按登录、歌单、媒体、播放、本地等边界拆分。

mod commands;

use crate::render;
use anyhow::{anyhow, Result};
use futures::future::join_all;
use music_adapter::build_platforms_with_overrides;
use music_core::{Platform, PlatformId, Quality, SearchCategory, SearchHit, SearchQuery};
use std::collections::HashMap;

pub(crate) use commands::*;

pub(crate) type Platforms = HashMap<PlatformId, Box<dyn Platform>>;

pub(crate) fn parse_platform(s: &str) -> Result<PlatformId> {
    s.parse::<PlatformId>().map_err(|e| anyhow!(e))
}

pub(crate) fn parse_quality(s: &str) -> Result<Quality> {
    Quality::parse(s)
        .ok_or_else(|| {
            anyhow!(
                "未知音质: {s}（可用: 128k|320k|flac|flac24bit|hires|viper_atmos|viper_clear|viper_tape|dsd）"
            )
        })
}

pub(crate) fn require_keyword(keyword: &str) -> Result<&str> {
    let keyword = keyword.trim();
    if keyword.is_empty() {
        return Err(anyhow!("搜索关键词不能为空"));
    }
    Ok(keyword)
}

fn parse_category(s: &str) -> Result<SearchCategory> {
    SearchCategory::parse(s)
        .ok_or_else(|| anyhow!("未知分类: {s}（可用: song|album|artist|playlist|mv|lyric）"))
}

pub(crate) fn default_order() -> Vec<PlatformId> {
    vec![PlatformId::Netease, PlatformId::Kugou, PlatformId::QQ]
}

pub(crate) fn order_with_first(first: PlatformId) -> Vec<PlatformId> {
    let mut v = vec![first];
    v.extend(default_order().into_iter().filter(|p| *p != first));
    v
}

/// 解析搜索/播放的平台范围。
///
/// `only` 是硬过滤，只保留一个平台；`from` 只调整首选顺序。
/// 两者同时指定且不一致时直接报错，避免用户以为发生了换源。
pub(crate) fn platform_order(
    only: Option<PlatformId>,
    from: Option<PlatformId>,
) -> Result<Vec<PlatformId>> {
    match (only, from) {
        (Some(only), Some(from)) if only != from => Err(anyhow!(
            "--only 与 --from 冲突：{} ≠ {}",
            only.display_name(),
            from.display_name()
        )),
        (Some(only), _) => Ok(vec![only]),
        (None, Some(from)) => Ok(order_with_first(from)),
        (None, None) => Ok(default_order()),
    }
}

fn ensure_platform_enabled(platforms: &Platforms, id: PlatformId) -> Result<()> {
    if platforms.contains_key(&id) {
        return Ok(());
    }
    Err(anyhow!("{} 未注册适配器", id.display_name()))
}

async fn select_hit<T, F>(
    platforms: &Platforms,
    order: &[PlatformId],
    keyword: &str,
    category: SearchCategory,
    pick: usize,
    extract: F,
) -> Result<(PlatformId, T)>
where
    F: Fn(SearchHit) -> Option<T>,
{
    for id in order {
        let Some(platform) = platforms.get(id) else {
            continue;
        };
        let query = SearchQuery::new(keyword, category, pick.max(10));
        let hits = match platform.search(&query).await {
            Ok(hits) => hits,
            Err(error) if order.len() == 1 => {
                return Err(anyhow!("{} 搜索失败: {error}", id.display_name()));
            }
            Err(error) => {
                render::warn(&format!("{} 搜索失败: {error}", id.display_name()));
                continue;
            }
        };
        let items: Vec<T> = hits.into_iter().filter_map(|hit| extract(hit)).collect();
        let count = items.len();
        match items.into_iter().nth(pick - 1) {
            Some(item) => return Ok((*id, item)),
            None if order.len() == 1 => {
                return Err(anyhow!(
                    "{} 只返回 {} 条结果，无法选择第 {pick} 条",
                    id.display_name(),
                    count
                ));
            }
            None => render::note(&format!(
                "{} 只返回 {} 条结果，换下一个平台",
                id.display_name(),
                count
            )),
        }
    }
    Err(anyhow!("未搜到: {keyword}"))
}

/// 构造真实平台注册表。
///
/// 网易云固定网页版，QQ 社区 Web，酷狗公开接口默认注册。
/// 酷狗在签名材料齐全时由适配器自动切到社区网关；不会回落到模拟数据。
pub(crate) fn platforms_for(_kugou_live: bool) -> Result<Platforms> {
    let netease: Box<dyn Platform> = Box::new(
        music_adapter::netease::web::NeteaseWebPlatform::from_env()
            .map_err(|error| anyhow!("网易云网页版初始化失败: {error}"))?,
    );

    let qq: Box<dyn Platform> = Box::new(
        music_adapter::qq::live::QqLivePlatform::from_env()
            .map_err(|error| anyhow!("QQ 社区接口初始化失败: {error}"))?,
    );

    let config = music_adapter::kugou::live::LiveConfig::from_env()
        .map_err(|error| anyhow!("酷狗配置读取失败: {error}"))?;
    let kugou: Box<dyn Platform> = Box::new(
        music_adapter::kugou::live::KugouLivePlatform::new(config)
            .map_err(|error| anyhow!("酷狗接口初始化失败: {error}"))?,
    );

    Ok(build_platforms_with_overrides(
        Some(netease),
        Some(qq),
        Some(kugou),
    ))
}

/// 三平台并发分类搜索。
pub(crate) async fn search_all(
    platforms: &Platforms,
    order: &[PlatformId],
    query: &SearchQuery,
) -> Vec<(PlatformId, Result<Vec<SearchHit>>)> {
    let futs = order.iter().filter_map(|id| {
        platforms.get(id).map(|p| async move {
            let r = p.search(query).await.map_err(|e| anyhow!(e.to_string()));
            (*id, r)
        })
    });

    join_all(futs).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_core::{Availability, LoginMethodKind, Track};

    fn track(id: &str) -> Track {
        Track {
            source: PlatformId::Kugou,
            source_id: id.into(),
            title: id.into(),
            artists: Vec::new(),
            album: None,
            duration_secs: 0,
            cover_url: None,
            credits: Default::default(),
        }
    }

    #[test]
    fn empty_keyword_is_rejected() {
        assert!(require_keyword("").is_err());
        assert!(require_keyword("   ").is_err());
        assert_eq!(require_keyword(" 晴天 ").expect("应保留关键词"), "晴天");
    }

    #[test]
    fn only_restricts_platform_order_to_one_platform() {
        assert_eq!(
            platform_order(Some(PlatformId::Netease), None).expect("单平台过滤应有效"),
            vec![PlatformId::Netease]
        );
        assert_eq!(
            platform_order(Some(PlatformId::QQ), Some(PlatformId::QQ))
                .expect("相同平台应允许同时指定"),
            vec![PlatformId::QQ]
        );
    }

    #[test]
    fn only_and_from_conflict_when_platforms_differ() {
        let error = platform_order(Some(PlatformId::Netease), Some(PlatformId::QQ))
            .expect_err("不同平台应报冲突");
        assert!(error.to_string().contains("--only 与 --from 冲突"));
        assert!(error.to_string().contains("网易云音乐"));
        assert!(error.to_string().contains("QQ音乐"));
    }

    #[test]
    fn from_keeps_all_platforms_but_moves_preferred_first() {
        assert_eq!(
            platform_order(None, Some(PlatformId::QQ)).expect("首选平台应有效"),
            vec![PlatformId::QQ, PlatformId::Netease, PlatformId::Kugou]
        );
        assert_eq!(
            platform_order(None, None).expect("默认顺序应有效"),
            default_order()
        );
    }

    #[test]
    fn picker_prefers_full_source_and_falls_back_to_preview() {
        let mut preview_only = PlaybackPicker::default();
        assert!(!preview_only.offer(track("preview"), Availability::Preview { seconds: 30 }));
        let (chosen, availability, is_preview) = preview_only.finish().expect("应有试听兜底");
        assert_eq!(chosen.source_id, "preview");
        assert!(is_preview);
        assert!(matches!(
            availability,
            Availability::Preview { seconds: 30 }
        ));

        let mut with_full = PlaybackPicker::default();
        with_full.offer(track("preview"), Availability::Preview { seconds: 30 });
        assert!(with_full.offer(track("full"), Availability::Playable));
        let (chosen, _, is_preview) = with_full.finish().expect("应选完整源");
        assert_eq!(chosen.source_id, "full");
        assert!(!is_preview);
    }

    #[test]
    fn formats_netease_publish_timestamp_in_utc8() {
        assert_eq!(format_publish_time(1_466_697_600_007), "2016-06-24");
        assert_eq!(format_publish_time(0), "1970-01-01");
    }

    #[test]
    fn login_method_defaults_to_available_and_accepts_netease_passwords() {
        let default = resolve_login_method(PlatformId::Netease, None).expect("默认登录方式应可用");
        assert_eq!(
            default.id,
            music_adapter::netease::auth::LOGIN_METHOD_WEB_QR
        );

        let mobile = resolve_login_method(
            PlatformId::Netease,
            Some(music_adapter::netease::auth::LOGIN_METHOD_MOBILE_PASSWORD),
        )
        .expect("手机号密码应可执行");
        assert_eq!(mobile.kind, LoginMethodKind::MobilePassword);
        assert!(mobile.is_available());

        let unknown = resolve_login_method(PlatformId::QQ, Some("not-a-login-method"))
            .expect_err("未知登录方式应报错");
        assert!(unknown.to_string().contains("没有登录方式"));
    }

    #[test]
    fn every_platform_declares_available_session_import() {
        for id in PlatformId::all() {
            let method =
                resolve_login_method(id, Some(import_method_id(id))).expect("会话导入方式应可用");
            assert_eq!(method.kind, LoginMethodKind::ImportedCookie);
            assert!(method.is_available());
        }
    }

    #[tokio::test]
    async fn cookie_import_method_requires_payload() {
        let error = cmd_login(
            "qq",
            LoginOptions {
                method: Some(music_adapter::qq::auth::LOGIN_METHOD_COOKIE_IMPORT.into()),
                ..LoginOptions::default()
            },
        )
        .await
        .expect_err("没有输入时不应进入网络校验");
        assert!(error.to_string().contains("--input-file"));
        assert!(error.to_string().contains("--input-stdin"));
    }
}
