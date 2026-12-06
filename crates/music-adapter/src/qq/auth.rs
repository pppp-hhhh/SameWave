//! QQ音乐 —— 登录与凭据。
//!
//! 只负责「怎么进去」：登录态字段解析、`g_tk` 计算、凭据脱敏。
//! 登录后的账户信息见 user.rs。
//!
//! 凭据来源：
//! - `QQ_COOKIE`：完整 Cookie 字符串（优先）；
//! - 或 `QQ_UIN` + `QQ_QM_KEYST` / `QQ_QQMUSIC_KEY` + 可选 `QQ_SKEY`、`QQ_GUID`；
//! - 或 `login qq` 扫码登录后保存的会话文件。
//!
//! 凭据可从环境变量读入内存，或由扫码登录写入 `0600` 会话文件；
//! 不打印、不进日志、不进测试 fixture。

use std::env;
use std::fmt;
use std::sync::{Arc, RwLock};

use crate::qq::ID;
use music_core::{LoginMethod, LoginMethodKind, LoginMethodStatus};

pub const ENV_COOKIE: &str = "QQ_COOKIE";
pub const ENV_UIN: &str = "QQ_UIN";
pub const ENV_QM_KEYST: &str = "QQ_QM_KEYST";
pub const ENV_QQMUSIC_KEY: &str = "QQ_QQMUSIC_KEY";
pub const ENV_SKEY: &str = "QQ_SKEY";
pub const ENV_GUID: &str = "QQ_GUID";

/// 匿名请求使用的设备标识。社区 Web 通道常用固定值。
pub const DEFAULT_GUID: &str = "10000";

pub const LOGIN_METHOD_QQ_QR: &str = "qq-qr";
pub const LOGIN_METHOD_WECHAT_QR: &str = "wechat-qr";
pub const LOGIN_METHOD_COOKIE_IMPORT: &str = "web-cookie";

/// QQ 音乐浏览器 Cookie 导入使用的站点与登录字段。
pub const BROWSER_COOKIE_URL: &str = "https://y.qq.com";
pub const BROWSER_COOKIE_ORIGINS: &[&str] = &[
    "https://y.qq.com",
    "https://music.qq.com",
    "https://i.y.qq.com",
    "https://c.y.qq.com",
];
pub const BROWSER_COOKIE_REQUIRED_ANY: &[&[&str]] = &[
    &["uin", "p_uin", "qqmusic_uin", "pt2gguin"],
    &["qm_keyst", "qqmusic_key", "musickey", "skey"],
];

/// QQ 音乐登录入口。
///
/// 二维码走 QQ 互联网页授权，不是 QQ 客户端登录；浏览器 Cookie / 会话文件
/// 可通过 CLI 交互式导入；微信授权走 OpenWeChat 扫码换 QQ 音乐票据。
pub const LOGIN_METHODS: &[LoginMethod] = &[
    LoginMethod::new(
        LOGIN_METHOD_QQ_QR,
        ID,
        LoginMethodKind::QrCodeImage,
        "手机 QQ 扫码授权",
        LoginMethodStatus::Available,
        "QQ 互联网页授权；成功后保存 qm_keyst / uin 等 Cookie 字段",
    ),
    LoginMethod::new(
        LOGIN_METHOD_WECHAT_QR,
        ID,
        LoginMethodKind::ExternalOAuth,
        "微信扫码授权",
        LoginMethodStatus::Available,
        "微信扫码授权；用微信 code 换 musickey / str_musicid，并保存续期材料",
    ),
    LoginMethod::new(
        LOGIN_METHOD_COOKIE_IMPORT,
        ID,
        LoginMethodKind::ImportedCookie,
        "导入 QQ 音乐 Cookie",
        LoginMethodStatus::Available,
        "自动识别本机浏览器 profile，读取 QQ 音乐网页 Cookie，校验后保存为 0600 会话",
    ),
];

pub fn login_methods() -> Vec<LoginMethod> {
    LOGIN_METHODS.to_vec()
}

