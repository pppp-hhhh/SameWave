//! 酷狗社区路由配置。
//!
//! 设备标识、签名材料、token、会员信息只从环境变量读入内存，不写磁盘、
//! 不进日志。代码不内置真实盐值或设备指纹。`Debug` 为手写实现，
//! 设备标识、token 与签名盐值一律脱敏。

use std::env;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const STANDARD_APPID: &str = "1005";
const STANDARD_CLIENTVER: &str = "20489";
const STANDARD_PAGE_ID: &str = "151369488";
const STANDARD_PID: &str = "2";
const STANDARD_PPAGE_ID: &str = "463467626,350369493,788954147";

const LITE_APPID: &str = "3116";
const LITE_CLIENTVER: &str = "11440";
const LITE_PAGE_ID: &str = "967177915";
const LITE_PID: &str = "411";
const LITE_PPAGE_ID: &str = "356753938,823673182,967485191";

const URL_CLIENTVER: &str = "11430";
const DEFAULT_USER_AGENT: &str = "Android15-1070-11083-46-0-DiscoveryDRADProtocol-wifi";
const DEFAULT_LOGIN_BASE_URL: &str = "https://login-user.kugou.com";
const DEFAULT_LOGIN_APPID: &str = "1001";
const DEFAULT_LOGIN_SRCAPPID: &str = "2919";
const DEFAULT_LOGIN_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) \
AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const SESSION_FILE: &str = "music-player/kugou-token.json";

/// 配置读取错误。
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("缺少环境变量 {0}")]
    Missing(&'static str),

    #[error("环境变量 {0} 为空")]
    Empty(&'static str),

    #[error(
        "缺少登录签名材料：请设置 KUGOU_LOGIN_SIGN_SALT（或 KUGOU_WEB_SIGN_SALT），\
         或在 macOS 运行 music login kugou 写入 Keychain"
    )]
    MissingLoginSalt,

    #[error("访问 macOS Keychain 失败: {0}")]
    Keychain(String),

    #[error(
        "当前系统不支持把签名材料存入系统钥匙串，请通过对应的 KUGOU_* \
         环境变量提供"
    )]
    KeychainUnsupported,

    #[error("同步签名材料失败: {0}")]
    SaltSync(String),
}

/// 标准版 / 概念版。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    Standard,
    Lite,
}

impl Edition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Lite => "lite",
        }
    }

    fn appid(self) -> &'static str {
        match self {
            Self::Standard => STANDARD_APPID,
            Self::Lite => LITE_APPID,
        }
    }

    fn clientver(self) -> &'static str {
        match self {
            Self::Standard => STANDARD_CLIENTVER,
            Self::Lite => LITE_CLIENTVER,
        }
    }

    fn page_id(self) -> &'static str {
        match self {
            Self::Standard => STANDARD_PAGE_ID,
            Self::Lite => LITE_PAGE_ID,
        }
    }

    fn pid(self) -> &'static str {
        match self {
            Self::Standard => STANDARD_PID,
            Self::Lite => LITE_PID,
        }
    }

    fn ppage_id(self) -> &'static str {
        match self {
            Self::Standard => STANDARD_PPAGE_ID,
            Self::Lite => LITE_PPAGE_ID,
        }
    }

    /// 概念版搜索要求单独覆盖 clientver。
    fn search_clientver(self) -> Option<&'static str> {
        match self {
            Self::Standard => None,
            Self::Lite => Some("201"),
        }
    }
}

/// 设备标识。缺失时由调用方显式报错或生成占位值。
#[derive(Clone, PartialEq, Eq)]
pub struct DeviceConfig {
    pub dfid: String,
    pub mid: String,
    pub uuid: String,
}

impl fmt::Debug for DeviceConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceConfig")
            .field("dfid", &"<redacted>")
            .field("mid", &"<redacted>")
            .field("uuid", &"<redacted>")
            .finish()
    }
}

