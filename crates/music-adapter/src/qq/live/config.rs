//! QQ 社区 Web 接口配置。
//!
//! 端点从环境变量读取，Cookie/票据可来自内存或 `0600` 会话文件。
//! `Debug` 为手写实现，凭据一律脱敏。

use super::super::auth::QqAuth;
use super::cookie::{default_cookie_file, CookieJar};
use std::env;
use std::fmt;
use std::path::{Path, PathBuf};

pub const DEFAULT_ENDPOINT: &str = "https://u.y.qq.com/cgi-bin/musicu.fcg";
pub const DEFAULT_DESC_ENDPOINT: &str =
    "https://c.y.qq.com/splcloud/fcgi-bin/fcg_get_singer_desc.fcg";
pub const DEFAULT_PUBLIC_PLAYLIST_ENDPOINT: &str =
    "https://c.y.qq.com/qzone/fcg-bin/fcg_ucc_getcdinfo_byids_cp.fcg";
pub const DEFAULT_SUBSCRIBE_ENDPOINT: &str =
    "https://c.y.qq.com/folder/fcgi-bin/fcg_qm_order_diss.fcg";
pub const DEFAULT_COMMENT_ENDPOINT: &str =
    "https://c.y.qq.com/base/fcgi-bin/fcg_global_comment_h5.fcg";
pub const DEFAULT_COMMENT_PRAISE_ENDPOINT: &str =
    "https://c.y.qq.com/base/fcgi-bin/fcg_global_comment_praise_h5.fcg";

/// 默认桌面浏览器 UA。QQ 的 Web 通道对 UA 有基本校验。
pub const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) \
AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

pub const ENV_COOKIE_FILE: &str = "QQ_COOKIE_FILE";

/// QQ 社区 Web 接口运行配置。
#[derive(Clone)]
pub struct QqLiveConfig {
    pub endpoint: String,
    /// 旧版歌手简介 XML 接口；现代接口的简介字段经常为空。
    pub desc_endpoint: String,
    /// 旧版公开歌单详情，用于把公开 `tid` 解析为内部 `dirid`。
    pub public_playlist_endpoint: String,
    /// 旧版歌单收藏 / 取消收藏接口。
    pub subscribe_endpoint: String,
    /// 旧版 H5 评论写接口（发评论 / 删除评论共用）。
    pub comment_endpoint: String,
    /// 旧版 H5 评论点赞接口。
    pub comment_praise_endpoint: String,
    pub user_agent: String,
    pub auth: QqAuth,
    /// 扫码登录后的会话文件；`None` 表示只在内存中使用。
    pub cookie_file: Option<PathBuf>,
    /// 取到直链后是否用 Range 请求校验可读，并在 403 时刷新一次 vkey。
    pub verify_playback: bool,
}

impl QqLiveConfig {
    /// 从环境变量构造。没有 Cookie 时是匿名配置，不报错。
    pub fn from_env() -> Self {
        let cookie_file = env_non_empty(ENV_COOKIE_FILE)
            .map(PathBuf::from)
            .or_else(default_cookie_file);
        Self {
            endpoint: env_non_empty("QQ_ENDPOINT").unwrap_or_else(|| DEFAULT_ENDPOINT.into()),
            desc_endpoint: env_non_empty("QQ_DESC_ENDPOINT")
                .unwrap_or_else(|| DEFAULT_DESC_ENDPOINT.into()),
            public_playlist_endpoint: env_non_empty("QQ_PUBLIC_PLAYLIST_ENDPOINT")
                .unwrap_or_else(|| DEFAULT_PUBLIC_PLAYLIST_ENDPOINT.into()),
            subscribe_endpoint: env_non_empty("QQ_SUBSCRIBE_ENDPOINT")
                .unwrap_or_else(|| DEFAULT_SUBSCRIBE_ENDPOINT.into()),
            comment_endpoint: env_non_empty("QQ_COMMENT_ENDPOINT")
                .unwrap_or_else(|| DEFAULT_COMMENT_ENDPOINT.into()),
            comment_praise_endpoint: env_non_empty("QQ_COMMENT_PRAISE_ENDPOINT")
                .unwrap_or_else(|| DEFAULT_COMMENT_PRAISE_ENDPOINT.into()),
            user_agent: env_non_empty("QQ_USER_AGENT").unwrap_or_else(|| DEFAULT_USER_AGENT.into()),
            auth: auth_from_env_or_file(cookie_file.as_deref()),
            cookie_file,
            verify_playback: !env_flag("QQ_SKIP_VERIFY"),
        }
    }

    /// 测试与高级调用方使用的显式配置。
    pub fn new(endpoint: impl Into<String>, auth: QqAuth, verify_playback: bool) -> Self {
        Self {
            endpoint: endpoint.into(),
            desc_endpoint: DEFAULT_DESC_ENDPOINT.into(),
            public_playlist_endpoint: DEFAULT_PUBLIC_PLAYLIST_ENDPOINT.into(),
            subscribe_endpoint: DEFAULT_SUBSCRIBE_ENDPOINT.into(),
            comment_endpoint: DEFAULT_COMMENT_ENDPOINT.into(),
            comment_praise_endpoint: DEFAULT_COMMENT_PRAISE_ENDPOINT.into(),
            user_agent: DEFAULT_USER_AGENT.into(),
            auth,
            cookie_file: None,
            verify_playback,
        }
    }

    /// 测试或私有网关可以替换歌手简介端点。
    pub fn with_desc_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.desc_endpoint = endpoint.into();
        self
    }

    pub fn with_public_playlist_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.public_playlist_endpoint = endpoint.into();
        self
    }

    pub fn with_subscribe_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.subscribe_endpoint = endpoint.into();
        self
    }

    pub fn with_comment_endpoints(
        mut self,
        endpoint: impl Into<String>,
        praise_endpoint: impl Into<String>,
    ) -> Self {
        self.comment_endpoint = endpoint.into();
        self.comment_praise_endpoint = praise_endpoint.into();
        self
    }
}

impl fmt::Debug for QqLiveConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QqLiveConfig")
            .field("endpoint", &self.endpoint)
            .field("desc_endpoint", &self.desc_endpoint)
            .field("public_playlist_endpoint", &self.public_playlist_endpoint)
            .field("subscribe_endpoint", &self.subscribe_endpoint)
            .field("comment_endpoint", &self.comment_endpoint)
            .field("comment_praise_endpoint", &self.comment_praise_endpoint)
            .field("user_agent", &self.user_agent)
            .field("auth", &self.auth)
            .field("cookie_file", &self.cookie_file)
            .field("verify_playback", &self.verify_playback)
            .finish()
    }
}

/// 环境变量优先；没有登录态时回退到扫码登录保存的会话文件。
fn auth_from_env_or_file(cookie_file: Option<&Path>) -> QqAuth {
    let from_env = QqAuth::from_env();
    if from_env.is_logged_in() {
        return from_env;
    }

    let Some(path) = cookie_file else {
        return from_env;
    };
    match CookieJar::load(path) {
        Ok(jar) => match jar.header() {
            Some(header) if jar.is_logged_in() => QqAuth::from_cookie(&header),
            _ => from_env,
        },
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "QQ 会话文件读取失败，按匿名处理");
            from_env
        }
    }
}

fn env_non_empty(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn env_flag(name: &str) -> bool {
    env::var(name)
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes"
            )
        })
        .unwrap_or(false)
}