/// 凭据的可变字段。`QqAuth` 通过 `Arc<RwLock<_>>` 共享，票据刷新后
/// 所有已构造的客户端与平台都能看到同一份新 Cookie。
struct AuthFields {
    uin: Option<String>,
    qm_keyst: Option<String>,
    skey: Option<String>,
    guid: Option<String>,
    euin: Option<String>,
    tme_login_type: Option<String>,
    musicid: Option<String>,
    openid: Option<String>,
    unionid: Option<String>,
    refresh_token: Option<String>,
    refresh_key: Option<String>,
    access_token: Option<String>,
    expired_at: Option<String>,
    raw_cookie: Option<String>,
}

impl Default for AuthFields {
    fn default() -> Self {
        Self {
            uin: None,
            qm_keyst: None,
            skey: None,
            guid: None,
            euin: None,
            tme_login_type: None,
            musicid: None,
            openid: None,
            unionid: None,
            refresh_token: None,
            refresh_key: None,
            access_token: None,
            expired_at: None,
            raw_cookie: None,
        }
    }
}

/// 从 Cookie / 环境变量解析出的 QQ 登录态。
///
/// 内部字段共享可变；`Debug` 为手写实现，uin、票据与 Cookie 一律不打印。
#[derive(Clone)]
pub struct QqAuth {
    fields: Arc<RwLock<AuthFields>>,
}

impl Default for QqAuth {
    fn default() -> Self {
        Self {
            fields: Arc::new(RwLock::new(AuthFields::default())),
        }
    }
}

impl QqAuth {
    /// 从环境变量构造。没有 Cookie 时返回匿名凭据，不报错。
    pub fn from_env() -> Self {
        if let Some(cookie) = env_non_empty(ENV_COOKIE) {
            return Self::from_cookie(&cookie);
        }

        Self {
            fields: Arc::new(RwLock::new(AuthFields {
                uin: env_non_empty(ENV_UIN).map(|value| normalize_uin(&value)),
                qm_keyst: env_non_empty(ENV_QM_KEYST).or_else(|| env_non_empty(ENV_QQMUSIC_KEY)),
                skey: env_non_empty(ENV_SKEY),
                guid: env_non_empty(ENV_GUID),
                ..AuthFields::default()
            })),
        }
    }

    /// 解析浏览器里复制的 Cookie 字符串。
    pub fn from_cookie(cookie: &str) -> Self {
        let fields = parse_cookie(cookie);
        Self {
            fields: Arc::new(RwLock::new(fields)),
        }
    }

    /// 用完整 Cookie 头替换当前凭据。用于票据刷新和登录换票。
    pub(crate) fn replace_cookie(&self, cookie: &str) {
        let mut fields = self
            .fields
            .write()
            .unwrap_or_else(|error| error.into_inner());
        *fields = parse_cookie(cookie);
    }

    fn snapshot(&self) -> AuthFields {
        let fields = self
            .fields
            .read()
            .unwrap_or_else(|error| error.into_inner());
        AuthFields {
            uin: fields.uin.clone(),
            qm_keyst: fields.qm_keyst.clone(),
            skey: fields.skey.clone(),
            guid: fields.guid.clone(),
            euin: fields.euin.clone(),
            tme_login_type: fields.tme_login_type.clone(),
            musicid: fields.musicid.clone(),
            openid: fields.openid.clone(),
            unionid: fields.unionid.clone(),
            refresh_token: fields.refresh_token.clone(),
            refresh_key: fields.refresh_key.clone(),
            access_token: fields.access_token.clone(),
            expired_at: fields.expired_at.clone(),
            raw_cookie: fields.raw_cookie.clone(),
        }
    }

    /// 是否具备最基本的音乐登录态。
    pub fn is_logged_in(&self) -> bool {
        let fields = self
            .fields
            .read()
            .unwrap_or_else(|error| error.into_inner());
        fields.uin.is_some() && (fields.qm_keyst.is_some() || fields.skey.is_some())
    }