/// 扫码登录成功后保存的会话。
///
/// 只落盘 token、userid 与登录时使用的设备标识；`Debug` 不输出凭据。
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct StoredSession {
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub userid: Option<String>,
    #[serde(default)]
    pub nickname: Option<String>,
    #[serde(default)]
    pub vip_token: Option<String>,
    #[serde(default)]
    pub vip_type: Option<String>,
    #[serde(default)]
    pub dfid: Option<String>,
    #[serde(default)]
    pub mid: Option<String>,
    #[serde(default)]
    pub uuid: Option<String>,
}

impl StoredSession {
    pub fn is_logged_in(&self) -> bool {
        !self.token.trim().is_empty()
    }
}

impl fmt::Debug for StoredSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredSession")
            .field(
                "token",
                &self
                    .token
                    .is_empty()
                    .then_some("<empty>")
                    .unwrap_or("<redacted>"),
            )
            .field("userid", &self.userid.as_ref().map(|_| "<redacted>"))
            .field("nickname", &self.nickname)
            .field("vip_token", &self.vip_token.as_ref().map(|_| "<redacted>"))
            .field("vip_type", &self.vip_type)
            .field("dfid", &self.dfid.as_ref().map(|_| "<redacted>"))
            .field("mid", &self.mid.as_ref().map(|_| "<redacted>"))
            .field("uuid", &self.uuid)
            .finish()
    }
}

/// 读取用户配置目录中的酷狗会话；文件不存在或损坏时返回 `None`。
pub fn load_session() -> Option<StoredSession> {
    let path = session_file_path()?;
    load_session_from_path(&path)
}

pub(crate) fn load_session_from_path(path: &Path) -> Option<StoredSession> {
    let bytes = fs::read(path).ok()?;
    let session: StoredSession = serde_json::from_slice(&bytes).ok()?;
    session.is_logged_in().then_some(session)
}

/// 保存会话到用户配置目录。Unix 下文件权限为 0600。
pub fn save_session(session: &StoredSession) -> std::io::Result<()> {
    let path = session_file_path().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "无法确定酷狗会话保存目录")
    })?;
    save_session_to(&path, session)
}

/// 删除用户配置目录中的酷狗会话文件。
///
/// 返回是否真的删除了文件；不存在时返回 `false`。
pub fn clear_session() -> std::io::Result<bool> {
    let Some(path) = session_file_path() else {
        return Ok(false);
    };
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub(crate) fn save_session_to(path: &Path, session: &StoredSession) -> std::io::Result<()> {
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        let created = !dir.exists();
        fs::create_dir_all(dir)?;
        if created {
            set_private_dir_permissions(dir)?;
        }
    }

    let bytes = serde_json::to_vec_pretty(session)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    set_private_file_permissions(&tmp)?;
    fs::rename(&tmp, path)?;
    set_private_file_permissions(path)?;
    Ok(())
}

fn session_file_path() -> Option<PathBuf> {
    if let Some(path) = optional_env("KUGOU_TOKEN_FILE") {
        return Some(PathBuf::from(path));
    }
    if let Some(dir) = optional_env("XDG_CONFIG_HOME") {
        return Some(PathBuf::from(dir).join(SESSION_FILE));
    }
    if cfg!(windows) {
        return optional_env("APPDATA").map(|dir| PathBuf::from(dir).join(SESSION_FILE));
    }
    optional_env("HOME").map(|dir| PathBuf::from(dir).join(".config").join(SESSION_FILE))
}

/// 扫码登录配置。与网关配置分开：登录只需要 web 签名材料与设备标识。
#[derive(Clone)]
pub struct LoginConfig {
    pub base_url: String,
    pub edition: Edition,
    /// 登录接口的 appid（二维码 key / 轮询）。
    pub appid: String,
    /// 二维码文本与最终 token 对应的平台 appid。
    pub platform_appid: String,
    pub srcappid: String,
    pub clientver: String,
    pub device: DeviceConfig,
    pub sign_salt: String,
    pub user_agent: String,
    /// 登录 token 刷新接口的固定 AES key/iv；不在代码中内置，只从环境注入。
    pub token_aes_key: Option<String>,
    pub token_aes_iv: Option<String>,
    /// 微信扫码登录的开放平台 appid/secret；只从环境注入。
    pub wx_appid: Option<String>,
    pub wx_secret: Option<String>,
    pub wx_api_base_url: String,
    pub wx_open_base_url: String,
    pub wx_long_base_url: String,
    /// 会话保存路径；`None` 表示只在内存中使用。
    pub session_file: Option<PathBuf>,
}

