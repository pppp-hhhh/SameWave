//! 登录会话管理：导入、校验续存、刷新与登出。
//!
//! CLI 与 TUI 共用这里的实现。所有返回值只包含脱敏后的说明，
//! 不打印 Cookie、token、设备标识或密码。

use anyhow::{anyhow, Result};
use music_core::{Platform, PlatformId};
use std::path::PathBuf;

pub(crate) struct SessionReport {
    pub title: String,
    pub lines: Vec<String>,
}

impl SessionReport {
    #[cfg(test)]
    pub(crate) fn message(&self) -> String {
        if self.lines.is_empty() {
            self.title.clone()
        } else {
            format!("{}：{}", self.title, self.lines.join("；"))
        }
    }
}

pub(crate) struct ClearReport {
    pub removed: bool,
    pub path: Option<PathBuf>,
}

/// 导入一份已导出的 Cookie / 会话 JSON，并在保存前校验登录态。
pub(crate) async fn import_session(id: PlatformId, payload: &str) -> Result<SessionReport> {
    match id {
        PlatformId::Netease => import_netease_cookie(payload).await,
        PlatformId::QQ => import_qq_cookie(payload).await,
        PlatformId::Kugou => import_kugou_session(payload),
        PlatformId::Local => Err(anyhow!("本地音乐不需要登录")),
    }
}

/// 刷新或复核本地登录态。
///
/// 酷狗与 QQ 会走真实票据刷新；网易云网页版没有可交换的 refresh token，
/// 这里做的是在线复核并续存响应里刷新过的 Cookie。
pub(crate) async fn refresh_session(id: PlatformId) -> Result<SessionReport> {
    match id {
        PlatformId::Netease => refresh_netease().await,
        PlatformId::QQ => refresh_qq().await,
        PlatformId::Kugou => refresh_kugou().await,
        PlatformId::Local => Err(anyhow!("本地音乐没有登录会话")),
    }
}

/// 删除本地会话文件。上游 token 可能仍有效，直到自然过期或重新授权。
pub(crate) fn clear_session(id: PlatformId) -> Result<ClearReport> {
    match id {
        PlatformId::Netease => {
            let platform = music_adapter::netease::web::NeteaseWebPlatform::from_env()
                .map_err(|error| anyhow!("网易云网页版初始化失败: {error}"))?;
            let path = platform
                .clear_session()
                .map_err(|error| anyhow!("删除网易云会话失败: {error}"))?;
            Ok(ClearReport {
                removed: path.is_some(),
                path,
            })
        }
        PlatformId::QQ => {
            let client = music_adapter::qq::live::QqLoginClient::from_env()
                .map_err(|error| anyhow!("QQ 登录初始化失败: {error}"))?;
            let path = client
                .clear_session()
                .map_err(|error| anyhow!("删除 QQ 会话失败: {error}"))?;
            Ok(ClearReport {
                removed: path.is_some(),
                path,
            })
        }
        PlatformId::Kugou => {
            let removed = music_adapter::kugou::live::clear_session()
                .map_err(|error| anyhow!("删除酷狗会话失败: {error}"))?;
            Ok(ClearReport {
                removed,
                path: None,
            })
        }
        PlatformId::Local => Ok(ClearReport {
            removed: false,
            path: None,
        }),
    }
}

async fn import_netease_cookie(payload: &str) -> Result<SessionReport> {
    let header = music_adapter::utils::cookie_header(payload)
        .ok_or_else(|| anyhow!("没有从输入中解析出 Cookie"))?;
    let platform = music_adapter::netease::web::NeteaseWebPlatform::from_cookie(header)
        .map_err(|error| anyhow!("网易云网页版初始化失败: {error}"))?;

    let status = platform
        .status()
        .await
        .map_err(|error| anyhow!("校验网易云登录态失败: {error}"))?;
    ensure_imported_login(PlatformId::Netease, &status)?;
    platform
        .save_session()
        .map_err(|error| anyhow!("保存网易云会话失败: {error}"))?;

    Ok(SessionReport {
        title: "网易云 Cookie 已导入".into(),
        lines: vec![
            status.describe(),
            "会话已保存到用户配置目录（权限 0600）".into(),
        ],
    })
}

