//! 登录方式与账号槽位。
//!
//! 这里只描述“有哪些登录入口”和“一个账号凭据占据哪个槽位”，不包含
//! 密码、验证码、Cookie 或 token。执行器仍由各平台实现；未接入的方式
//! 必须显式标记为 `Planned`，不能冒充可用。

use super::PlatformId;
use serde::{Deserialize, Serialize};

/// 登录入口的交互形态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LoginMethodKind {
    /// 返回一个可在终端渲染或复制的二维码页面 URL。
    QrCodePage,
    /// 上游直接返回二维码图片。
    QrCodeImage,
    /// 导入已有 Cookie 或会话 token。
    ImportedCookie,
    /// 手机号 + 密码。
    MobilePassword,
    /// 手机号 + 短信验证码。
    MobileCaptcha,
    /// 邮箱 + 密码。
    EmailPassword,
    /// 微信、QQ 等第三方授权。
    ExternalOAuth,
}

impl LoginMethodKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::QrCodePage => "二维码页面",
            Self::QrCodeImage => "二维码图片",
            Self::ImportedCookie => "Cookie / Token 导入",
            Self::MobilePassword => "手机号密码",
            Self::MobileCaptcha => "手机号验证码",
            Self::EmailPassword => "邮箱密码",
            Self::ExternalOAuth => "第三方授权",
        }
    }
}

/// 登录入口的接入状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LoginMethodStatus {
    /// 已有真实执行器，界面可以进入。
    Available,
    /// 已预留接口，但尚未接入真实登录流程。
    Planned,
    /// 平台暂不支持，或当前环境不可用。
    Unavailable,
}

impl LoginMethodStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Available => "可用",
            Self::Planned => "规划中",
            Self::Unavailable => "不可用",
        }
    }

    pub fn is_available(self) -> bool {
        matches!(self, Self::Available)
    }
}

/// 某平台声明的一种登录方式。
///
/// `id` 是稳定标识，用于 CLI `--method` 和持久化账号槽位；`label` 只用于
/// 展示，可以随文案调整而不影响调用方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoginMethod {
    pub id: &'static str,
    pub platform: PlatformId,
    pub kind: LoginMethodKind,
    pub label: &'static str,
    pub status: LoginMethodStatus,
    pub note: &'static str,
}

impl LoginMethod {
    pub const fn new(
        id: &'static str,
        platform: PlatformId,
        kind: LoginMethodKind,
        label: &'static str,
        status: LoginMethodStatus,
        note: &'static str,
    ) -> Self {
        Self {
            id,
            platform,
            kind,
            label,
            status,
            note,
        }
    }

    pub fn is_available(self) -> bool {
        self.status.is_available()
    }
}

/// 一个账号凭据的逻辑槽位。
///
/// 现有单账号文件对应每个平台的 `default` 槽位；将来接入多账号时，存储层
/// 可以按 `platform + method_id + slot_id` 隔离记录。槽位本身不携带任何凭据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountSlot {
    pub slot_id: String,
    pub platform: PlatformId,
    pub method_id: String,
    pub label: String,
    pub active: bool,
}

impl AccountSlot {
    /// 兼容现有单账号文件的默认槽位。
    pub fn default_for(platform: PlatformId, method_id: impl Into<String>) -> Self {
        Self {
            slot_id: "default".into(),
            platform,
            method_id: method_id.into(),
            label: platform.display_name().into(),
            active: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_and_kind_have_stable_labels() {
        assert_eq!(LoginMethodStatus::Available.label(), "可用");
        assert_eq!(LoginMethodStatus::Planned.label(), "规划中");
        assert_eq!(LoginMethodKind::ExternalOAuth.label(), "第三方授权");
    }

    #[test]
    fn default_account_slot_is_compatible_with_single_account_storage() {
        let slot = AccountSlot::default_for(PlatformId::Netease, "web-qr");
        assert_eq!(slot.slot_id, "default");
        assert_eq!(slot.platform, PlatformId::Netease);
        assert_eq!(slot.method_id, "web-qr");
        assert!(slot.active);
    }
}