impl LoginConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let sign_salt = login_sign_salt()?.ok_or(ConfigError::MissingLoginSalt)?;
        Self::from_env_with_salt(sign_salt)
    }

    /// 使用调用方已经解析好的签名材料构造配置。
    pub fn from_env_with_salt(sign_salt: impl Into<String>) -> Result<Self, ConfigError> {
        let edition = edition_from_env();
        let stored = load_session();

        Ok(Self {
            edition,
            base_url: optional_env("KUGOU_LOGIN_BASE_URL")
                .unwrap_or_else(|| DEFAULT_LOGIN_BASE_URL.into())
                .trim_end_matches('/')
                .to_string(),
            appid: optional_env("KUGOU_LOGIN_APPID").unwrap_or_else(|| DEFAULT_LOGIN_APPID.into()),
            platform_appid: optional_env("KUGOU_LOGIN_PLATFORM_APPID")
                .unwrap_or_else(|| edition.appid().into()),
            srcappid: optional_env("KUGOU_LOGIN_SRCAPPID")
                .unwrap_or_else(|| DEFAULT_LOGIN_SRCAPPID.into()),
            clientver: optional_env("KUGOU_LOGIN_CLIENTVER")
                .unwrap_or_else(|| edition.clientver().into()),
            device: DeviceConfig {
                dfid: optional_env("KUGOU_DFID")
                    .or_else(|| stored.as_ref().and_then(|s| s.dfid.clone()))
                    .unwrap_or_else(generate_dfid),
                mid: optional_env("KUGOU_MID")
                    .or_else(|| stored.as_ref().and_then(|s| s.mid.clone()))
                    .unwrap_or_else(generate_mid),
                uuid: optional_env("KUGOU_UUID")
                    .or_else(|| stored.as_ref().and_then(|s| s.uuid.clone()))
                    .unwrap_or_else(|| "-".into()),
            },
            sign_salt: sign_salt.into(),
            user_agent: optional_env("KUGOU_LOGIN_USER_AGENT")
                .unwrap_or_else(|| DEFAULT_LOGIN_USER_AGENT.into()),
            token_aes_key: optional_env("KUGOU_LOGIN_AES_KEY"),
            token_aes_iv: optional_env("KUGOU_LOGIN_AES_IV"),
            wx_appid: optional_env("KUGOU_WX_APPID"),
            wx_secret: optional_env("KUGOU_WX_SECRET"),
            wx_api_base_url: optional_env("KUGOU_WX_API_BASE_URL")
                .unwrap_or_else(|| "https://api.weixin.qq.com".into())
                .trim_end_matches('/')
                .to_string(),
            wx_open_base_url: optional_env("KUGOU_WX_OPEN_BASE_URL")
                .unwrap_or_else(|| "https://open.weixin.qq.com".into())
                .trim_end_matches('/')
                .to_string(),
            wx_long_base_url: optional_env("KUGOU_WX_LONG_BASE_URL")
                .unwrap_or_else(|| "https://long.open.weixin.qq.com".into())
                .trim_end_matches('/')
                .to_string(),
            session_file: optional_env("KUGOU_TOKEN_FILE")
                .map(PathBuf::from)
                .or_else(session_file_path),
        })
    }

    /// 测试与显式调用方使用的构造方式。
    pub fn new(base_url: impl Into<String>, sign_salt: impl Into<String>) -> Self {
        Self {
            edition: Edition::Standard,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            appid: DEFAULT_LOGIN_APPID.into(),
            platform_appid: STANDARD_APPID.into(),
            srcappid: DEFAULT_LOGIN_SRCAPPID.into(),
            clientver: STANDARD_CLIENTVER.into(),
            device: DeviceConfig {
                dfid: "test-dfid".into(),
                mid: "test-mid".into(),
                uuid: "test-uuid".into(),
            },
            sign_salt: sign_salt.into(),
            user_agent: DEFAULT_LOGIN_USER_AGENT.into(),
            token_aes_key: None,
            token_aes_iv: None,
            wx_appid: None,
            wx_secret: None,
            wx_api_base_url: "https://api.weixin.qq.com".into(),
            wx_open_base_url: "https://open.weixin.qq.com".into(),
            wx_long_base_url: "https://long.open.weixin.qq.com".into(),
            session_file: None,
        }
    }

    pub fn with_session_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.session_file = Some(path.into());
        self
    }

    pub fn with_token_cipher(mut self, key: impl Into<String>, iv: impl Into<String>) -> Self {
        self.token_aes_key = Some(key.into());
        self.token_aes_iv = Some(iv.into());
        self
    }

    pub fn with_wechat(mut self, appid: impl Into<String>, secret: impl Into<String>) -> Self {
        self.wx_appid = Some(appid.into());
        self.wx_secret = Some(secret.into());
        self
    }

    pub fn with_wechat_bases(
        mut self,
        api: impl Into<String>,
        open: impl Into<String>,
        long: impl Into<String>,
    ) -> Self {
        self.wx_api_base_url = api.into().trim_end_matches('/').to_string();
        self.wx_open_base_url = open.into().trim_end_matches('/').to_string();
        self.wx_long_base_url = long.into().trim_end_matches('/').to_string();
        self
    }
}