    /// 账号 UIN。匿名时返回 `None`。
    pub fn uin(&self) -> Option<String> {
        self.snapshot().uin
    }

    /// 取流请求使用的 UIN，匿名时按社区惯例传 `"0"`。
    pub fn uin_or_zero(&self) -> String {
        self.snapshot().uin.unwrap_or_else(|| "0".to_string())
    }

    /// 设备标识。
    pub fn guid(&self) -> String {
        self.snapshot()
            .guid
            .unwrap_or_else(|| DEFAULT_GUID.to_string())
    }

    /// 加密 UIN，部分用户主页 / 歌单接口使用。
    pub fn euin(&self) -> Option<String> {
        non_empty(self.snapshot().euin)
    }

    /// 音乐票据，部分取流接口要求放在 `param.authst`。
    pub fn authst(&self) -> Option<String> {
        non_empty(self.snapshot().qm_keyst)
    }

    /// 登录方式：`1` 微信，`2` QQ 网页。缺省按票据前缀推断。
    pub fn login_type(&self) -> Option<String> {
        let fields = self.snapshot();
        fields
            .tme_login_type
            .or_else(|| fields.qm_keyst.as_deref().map(infer_login_type))
    }

    pub fn musicid(&self) -> Option<String> {
        non_empty(self.snapshot().musicid)
    }

    pub fn openid(&self) -> Option<String> {
        non_empty(self.snapshot().openid)
    }

    pub fn unionid(&self) -> Option<String> {
        non_empty(self.snapshot().unionid)
    }

    pub fn refresh_token(&self) -> Option<String> {
        non_empty(self.snapshot().refresh_token)
    }

    pub fn refresh_key(&self) -> Option<String> {
        non_empty(self.snapshot().refresh_key)
    }

    pub fn access_token(&self) -> Option<String> {
        non_empty(self.snapshot().access_token)
    }

    pub fn expired_at(&self) -> Option<String> {
        non_empty(self.snapshot().expired_at)
    }

    /// 由 `skey` 计算的 `g_tk`；没有 `skey` 时返回社区默认值 5381。
    pub fn g_tk(&self) -> u32 {
        self.snapshot()
            .skey
            .as_deref()
            .filter(|value| !value.is_empty())
            .map(|value| hash33(value, 5381) & 0x7fff_ffff)
            .unwrap_or(5381)
    }

    /// 请求头里使用的 Cookie。优先原样复用用户传入的完整 Cookie，
    /// 保证 `pt2gguin`、`p_skey` 等附加字段不丢。
    pub fn cookie_header(&self) -> Option<String> {
        let fields = self.snapshot();
        if let Some(cookie) = fields
            .raw_cookie
            .as_deref()
            .filter(|value| !value.is_empty())
        {
            return Some(cookie.to_string());
        }

        let mut parts = Vec::new();
        if let Some(uin) = &fields.uin {
            parts.push(format!("uin={uin}"));
        }
        if let Some(key) = &fields.qm_keyst {
            parts.push(format!("qm_keyst={key}"));
        }
        if let Some(skey) = &fields.skey {
            parts.push(format!("skey={skey}"));
        }
        if let Some(guid) = &fields.guid {
            parts.push(format!("guid={guid}"));
        }
        if let Some(euin) = &fields.euin {
            parts.push(format!("euin={euin}"));
        }
        if let Some(login_type) = &fields.tme_login_type {
            parts.push(format!("tmeLoginType={login_type}"));
        }

        if parts.is_empty() {
            None
        } else {
            Some(parts.join("; "))
        }
    }

    /// 展示用摘要，只说明「有没有登录」，不泄露任何字段。
    pub fn summary(&self) -> &'static str {
        if self.is_logged_in() {
            "已提供 Cookie（登录态）"
        } else {
            "未提供 Cookie（匿名）"
        }
    }
}

