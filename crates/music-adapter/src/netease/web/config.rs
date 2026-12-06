//! 网易云网页版运行配置。
//!
//! 网页版只需要 Cookie 会话，不需要 appId、私钥或 accessToken。
//! Cookie 文件默认放在用户配置目录，`Debug` 只显示是否已加载，不打印值。

use std::env;
use std::fmt;
use std::path::PathBuf;

pub const DEFAULT_BASE_URL: &str = "https://music.163.com";
pub const DEFAULT_LOGIN_BASE_URL: &str = "https://music.163.com/login";
pub const DEFAULT_LOGIN_API_BASE_URL: &str = "https://interface.music.163.com";
pub const DEFAULT_LOGIN_USER_AGENT: &str = "NeteaseMusicDesktop/3.0.18";
pub const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) \
AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

pub const ENV_BASE_URL: &str = "NETEASE_WEB_BASE_URL";
pub const ENV_LOGIN_BASE_URL: &str = "NETEASE_WEB_LOGIN_BASE_URL";
pub const ENV_LOGIN_API_BASE_URL: &str = "NETEASE_WEB_LOGIN_API_BASE_URL";
pub const ENV_LOGIN_USER_AGENT: &str = "NETEASE_WEB_LOGIN_USER_AGENT";
pub const ENV_USER_AGENT: &str = "NETEASE_WEB_USER_AGENT";
pub const ENV_COOKIE: &str = "NETEASE_WEB_COOKIE";
pub const ENV_COOKIE_FILE: &str = "NETEASE_WEB_COOKIE_FILE";

/// 网页版运行配置。
#[derive(Clone)]
pub struct NeteaseWebConfig {
    pub base_url: String,
    /// 二维码内容使用的网页登录地址。
    pub login_base_url: String,
    /// 二维码 key / 轮询接口所在的域名。
    pub login_api_base_url: String,
    /// 登录接口使用客户端 UA，避免网页 UA 触发额外校验。
    pub login_user_agent: String,
    pub user_agent: String,
    /// Cookie 持久化路径；`None` 表示只在内存中保存。
    pub cookie_file: Option<PathBuf>,
    /// 可选的初始 Cookie，优先级高于 Cookie 文件。
    pub initial_cookie: Option<String>,
}

impl NeteaseWebConfig {
    pub fn from_env() -> Self {
        Self {
            base_url: env_non_empty(ENV_BASE_URL)
                .unwrap_or_else(|| DEFAULT_BASE_URL.into())
                .trim_end_matches('/')
                .to_string(),
            login_base_url: env_non_empty(ENV_LOGIN_BASE_URL)
                .unwrap_or_else(|| DEFAULT_LOGIN_BASE_URL.into()),
            login_api_base_url: env_non_empty(ENV_LOGIN_API_BASE_URL)
                .unwrap_or_else(|| DEFAULT_LOGIN_API_BASE_URL.into())
                .trim_end_matches('/')
                .to_string(),
            login_user_agent: env_non_empty(ENV_LOGIN_USER_AGENT)
                .unwrap_or_else(|| DEFAULT_LOGIN_USER_AGENT.into()),
            user_agent: env_non_empty(ENV_USER_AGENT).unwrap_or_else(|| DEFAULT_USER_AGENT.into()),
            cookie_file: env_non_empty(ENV_COOKIE_FILE)
                .map(PathBuf::from)
                .or_else(default_cookie_file),
            initial_cookie: env_non_empty(ENV_COOKIE),
        }
    }

    /// 测试与高级调用方使用的显式配置。
    pub fn new(base_url: impl Into<String>, cookie_file: Option<PathBuf>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            login_base_url: DEFAULT_LOGIN_BASE_URL.into(),
            login_api_base_url: DEFAULT_LOGIN_API_BASE_URL.into(),
            login_user_agent: DEFAULT_LOGIN_USER_AGENT.into(),
            user_agent: DEFAULT_USER_AGENT.into(),
            cookie_file,
            initial_cookie: None,
        }
    }

    pub fn with_initial_cookie(mut self, cookie: impl Into<String>) -> Self {
        self.initial_cookie = Some(cookie.into());
        self
    }

    pub fn with_login_api_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.login_api_base_url = base_url.into().trim_end_matches('/').to_string();
        self
    }

    pub fn with_login_user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.login_user_agent = user_agent.into();
        self
    }
}

impl fmt::Debug for NeteaseWebConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NeteaseWebConfig")
            .field("base_url", &self.base_url)
            .field("login_base_url", &self.login_base_url)
            .field("login_api_base_url", &self.login_api_base_url)
            .field("login_user_agent", &self.login_user_agent)
            .field("user_agent", &self.user_agent)
            .field("cookie_file", &self.cookie_file)
            .field(
                "initial_cookie",
                &self.initial_cookie.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

pub fn default_cookie_file() -> Option<PathBuf> {
    let home = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE"))?;
    Some(
        PathBuf::from(home)
            .join(".config")
            .join("music-player")
            .join("netease-web-cookie.json"),
    )
}

fn env_non_empty(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