/// 解析酷狗登录签名材料。
///
/// 优先级：`KUGOU_LOGIN_SIGN_SALT` → `KUGOU_WEB_SIGN_SALT` → macOS Keychain。
/// 返回 `None` 表示三者都没有配置。
pub fn login_sign_salt() -> Result<Option<String>, ConfigError> {
    if let Some(salt) =
        optional_env("KUGOU_LOGIN_SIGN_SALT").or_else(|| optional_env("KUGOU_WEB_SIGN_SALT"))
    {
        return Ok(Some(salt));
    }
    super::keychain::load(super::keychain::Item::Login)
}

/// 解析社区网关请求签名材料。
///
/// 优先级：`KUGOU_SIGN_SALT` → macOS Keychain。
pub fn gateway_sign_salt() -> Result<Option<String>, ConfigError> {
    if let Some(salt) = optional_env("KUGOU_SIGN_SALT") {
        return Ok(Some(salt));
    }
    super::keychain::load(super::keychain::Item::Sign)
}

/// 解析取流 key 签名材料。
///
/// 优先级：`KUGOU_URL_KEY_SALT` → macOS Keychain。
pub fn url_key_sign_salt() -> Result<Option<String>, ConfigError> {
    if let Some(salt) = optional_env("KUGOU_URL_KEY_SALT") {
        return Ok(Some(salt));
    }
    super::keychain::load(super::keychain::Item::UrlKey)
}

/// 提示用户在终端隐藏输入登录签名材料并写入系统钥匙串。
///
/// 当前只支持 macOS；其他系统返回 `ConfigError::KeychainUnsupported`。
pub fn store_login_sign_salt_interactive() -> Result<(), ConfigError> {
    super::keychain::store_interactive(super::keychain::Item::Login)
}

impl fmt::Debug for LoginConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoginConfig")
            .field("base_url", &self.base_url)
            .field("appid", &self.appid)
            .field("platform_appid", &self.platform_appid)
            .field("srcappid", &self.srcappid)
            .field("clientver", &self.clientver)
            .field("device", &self.device)
            .field("sign_salt", &"<redacted>")
            .field("user_agent", &self.user_agent)
            .field("session_file", &self.session_file)
            .finish()
    }
}

/// 酷狗社区路由运行配置。
#[derive(Clone)]
pub struct LiveConfig {
    pub base_url: String,
    /// 公开移动端搜索接口。匿名可用，不携带登录 Cookie。
    pub mobile_base_url: String,
    /// 公开歌曲信息 / 试听取流接口。
    pub songinfo_base_url: String,
    /// 公开歌词搜索与下载接口。
    pub lyric_base_url: String,
    /// 会员信息接口。
    pub vip_base_url: String,
    /// 相似歌曲接口。
    pub similar_base_url: String,
    /// 云盘接口。
    pub cloud_base_url: String,
    /// 用户资料接口。
    pub user_base_url: String,
    /// 关注/粉丝接口。
    pub relation_base_url: String,
    pub edition: Edition,
    pub appid: String,
    pub clientver: String,
    pub search_clientver: Option<String>,
    pub url_clientver: String,
    pub sign_salt: String,
    pub url_key_salt: String,
    pub page_id: String,
    pub pid: String,
    pub ppage_id: String,
    pub device: DeviceConfig,
    pub token: Option<String>,
    pub userid: Option<String>,
    pub vip_token: Option<String>,
    pub vip_type: Option<String>,
    pub nickname: Option<String>,
    pub user_agent: String,
}