async fn import_qq_cookie(payload: &str) -> Result<SessionReport> {
    use music_adapter::qq::live::{QqLiveConfig, QqLivePlatform, QqLoginClient};

    let header = music_adapter::utils::cookie_header(payload)
        .ok_or_else(|| anyhow!("没有从输入中解析出 Cookie"))?;
    let login_client =
        QqLoginClient::from_env().map_err(|error| anyhow!("QQ 登录初始化失败: {error}"))?;
    let auth = login_client
        .import_cookie(&header)
        .map_err(|error| anyhow!("QQ Cookie 校验失败: {error}"))?;

    let config = QqLiveConfig {
        auth: auth.clone(),
        ..QqLiveConfig::from_env()
    };
    let platform =
        QqLivePlatform::new(config).map_err(|error| anyhow!("QQ 平台初始化失败: {error}"))?;
    let status = platform
        .status()
        .await
        .map_err(|error| anyhow!("校验 QQ 登录态失败: {error}"))?;
    ensure_imported_login(PlatformId::QQ, &status)?;

    login_client
        .save_session(&auth)
        .map_err(|error| anyhow!("保存 QQ 会话失败: {error}"))?;
    Ok(SessionReport {
        title: "QQ 音乐 Cookie 已导入".into(),
        lines: vec![
            status.describe(),
            "会话已保存到用户配置目录（权限 0600）".into(),
        ],
    })
}

fn import_kugou_session(payload: &str) -> Result<SessionReport> {
    let session = music_adapter::kugou::live::import_session(payload)
        .map_err(|error| anyhow!("酷狗会话校验失败: {error}"))?;
    music_adapter::kugou::live::save_session(&session)
        .map_err(|error| anyhow!("保存酷狗会话失败: {error}"))?;

    Ok(SessionReport {
        title: "酷狗登录会话已导入".into(),
        lines: vec![
            format!("账号: {}", session.nickname.as_deref().unwrap_or("未命名")),
            "token 将在下次真实请求时确认；会话文件权限为 0600".into(),
        ],
    })
}

async fn refresh_netease() -> Result<SessionReport> {
    let platform = music_adapter::netease::web::NeteaseWebPlatform::from_env()
        .map_err(|error| anyhow!("网易云网页版初始化失败: {error}"))?;
    if platform.cookie_count() == 0 {
        return Err(anyhow!(
            "本地没有网易云 Cookie，请先运行 music login netease"
        ));
    }
    let status = platform
        .status()
        .await
        .map_err(|error| anyhow!("复核网易云登录态失败: {error}"))?;
    ensure_refreshable(PlatformId::Netease, &status)?;
    platform
        .save_session()
        .map_err(|error| anyhow!("续存网易云会话失败: {error}"))?;

    Ok(SessionReport {
        title: "网易云登录态已复核并续存".into(),
        lines: vec![
            status.describe(),
            "网页 Cookie 没有 refresh token；如已过期请重新扫码或导入".into(),
        ],
    })
}

async fn refresh_qq() -> Result<SessionReport> {
    use music_adapter::qq::live::{QqLiveConfig, QqLivePlatform};

    let config = QqLiveConfig::from_env();
    if !config.auth.is_logged_in() {
        return Err(anyhow!("本地没有 QQ 登录会话，请先运行 music login qq"));
    }
    let platform =
        QqLivePlatform::new(config).map_err(|error| anyhow!("QQ 平台初始化失败: {error}"))?;
    platform
        .refresh_auth()
        .await
        .map_err(|error| anyhow!("QQ 票据刷新失败: {error}"))?;
    let status = platform
        .status()
        .await
        .map_err(|error| anyhow!("复核 QQ 登录态失败: {error}"))?;
    ensure_refreshable(PlatformId::QQ, &status)?;

    Ok(SessionReport {
        title: "QQ 登录态已刷新".into(),
        lines: vec![
            status.describe(),
            "新票据已写回本地会话（权限 0600）；QQ 扫码与微信登录均可自动续期".into(),
        ],
    })
}