impl fmt::Debug for QqAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fields = self.snapshot();
        f.debug_struct("QqAuth")
            .field("uin", &fields.uin.as_ref().map(|_| "<redacted>"))
            .field("qm_keyst", &fields.qm_keyst.as_ref().map(|_| "<redacted>"))
            .field("skey", &fields.skey.as_ref().map(|_| "<redacted>"))
            .field("guid", &fields.guid.as_ref().map(|_| "<redacted>"))
            .field("euin", &fields.euin.as_ref().map(|_| "<redacted>"))
            .field("tme_login_type", &fields.tme_login_type)
            .field(
                "refresh_token",
                &fields.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field(
                "refresh_key",
                &fields.refresh_key.as_ref().map(|_| "<redacted>"),
            )
            .field(
                "access_token",
                &fields.access_token.as_ref().map(|_| "<redacted>"),
            )
            .field(
                "raw_cookie",
                &fields.raw_cookie.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

/// QQ 的 `hash33`，用于由 `skey` 推导 `g_tk`。
pub fn hash33(value: &str, seed: u32) -> u32 {
    let mut hash = seed;
    for byte in value.bytes() {
        hash = hash.wrapping_add(hash << 5).wrapping_add(u32::from(byte));
    }
    hash
}

fn normalize_uin(value: &str) -> String {
    value
        .trim()
        .strip_prefix('o')
        .or_else(|| value.trim().strip_prefix('O'))
        .unwrap_or_else(|| value.trim())
        .to_string()
}

fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn infer_login_type(musickey: &str) -> String {
    if musickey.starts_with("W_X") {
        "1".to_string()
    } else {
        "2".to_string()
    }
}

fn parse_cookie(cookie: &str) -> AuthFields {
    let mut fields = AuthFields {
        raw_cookie: Some(cookie.trim().to_string()).filter(|value| !value.is_empty()),
        ..AuthFields::default()
    };

    for part in cookie.split(';') {
        let Some((name, value)) = part.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim().trim_matches('"');
        if value.is_empty() {
            continue;
        }

        match name {
            "uin" | "p_uin" | "qqmusic_uin" | "wxuin" | "pt2gguin" => {
                fields.uin = Some(normalize_uin(value));
            }
            "qm_keyst" | "qqmusic_key" | "musickey" => {
                fields.qm_keyst = Some(value.to_string());
            }
            "skey" | "p_skey" => {
                fields.skey = Some(value.to_string());
            }
            "guid" => {
                fields.guid = Some(value.to_string());
            }
            "euin" => {
                fields.euin = Some(value.to_string());
            }
            "tmeLoginType" | "tme_login_type" | "login_type" => {
                fields.tme_login_type = Some(value.to_string());
            }
            "musicid" | "str_musicid" => {
                fields.musicid = Some(value.to_string());
            }
            "openid" => fields.openid = Some(value.to_string()),
            "unionid" => fields.unionid = Some(value.to_string()),
            "refresh_token" => fields.refresh_token = Some(value.to_string()),
            "refresh_key" => fields.refresh_key = Some(value.to_string()),
            "access_token" => fields.access_token = Some(value.to_string()),
            "expired_at" | "expires_at" => fields.expired_at = Some(value.to_string()),
            // QQ 网页授权把同一组换票材料写成 psrf_qq*；浏览器导出的 Cookie
            // 通常只有这一组名字。显式字段优先，避免刷新后旧别名覆盖新值。
            "psrf_qqrefresh_token" => {
                if fields.refresh_token.is_none() {
                    fields.refresh_token = Some(value.to_string());
                }
            }
            "psrf_qqaccess_token" => {
                if fields.access_token.is_none() {
                    fields.access_token = Some(value.to_string());
                }
            }
            "psrf_qqopenid" => {
                if fields.openid.is_none() {
                    fields.openid = Some(value.to_string());
                }
            }
            "psrf_qqunionid" => {
                if fields.unionid.is_none() {
                    fields.unionid = Some(value.to_string());
                }
            }
            _ => {}
        }
    }

    if fields.uin.is_none() {
        fields.uin = fields.musicid.clone().map(|value| normalize_uin(&value));
    }
    fields
}

fn env_non_empty(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_parses_login_fields_and_gtk() {
        let auth = QqAuth::from_cookie(
            "pt2gguin=o123456; uin=o123456; qm_keyst=fake-key; skey=fake-skey; guid=fake-guid",
        );

        assert!(auth.is_logged_in());
        assert_eq!(auth.uin().as_deref(), Some("123456"));
        assert_eq!(auth.guid(), "fake-guid");
        assert_eq!(auth.authst().as_deref(), Some("fake-key"));
        assert_eq!(auth.g_tk(), hash33("fake-skey", 5381) & 0x7fff_ffff);
    }

    #[test]
    fn hash33_matches_known_value() {
        assert_eq!(hash33("abc", 5381), 193_485_963);
        assert_eq!(hash33("", 5381), 5381);
    }

    #[test]
    fn anonymous_auth_is_not_logged_in() {
        let auth = QqAuth::default();
        assert!(!auth.is_logged_in());
        assert_eq!(auth.uin_or_zero(), "0");
        assert_eq!(auth.guid(), DEFAULT_GUID);
        assert_eq!(auth.g_tk(), 5381);
        assert_eq!(auth.cookie_header(), None);
    }

    #[test]
    fn cookie_parses_pt2gguin_when_uin_missing() {
        let auth = QqAuth::from_cookie("pt2gguin=o123456; qm_keyst=fake-key; skey=fake-skey");

        assert!(auth.is_logged_in());
        assert_eq!(auth.uin().as_deref(), Some("123456"));
    }

    #[test]
    fn cookie_parses_psrf_login_material() {
        let auth = QqAuth::from_cookie(
            "uin=o123456; qm_keyst=fake-key; psrf_qqrefresh_token=fake-refresh; \
             psrf_qqaccess_token=fake-access; psrf_qqopenid=fake-openid; \
             psrf_qqunionid=fake-union",
        );

        assert_eq!(auth.refresh_token().as_deref(), Some("fake-refresh"));
        assert_eq!(auth.access_token().as_deref(), Some("fake-access"));
        assert_eq!(auth.openid().as_deref(), Some("fake-openid"));
        assert_eq!(auth.unionid().as_deref(), Some("fake-union"));
    }

    #[test]
    fn explicit_refresh_fields_win_over_psrf_aliases() {
        let auth = QqAuth::from_cookie(
            "uin=o123456; qm_keyst=fake-key; refresh_token=new-refresh; \
             psrf_qqrefresh_token=old-refresh; openid=new-openid; \
             psrf_qqopenid=old-openid",
        );

        assert_eq!(auth.refresh_token().as_deref(), Some("new-refresh"));
        assert_eq!(auth.openid().as_deref(), Some("new-openid"));
    }

    #[test]
    fn debug_redacts_credentials() {
        let auth = QqAuth::from_cookie("uin=123456; qm_keyst=secret-key; skey=secret-skey");
        let text = format!("{auth:?}");

        assert!(!text.contains("123456"));
        assert!(!text.contains("secret-key"));
        assert!(!text.contains("secret-skey"));
        assert!(text.contains("<redacted>"));
    }

    #[test]
    fn declares_qq_qr_and_cookie_import_and_reserves_wechat() {
        let methods = login_methods();
        assert_eq!(
            methods
                .iter()
                .filter(|method| method.is_available())
                .count(),
            3
        );
        assert!(methods
            .iter()
            .any(|method| method.id == LOGIN_METHOD_QQ_QR && method.is_available()));
        assert!(methods
            .iter()
            .any(|method| method.id == LOGIN_METHOD_WECHAT_QR && method.is_available()));
        assert!(methods
            .iter()
            .any(|method| method.id == LOGIN_METHOD_COOKIE_IMPORT && method.is_available()));
    }
}
