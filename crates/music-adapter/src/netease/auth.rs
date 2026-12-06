//! 网易云 —— 登录与凭据。
//!
//! 这里只提供：
//! 1. 登录接口端点与参数构造；
//! 2. 需要持久化的凭据字段说明。
//!
//! 真实登录在 `web/login.rs`：网页二维码、手机号密码、手机验证码与邮箱密码。

use crate::netease::ID;
use music_core::{LoginMethod, LoginMethodKind, LoginMethodStatus};

pub const ENDPOINT_CELLPHONE: &str = "/login/cellphone";
pub const ENDPOINT_EMAIL: &str = "/login";
pub const ENDPOINT_QR_KEY: &str = "/login/qr/key";
pub const ENDPOINT_QR_CREATE: &str = "/login/qr/create";
pub const ENDPOINT_QR_CHECK: &str = "/login/qr/check";
pub const ENDPOINT_STATUS: &str = "/login/status";
pub const ENDPOINT_REFRESH: &str = "/login/refresh";
pub const ENDPOINT_CAPTCHA_SENT: &str = "/captcha/sent";
pub const ENDPOINT_CAPTCHA_SENT_V1: &str = "/captcha/sent/v1";
pub const ENDPOINT_CAPTCHA_VERIFY: &str = "/captcha/verify";

pub const LOGIN_METHOD_WEB_QR: &str = "web-qr";
pub const LOGIN_METHOD_WEB_COOKIE: &str = "web-cookie";
pub const LOGIN_METHOD_MOBILE_PASSWORD: &str = "mobile-password";
pub const LOGIN_METHOD_MOBILE_CAPTCHA: &str = "mobile-captcha";
pub const LOGIN_METHOD_EMAIL_PASSWORD: &str = "email-password";

/// 网易云浏览器 Cookie 导入使用的站点与登录字段。
pub const BROWSER_COOKIE_URL: &str = "https://music.163.com";
pub const BROWSER_COOKIE_ORIGINS: &[&str] =
    &["https://music.163.com", "https://interface.music.163.com"];
pub const BROWSER_COOKIE_REQUIRED_ANY: &[&[&str]] = &[&["MUSIC_U"]];

/// 网易云登录入口。
///
/// 网页二维码、浏览器 Cookie 导入、手机号密码、手机验证码与邮箱密码
/// 都有真实执行器。手机号/邮箱登录仍由 `music.163.com` 网页接口完成，
/// 不使用官方 OpenAPI。
pub const LOGIN_METHODS: &[LoginMethod] = &[
    LoginMethod::new(
        LOGIN_METHOD_WEB_QR,
        ID,
        LoginMethodKind::QrCodePage,
        "网易云 App 扫码（网页 Cookie）",
        LoginMethodStatus::Available,
        "用网易云音乐 App 扫码；登录后保存 MUSIC_U / __csrf 网页 Cookie",
    ),
    LoginMethod::new(
        LOGIN_METHOD_WEB_COOKIE,
        ID,
        LoginMethodKind::ImportedCookie,
        "导入浏览器 Cookie",
        LoginMethodStatus::Available,
        "自动识别本机浏览器 profile，读取网易云网页 Cookie，校验后保存为 0600 会话",
    ),
    LoginMethod::new(
        LOGIN_METHOD_MOBILE_PASSWORD,
        ID,
        LoginMethodKind::MobilePassword,
        "手机号 + 密码",
        LoginMethodStatus::Available,
        "网页接口 /api/w/login/cellphone；密码只在内存中计算 MD5，不落盘",
    ),
    LoginMethod::new(
        LOGIN_METHOD_MOBILE_CAPTCHA,
        ID,
        LoginMethodKind::MobileCaptcha,
        "手机号 + 验证码",
        LoginMethodStatus::Available,
        "先请求网页短信验证码，再用验证码换取网页 Cookie",
    ),
    LoginMethod::new(
        LOGIN_METHOD_EMAIL_PASSWORD,
        ID,
        LoginMethodKind::EmailPassword,
        "邮箱 + 密码",
        LoginMethodStatus::Available,
        "网页接口 /api/w/login；仅网易邮箱账号，密码只在内存中计算 MD5",
    ),
];

pub fn login_methods() -> Vec<LoginMethod> {
    LOGIN_METHODS.to_vec()
}

/// 一个需要本地加密保存的凭据字段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CredentialField {
    pub name: &'static str,
    pub purpose: &'static str,
    pub required: bool,
}

/// 网易云需要持久化的字段。真实存储由 music-store 负责。
pub const CREDENTIAL_FIELDS: &[CredentialField] = &[
    CredentialField {
        name: "MUSIC_U",
        purpose: "核心登录态",
        required: true,
    },
    CredentialField {
        name: "__csrf",
        purpose: "参与网页写操作，缺失会导致请求失败",
        required: true,
    },
    CredentialField {
        name: "NMTID",
        purpose: "辅助标识",
        required: false,
    },
];

