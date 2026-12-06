//! 平台状态、分类对照与酷狗设备/签名材料命令。

use super::super::{default_order, platforms_for};
use crate::{render, KugouDeviceCommand, KugouSaltCommand};
use anyhow::{anyhow, Result};
use music_adapter::category_matrix_of;
use music_core::{PlatformId, SearchCategory};

pub async fn cmd_sources(kugou_live: bool) -> Result<()> {
    let platforms = platforms_for(kugou_live)?;
    render::header("平台状态");
    render::note("网易云：网页版真实接入已启用（匿名可搜索，登录后可播放更多曲目）");
    render::note("QQ：社区 Web 接口已启用");
    let gateway_ready =
        music_adapter::kugou::live::salt_status().is_ok_and(|status| status.gateway());
    if gateway_ready {
        render::note("酷狗：社区网关已启用（签名材料已就绪）");
    } else if kugou_live {
        render::note("酷狗：公开接口默认可用；签名材料缺失时不会请求网关");
    } else {
        render::note("酷狗：公开接口默认启用（匿名搜索/歌词/免费曲取流）");
    }
    if !gateway_ready {
        render::note(
            "酷狗网关签名材料缺失：运行 `music kugou-salt sync` 可写入 Keychain 并启用网关。",
        );
    }

    for id in default_order()
        .into_iter()
        .filter(|id| platforms.contains_key(id))
    {
        match platforms.get(&id) {
            Some(p) => match p.status().await {
                Ok(st) => render::status_line(id, &st),
                Err(e) => {
                    render::status_line(id, &music_core::PlatformStatus::LoggedOut);
                    render::warn(&format!("状态查询失败: {e}"));
                }
            },
            None => {}
        }
    }

    println!();
    Ok(())
}

/// 展示三平台的官方搜索分类对照表。
pub async fn cmd_categories(kugou_live: bool) -> Result<()> {
    render::header("官方搜索分类对照");

    let platforms = platforms_for(kugou_live)?;
    let matrix = category_matrix_of(&platforms);

    println!(
        "  {:<8} {:<12} {:<12} {:<12}",
        "统一分类", "网易云", "酷狗", "QQ音乐"
    );
    println!("  {}", "-".repeat(52));

    for cat in SearchCategory::all() {
        let cell = |id: PlatformId| {
            matrix
                .iter()
                .find(|(platform, _)| *platform == id)
                .and_then(|(_, supports)| {
                    supports
                        .iter()
                        .find(|support| support.category == cat)
                        .map(|support| support.platform_param.to_string())
                })
                .unwrap_or_else(|| "-".to_string())
        };
        println!(
            "  {:<12} {:<14} {:<14} {:<14}",
            cat.display_name(),
            cell(PlatformId::Netease),
            cell(PlatformId::Kugou),
            cell(PlatformId::QQ),
        );
    }

    println!();
    render::note("各平台官方接口与参数：");
    for (id, supports) in &matrix {
        println!("  {}", render::platform_tag(*id));
        for s in supports {
            println!(
                "    {:<8} {:<10} {}",
                s.category.display_name(),
                s.platform_param,
                s.note
            );
        }
    }
    println!();
    Ok(())
}

/// 酷狗签名材料同步与状态查看。
pub async fn cmd_kugou_salt(action: KugouSaltCommand) -> Result<()> {
    use music_adapter::kugou::live::{salt_status, sync_kugou_salts};

    match action {
        KugouSaltCommand::Sync { source, force } => {
            render::header("酷狗签名材料同步");
            render::note("材料只写入 macOS Keychain，不写仓库或日志。");
            let report = sync_kugou_salts(source.as_deref(), force)
                .await
                .map_err(|error| anyhow!("同步失败: {error}"))?;
            if report.skipped {
                render::note("三项材料已齐全，未重新获取；加 --force 可强制刷新。");
            } else {
                render::note("已写入 Keychain：登录、网关、取流 key 三项。");
                render::note(&format!("来源: {}", report.source));
            }
        }
        KugouSaltCommand::Status => {
            let status = salt_status().map_err(|error| anyhow!("读取状态失败: {error}"))?;
            render::header("酷狗签名材料状态");
            render::note(&format!("登录签名材料: {}", configured(status.login)));
            render::note(&format!("网关签名材料: {}", configured(status.sign)));
            render::note(&format!(
                "取流 key 签名材料: {}",
                configured(status.url_key)
            ));
            if !status.all() {
                render::note("缺少材料时运行 `music kugou-salt sync` 自动获取。");
            }
        }
    }
    Ok(())
}

fn configured(value: bool) -> &'static str {
    if value {
        "已配置"
    } else {
        "缺失"
    }
}

/// 酷狗设备注册与状态查看。
pub async fn cmd_kugou_device(action: KugouDeviceCommand) -> Result<()> {
    use music_adapter::kugou::live::{load_session, register_device, salt_status};

    match action {
        KugouDeviceCommand::Register => {
            render::header("酷狗设备注册");
            render::note("调用官方设备注册接口，只刷新 dfid；不会伪造 SSA 或风控结果。");
            let report = register_device()
                .await
                .map_err(|error| anyhow!("设备注册失败: {error}"))?;
            render::note("已注册设备，新的 dfid 已写回登录会话。");
            render::note(&format!("dfid: {}", report.masked_dfid()));
            render::note("若取流仍提示需要验证，说明还需通过酷狗的 SSA 二次验证；本次不会绕过。");
        }
        KugouDeviceCommand::Status => {
            let session = load_session();
            let salts = salt_status().map_err(|error| anyhow!("读取签名材料状态失败: {error}"))?;
            render::header("酷狗设备状态");
            match &session {
                Some(session) => {
                    render::note(&format!(
                        "登录会话: 已登录（{}）",
                        session.nickname.as_deref().unwrap_or("未命名")
                    ));
                    render::note(&format!(
                        "dfid: {}",
                        session.dfid.as_deref().map_or("缺失", presence)
                    ));
                    render::note(&format!(
                        "mid: {}",
                        session.mid.as_deref().map_or("缺失", presence)
                    ));
                    render::note(&format!(
                        "uuid: {}",
                        session.uuid.as_deref().map_or("缺失", presence)
                    ));
                }
                None => render::note("登录会话: 未找到"),
            }
            render::note(&format!("网关签名材料: {}", configured(salts.sign)));
            render::note(&format!("取流 key 材料: {}", configured(salts.url_key)));
            render::note(
                "设备注册只刷新 dfid，不会绕过 SSA；状态缺失时先运行 `music login kugou`。",
            );
        }
    }
    Ok(())
}

fn presence(value: &str) -> &'static str {
    if value.trim().is_empty() || value == "-" {
        "缺失"
    } else {
        "已配置"
    }
}