async fn refresh_kugou() -> Result<SessionReport> {
    ensure_kugou_login_salt().await?;
    let login = music_adapter::kugou::live::KugouQrLogin::from_env()
        .map_err(|error| anyhow!("酷狗登录初始化失败: {error}"))?;
    let session = login
        .refresh_session()
        .await
        .map_err(|error| anyhow!("酷狗 token 刷新失败: {error}"))?;

    Ok(SessionReport {
        title: "酷狗登录态已刷新".into(),
        lines: vec![format!(
            "{}（userid {}）",
            session.nickname.as_deref().unwrap_or("酷狗用户"),
            session.userid.as_deref().unwrap_or("未知")
        )],
    })
}

async fn ensure_kugou_login_salt() -> Result<()> {
    use music_adapter::kugou::live::{auto_sync_kugou_salts, login_sign_salt, Need};

    if login_sign_salt()
        .map_err(|error| anyhow!("读取酷狗登录签名材料失败: {error}"))?
        .is_some()
    {
        return Ok(());
    }

    match auto_sync_kugou_salts(Need::Login).await {
        Ok(Some(report)) if !report.skipped => return Ok(()),
        Ok(_) => {}
        Err(error) => {
            return Err(anyhow!(
                "缺少酷狗登录签名材料，自动获取失败: {error}；请运行 music login kugou 或 music kugou-salt sync"
            ))
        }
    }

    Err(anyhow!(
        "缺少酷狗登录签名材料；请运行 music login kugou 或 music kugou-salt sync"
    ))
}

fn ensure_imported_login(id: PlatformId, status: &music_core::PlatformStatus) -> Result<()> {
    if status.is_logged_in() {
        return Ok(());
    }
    let detail = match status {
        music_core::PlatformStatus::Expired => "Cookie 已失效，请重新导出".to_string(),
        music_core::PlatformStatus::LoggedOut => {
            "上游未识别出登录态，请确认导出的是完整 Cookie".to_string()
        }
        music_core::PlatformStatus::LoggedIn { .. } => unreachable!("已在上方返回"),
    };
    Err(anyhow!(
        "{} 登录态校验失败：{}；本次没有保存任何凭据",
        id.display_name(),
        detail
    ))
}

fn ensure_refreshable(id: PlatformId, status: &music_core::PlatformStatus) -> Result<()> {
    if status.is_logged_in() {
        return Ok(());
    }
    Err(anyhow!(
        "{} 本地会话已失效：{}；请重新执行 music login {}",
        id.display_name(),
        status.describe(),
        id.as_str()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_report_message_is_single_line_without_credentials() {
        let report = SessionReport {
            title: "登录成功".into(),
            lines: vec!["账号已保存".into(), "权限 0600".into()],
        };
        assert_eq!(report.message(), "登录成功：账号已保存；权限 0600");
    }

    #[test]
    fn imported_login_requires_confirmed_status() {
        use music_core::PlatformStatus;

        for status in [PlatformStatus::LoggedOut, PlatformStatus::Expired] {
            let error =
                ensure_imported_login(PlatformId::QQ, &status).expect_err("未确认登录态时不应保存");
            assert!(error.to_string().contains("QQ音乐"));
            assert!(error.to_string().contains("没有保存"));
        }
        ensure_imported_login(
            PlatformId::QQ,
            &PlatformStatus::LoggedIn {
                account: "tester".into(),
                vip: false,
            },
        )
        .expect("已登录状态应通过");
    }

    #[test]
    fn refresh_requires_logged_in_status() {
        use music_core::PlatformStatus;

        let error = ensure_refreshable(PlatformId::Kugou, &PlatformStatus::LoggedOut)
            .expect_err("未登录时不应报告刷新成功");
        assert!(error.to_string().contains("music login kugou"));
    }
}