/// 手机号登录方式。
///
/// `Md5Password` 由调用方传入已计算好的摘要，本模块不实现摘要算法。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellphoneLogin<'a> {
    Password(&'a str),
    Md5Password(&'a str),
    Captcha(&'a str),
}

pub fn build_cellphone_params(phone: &str, login: CellphoneLogin<'_>) -> Vec<(String, String)> {
    build_cellphone_params_with_country(phone, "86", login)
}

/// 手机号登录，显式指定国家码。
///
/// 国内手机号用 `86`；国外手机号按社区文档传对应国家码。
pub fn build_cellphone_params_with_country(
    phone: &str,
    country_code: &str,
    login: CellphoneLogin<'_>,
) -> Vec<(String, String)> {
    let mut params = vec![
        ("phone".to_string(), phone.to_string()),
        ("countrycode".to_string(), country_code.to_string()),
    ];
    match login {
        CellphoneLogin::Password(password) => {
            params.push(("password".to_string(), password.to_string()));
        }
        CellphoneLogin::Md5Password(md5) => {
            params.push(("md5_password".to_string(), md5.to_string()));
        }
        CellphoneLogin::Captcha(captcha) => {
            params.push(("captcha".to_string(), captcha.to_string()));
        }
    }
    params
}

pub fn build_email_params(email: &str, password: &str) -> Vec<(String, String)> {
    vec![
        ("email".to_string(), email.to_string()),
        ("password".to_string(), password.to_string()),
    ]
}

/// 邮箱登录，密码由调用方预先计算 MD5。
pub fn build_email_md5_params(email: &str, md5_password: &str) -> Vec<(String, String)> {
    vec![
        ("email".to_string(), email.to_string()),
        ("md5_password".to_string(), md5_password.to_string()),
    ]
}

/// 网页登录密码摘要。调用方只把摘要放进请求，不保存明文密码。
pub fn password_md5(password: &str) -> String {
    use md5::{Digest, Md5};

    let digest = Md5::digest(password.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// 发送手机验证码。
pub fn build_captcha_sent_params(phone: &str, country_code: &str) -> Vec<(String, String)> {
    vec![
        ("phone".to_string(), phone.to_string()),
        ("ctcode".to_string(), country_code.to_string()),
    ]
}

/// 校验手机验证码。
pub fn build_captcha_verify_params(
    phone: &str,
    captcha: &str,
    country_code: &str,
) -> Vec<(String, String)> {
    vec![
        ("phone".to_string(), phone.to_string()),
        ("captcha".to_string(), captcha.to_string()),
        ("ctcode".to_string(), country_code.to_string()),
    ]
}

pub fn build_qr_key_params() -> Vec<(String, String)> {
    Vec::new()
}

pub fn build_qr_create_params(key: &str) -> Vec<(String, String)> {
    vec![
        ("key".to_string(), key.to_string()),
        ("qrimg".to_string(), "true".to_string()),
    ]
}

pub fn build_qr_check_params(key: &str) -> Vec<(String, String)> {
    vec![("key".to_string(), key.to_string())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_required_credentials() {
        assert!(CREDENTIAL_FIELDS
            .iter()
            .any(|field| field.name == "MUSIC_U"));
        assert!(CREDENTIAL_FIELDS.iter().any(|field| field.name == "__csrf"));
    }

    #[test]
    fn builds_cellphone_and_email_params() {
        assert_eq!(
            build_cellphone_params("13800000000", CellphoneLogin::Md5Password("abc")),
            vec![
                ("phone".to_string(), "13800000000".into()),
                ("countrycode".to_string(), "86".into()),
                ("md5_password".to_string(), "abc".into())
            ]
        );
        assert_eq!(
            build_email_params("a@b.com", "secret"),
            vec![
                ("email".to_string(), "a@b.com".into()),
                ("password".to_string(), "secret".into())
            ]
        );
        assert_eq!(
            build_email_md5_params("a@163.com", "abc"),
            vec![
                ("email".to_string(), "a@163.com".into()),
                ("md5_password".to_string(), "abc".into())
            ]
        );
    }

    #[test]
    fn builds_qr_params() {
        assert_eq!(build_qr_key_params(), Vec::new());
        assert_eq!(
            build_qr_create_params("key-1"),
            vec![
                ("key".to_string(), "key-1".into()),
                ("qrimg".to_string(), "true".into())
            ]
        );
    }

    #[test]
    fn builds_captcha_params() {
        assert_eq!(
            build_captcha_sent_params("13800000000", "86"),
            vec![
                ("phone".to_string(), "13800000000".into()),
                ("ctcode".to_string(), "86".into())
            ]
        );
        assert_eq!(
            build_captcha_verify_params("13800000000", "1234", "86"),
            vec![
                ("phone".to_string(), "13800000000".into()),
                ("captcha".to_string(), "1234".into()),
                ("ctcode".to_string(), "86".into())
            ]
        );
    }

    #[test]
    fn declares_all_netease_login_methods_as_available() {
        let methods = login_methods();
        assert_eq!(
            methods
                .iter()
                .filter(|method| method.is_available())
                .count(),
            methods.len()
        );
        assert!(methods
            .iter()
            .any(|method| method.id == LOGIN_METHOD_WEB_QR && method.is_available()));
        assert!(methods
            .iter()
            .any(|method| method.id == LOGIN_METHOD_WEB_COOKIE && method.is_available()));
        assert!(methods
            .iter()
            .any(|method| method.kind == LoginMethodKind::MobileCaptcha
                && method.status == LoginMethodStatus::Available));
        assert!(methods
            .iter()
            .any(|method| method.kind == LoginMethodKind::EmailPassword
                && method.status == LoginMethodStatus::Available));
        assert_eq!(password_md5("abc"), "900150983cd24fb0d6963f7d28e17f72");
    }
}