impl LiveConfig {
    /// 从环境变量构造。
    ///
    /// 公开接口不要求签名材料；社区网关在 `KUGOU_SIGN_SALT` 与
    /// `KUGOU_URL_KEY_SALT`（环境变量或 macOS Keychain）同时就绪时启用。
    /// 设备标识缺失时生成随机的本地值，不读取也不伪造真实设备指纹。
    pub fn from_env() -> Result<Self, ConfigError> {
        let edition = edition_from_env();
        let stored = load_session();

        Ok(Self {
            base_url: optional_env("KUGOU_BASE_URL")
                .unwrap_or_else(|| "https://gateway.kugou.com".into())
                .trim_end_matches('/')
                .to_string(),
            mobile_base_url: optional_env("KUGOU_MOBILE_BASE_URL")
                .unwrap_or_else(|| "https://mobileservice.kugou.com".into())
                .trim_end_matches('/')
                .to_string(),
            songinfo_base_url: optional_env("KUGOU_SONGINFO_BASE_URL")
                .unwrap_or_else(|| "https://m.kugou.com".into())
                .trim_end_matches('/')
                .to_string(),
            lyric_base_url: optional_env("KUGOU_LYRIC_BASE_URL")
                .unwrap_or_else(|| "https://lyrics.kugou.com".into())
                .trim_end_matches('/')
                .to_string(),
            vip_base_url: optional_env("KUGOU_VIP_BASE_URL")
                .unwrap_or_else(|| "https://kugouvip.kugou.com".into())
                .trim_end_matches('/')
                .to_string(),
            similar_base_url: optional_env("KUGOU_SIMILAR_BASE_URL")
                .unwrap_or_else(|| "https://listkmrp3cdnretry.kugou.com".into())
                .trim_end_matches('/')
                .to_string(),
            cloud_base_url: optional_env("KUGOU_CLOUD_BASE_URL")
                .unwrap_or_else(|| "https://mcloudservice.kugou.com".into())
                .trim_end_matches('/')
                .to_string(),
            user_base_url: optional_env("KUGOU_USER_BASE_URL")
                .unwrap_or_else(|| "https://usercenter.kugou.com".into())
                .trim_end_matches('/')
                .to_string(),
            relation_base_url: optional_env("KUGOU_RELATION_BASE_URL")
                .unwrap_or_else(|| "https://relationuser.kugou.com".into())
                .trim_end_matches('/')
                .to_string(),
            edition,
            appid: optional_env("KUGOU_APPID").unwrap_or_else(|| edition.appid().into()),
            clientver: optional_env("KUGOU_CLIENTVER")
                .unwrap_or_else(|| edition.clientver().into()),
            search_clientver: optional_env("KUGOU_SEARCH_CLIENTVER")
                .or_else(|| edition.search_clientver().map(str::to_string)),
            url_clientver: optional_env("KUGOU_URL_CLIENTVER")
                .unwrap_or_else(|| URL_CLIENTVER.into()),
            sign_salt: gateway_sign_salt()?.unwrap_or_default(),
            url_key_salt: url_key_sign_salt()?.unwrap_or_default(),
            page_id: optional_env("KUGOU_PAGE_ID").unwrap_or_else(|| edition.page_id().into()),
            pid: optional_env("KUGOU_PID").unwrap_or_else(|| edition.pid().into()),
            ppage_id: optional_env("KUGOU_PPAGE_ID").unwrap_or_else(|| edition.ppage_id().into()),
            device: DeviceConfig {
                dfid: optional_env("KUGOU_DFID")
                    .or_else(|| stored.as_ref().and_then(|s| s.dfid.clone()))
                    .unwrap_or_else(generate_dfid),
                mid: optional_env("KUGOU_MID")
                    .or_else(|| stored.as_ref().and_then(|s| s.mid.clone()))
                    .unwrap_or_else(generate_mid),
                uuid: optional_env("KUGOU_UUID")
                    .or_else(|| stored.as_ref().and_then(|s| s.uuid.clone()))
                    .unwrap_or_else(|| "-".into()),
            },
            token: optional_env("KUGOU_TOKEN")
                .or_else(|| stored.as_ref().map(|s| s.token.clone()))
                .filter(|token| !token.trim().is_empty()),
            userid: optional_env("KUGOU_USERID")
                .or_else(|| stored.as_ref().and_then(|s| s.userid.clone())),
            vip_token: optional_env("KUGOU_VIP_TOKEN")
                .or_else(|| stored.as_ref().and_then(|s| s.vip_token.clone())),
            vip_type: optional_env("KUGOU_VIP_TYPE")
                .or_else(|| stored.as_ref().and_then(|s| s.vip_type.clone())),
            nickname: optional_env("KUGOU_NICKNAME")
                .or_else(|| stored.as_ref().and_then(|s| s.nickname.clone())),
            user_agent: optional_env("KUGOU_USER_AGENT")
                .unwrap_or_else(|| DEFAULT_USER_AGENT.into()),
        })
    }

