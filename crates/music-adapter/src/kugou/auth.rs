//! 酷狗 —— 登录与凭据。
//!
//! 只负责「怎么进去」：登录动作与凭据字段。登录后的账户信息见 user.rs。
//!
//! 登录执行器在 `live/login.rs`：App 扫码、手机验证码、微信扫码、
//! token 刷新与本地登出均已接入。QQ 授权仍需独立上游流程，当前保留为
//! `Planned`，不会启动假流程。
//!
//! 需要持久化的字段（本地加密存储，绝不外传）：
//! - token、userid            核心登录态
//! - dfid、mid、uuid          设备标识，**参与请求签名**，缺失会报签名错误
//! - vip_token、vip_type      决定能否取高音质（会员状态本身见 user.rs）
//! - t1、KUGOU_API_GUID/MAC/DEV  概念版与行为校验用

use crate::kugou::ID;
use music_core::{LoginMethod, LoginMethodKind, LoginMethodStatus};

pub const LOGIN_METHOD_APP_QR: &str = "app-qr";
pub const LOGIN_METHOD_MOBILE_CAPTCHA: &str = "mobile-captcha";
pub const LOGIN_METHOD_WECHAT_QR: &str = "wechat-qr";
pub const LOGIN_METHOD_QQ_OAUTH: &str = "qq-oauth";
pub const LOGIN_METHOD_TOKEN_IMPORT: &str = "token-import";

/// 酷狗登录入口。
///
/// App 二维码、手机验证码、微信授权、会话导入与 token 刷新已接入；
/// QQ 授权仍需独立上游流程。
pub const LOGIN_METHODS: &[LoginMethod] = &[
    LoginMethod::new(
        LOGIN_METHOD_APP_QR,
        ID,
        LoginMethodKind::QrCodePage,
        "酷狗 App 扫码",
        LoginMethodStatus::Available,
        "用酷狗音乐 App 扫码；成功后保存 token、userid 与参与签名的设备标识",
    ),
    LoginMethod::new(
        LOGIN_METHOD_MOBILE_CAPTCHA,
        ID,
        LoginMethodKind::MobileCaptcha,
        "手机号 + 验证码",
        LoginMethodStatus::Available,
        "发送短信验证码并用手机号登录；token 刷新需要额外注入 AES 材料",
    ),
    LoginMethod::new(
        LOGIN_METHOD_WECHAT_QR,
        ID,
        LoginMethodKind::ExternalOAuth,
        "微信授权",
        LoginMethodStatus::Available,
        "微信扫码与授权回调；需要外部注入 KUGOU_WX_APPID / KUGOU_WX_SECRET",
    ),
    LoginMethod::new(
        LOGIN_METHOD_QQ_OAUTH,
        ID,
        LoginMethodKind::ExternalOAuth,
        "QQ 授权",
        LoginMethodStatus::Planned,
        "QQ 授权登录尚未接入",
    ),
    LoginMethod::new(
        LOGIN_METHOD_TOKEN_IMPORT,
        ID,
        LoginMethodKind::ImportedCookie,
        "导入登录会话",
        LoginMethodStatus::Available,
        "支持导入包含 token 与设备标识的酷狗会话 JSON，并保存为 0600 文件",
    ),
];

pub fn login_methods() -> Vec<LoginMethod> {
    LOGIN_METHODS.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declares_qr_sms_wechat_and_session_import_as_available() {
        let methods = login_methods();
        assert_eq!(
            methods
                .iter()
                .filter(|method| method.is_available())
                .count(),
            4
        );
        assert!(methods
            .iter()
            .any(|method| method.id == LOGIN_METHOD_APP_QR && method.is_available()));
        assert!(methods
            .iter()
            .any(|method| method.id == LOGIN_METHOD_TOKEN_IMPORT && method.is_available()));
        assert!(methods
            .iter()
            .any(|method| method.id == LOGIN_METHOD_MOBILE_CAPTCHA && method.is_available()));
        assert!(methods
            .iter()
            .any(|method| method.id == LOGIN_METHOD_WECHAT_QR && method.is_available()));
        assert!(methods
            .iter()
            .any(|method| method.kind == LoginMethodKind::ExternalOAuth
                && method.status == LoginMethodStatus::Planned));
    }
}