    /// 社区网关需要两段外部签名材料；缺少时仍可使用公开接口。
    pub fn signed_gateway_ready(&self) -> bool {
        !self.sign_salt.trim().is_empty() && !self.url_key_salt.trim().is_empty()
    }
}

impl fmt::Debug for LiveConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LiveConfig")
            .field("base_url", &self.base_url)
            .field("mobile_base_url", &self.mobile_base_url)
            .field("songinfo_base_url", &self.songinfo_base_url)
            .field("lyric_base_url", &self.lyric_base_url)
            .field("vip_base_url", &self.vip_base_url)
            .field("similar_base_url", &self.similar_base_url)
            .field("cloud_base_url", &self.cloud_base_url)
            .field("user_base_url", &self.user_base_url)
            .field("relation_base_url", &self.relation_base_url)
            .field("edition", &self.edition)
            .field("appid", &self.appid)
            .field("clientver", &self.clientver)
            .field("search_clientver", &self.search_clientver)
            .field("url_clientver", &self.url_clientver)
            .field("sign_salt", &"<redacted>")
            .field("url_key_salt", &"<redacted>")
            .field("page_id", &self.page_id)
            .field("pid", &self.pid)
            .field("ppage_id", &self.ppage_id)
            .field("device", &self.device)
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .field("userid", &self.userid.as_ref().map(|_| "<redacted>"))
            .field("vip_token", &self.vip_token.as_ref().map(|_| "<redacted>"))
            .field("vip_type", &self.vip_type)
            .field("nickname", &self.nickname)
            .field("user_agent", &self.user_agent)
            .finish()
    }
}

fn optional_env(name: &'static str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn edition_from_env() -> Edition {
    match optional_env("KUGOU_EDITION")
        .unwrap_or_else(|| "standard".to_string())
        .to_ascii_lowercase()
        .as_str()
    {
        "lite" | "concept" | "youth" => Edition::Lite,
        _ => Edition::Standard,
    }
}

fn generate_mid() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let pid = u128::from(std::process::id());
    format!("{:032x}", nanos ^ (pid << 96))
}

fn generate_dfid() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let pid = u128::from(std::process::id()) << 37;
    format!("{:032x}", nanos.rotate_left(17) ^ pid)
}

#[cfg(unix)]
fn set_private_file_permissions(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn set_private_file_permissions(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn set_private_dir_permissions(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn set_private_dir_permissions(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::ConfigError;

    #[test]
    fn missing_login_salt_points_to_setup_paths() {
        let message = ConfigError::MissingLoginSalt.to_string();
        assert!(message.contains("KUGOU_LOGIN_SIGN_SALT"));
        assert!(message.contains("music login kugou"));
    }
}
