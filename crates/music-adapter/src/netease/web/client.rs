//! 网易云网页版请求客户端。
//!
//! 只有 Cookie 会话，不引入 appId / RSA 签名。
//! 每次响应都会合并 `Set-Cookie`；错误信息不回传 URL、Cookie 或响应体。

use super::config::NeteaseWebConfig;
use super::cookie::CookieJar;
use crate::netease::ID;
use music_core::PlatformError;
use reqwest::header::{HeaderMap, ACCEPT, COOKIE, ORIGIN, REFERER, SET_COOKIE, USER_AGENT};
use reqwest::{Client, RequestBuilder, StatusCode};
use serde::de::DeserializeOwned;
use std::sync::RwLock;
use std::time::Duration;

pub const REFERER_URL: &str = "https://music.163.com/";

#[derive(Clone)]
pub struct WebClient {
    http: Client,
    config: NeteaseWebConfig,
    cookies: std::sync::Arc<RwLock<CookieJar>>,
}

impl WebClient {
    pub fn new(config: NeteaseWebConfig) -> Result<Self, PlatformError> {
        let http = Client::builder()
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(10))
            .user_agent(&config.user_agent)
            .build()
            .map_err(|_| PlatformError::Network {
                platform: ID,
                message: "网页 HTTP 客户端初始化失败".into(),
            })?;

        // 显式注入的 Cookie（环境变量或导入）是本次会话的唯一来源，
        // 不与旧文件合并，避免用旧登录态“验证”新 Cookie。
        let mut cookies = if config.initial_cookie.is_some() {
            CookieJar::default()
        } else {
            match &config.cookie_file {
                Some(path) => {
                    CookieJar::load(path).map_err(|error| PlatformError::BadResponse {
                        platform: ID,
                        message: format!("网页 Cookie 文件读取失败: {error}"),
                    })?
                }
                None => CookieJar::default(),
            }
        };
        if let Some(cookie) = &config.initial_cookie {
            cookies.merge_header(cookie);
        }

        Ok(Self {
            http,
            config,
            cookies: std::sync::Arc::new(RwLock::new(cookies)),
        })
    }

    pub fn config(&self) -> &NeteaseWebConfig {
        &self.config
    }

    pub async fn get_json<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(String, String)],
    ) -> Result<T, PlatformError> {
        let url = format!("{}{}", self.config.base_url, path);
        let request = self.with_headers(self.http.get(url).query(params), None);
        self.send_json(request).await
    }

    pub async fn post_form_json<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(String, String)],
    ) -> Result<T, PlatformError> {
        let url = format!("{}{}", self.config.base_url, path);
        self.post_form_json_at(&url, params, None).await
    }

    /// 向绝对 URL 发送表单 POST，并可选覆盖 User-Agent。
    pub async fn post_form_json_at<T: DeserializeOwned>(
        &self,
        url: &str,
        params: &[(String, String)],
        user_agent: Option<&str>,
    ) -> Result<T, PlatformError> {
        let request = self.with_headers(self.http.post(url).form(params), user_agent);
        self.send_json(request).await
    }

    pub fn is_logged_in(&self) -> bool {
        self.read_cookies().is_logged_in()
    }

    /// 写操作所需的 `__csrf`。未登录或缺少该 Cookie 时直接报错。
    pub fn csrf_token(&self) -> Result<String, PlatformError> {
        if !self.is_logged_in() {
            return Err(PlatformError::Unauthorized { platform: ID });
        }
        self.read_cookies()
            .get("__csrf")
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .map(str::to_string)
            .ok_or_else(|| PlatformError::BadResponse {
                platform: ID,
                message: "网页 Cookie 缺少 __csrf，无法执行歌单写操作；请重新执行 login".into(),
            })
    }

    pub fn cookie_count(&self) -> usize {
        self.read_cookies().len()
    }

    pub fn has_cookie(&self, name: &str) -> bool {
        self.read_cookies()
            .get(name)
            .is_some_and(|value| !value.trim().is_empty())
    }

    /// 合并 JSON 里返回的 Cookie 字符串（少数网关版本会这样返回）。
    pub fn merge_cookie_header(&self, header: &str) {
        self.write_cookies().merge_header(header);
    }

    pub fn save_cookies(&self) -> Result<(), PlatformError> {
        let Some(path) = &self.config.cookie_file else {
            return Ok(());
        };
        self.read_cookies()
            .save(path)
            .map_err(|error| PlatformError::BadResponse {
                platform: ID,
                message: format!("网页 Cookie 保存失败: {error}"),
            })
    }

    fn with_headers(&self, request: RequestBuilder, user_agent: Option<&str>) -> RequestBuilder {
        let mut request = request
            .header(REFERER, REFERER_URL)
            .header(ORIGIN, "https://music.163.com")
            .header(ACCEPT, "application/json, text/plain, */*");
        if let Some(user_agent) = user_agent {
            request = request.header(USER_AGENT, user_agent);
        }
        if let Some(cookie) = self.read_cookies().header() {
            request = request.header(COOKIE, cookie);
        }
        request
    }

    async fn send_json<T: DeserializeOwned>(
        &self,
        request: RequestBuilder,
    ) -> Result<T, PlatformError> {
        let response = request.send().await.map_err(map_request_error)?;
        let status = response.status();
        let headers = response.headers().clone();
        let body = response.text().await.map_err(|_| PlatformError::Network {
            platform: ID,
            message: "网页响应体读取失败".into(),
        })?;

        self.capture_set_cookies(&headers);

        if !status.is_success() {
            return Err(map_status(status));
        }

        serde_json::from_str(&body).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("网页响应不是预期 JSON: {error}"),
        })
    }

    fn capture_set_cookies(&self, headers: &HeaderMap) {
        let values = headers.get_all(SET_COOKIE);
        if values.iter().next().is_none() {
            return;
        }
        let mut cookies = self.write_cookies();
        for value in values {
            if let Ok(text) = value.to_str() {
                cookies.merge_set_cookie(text);
            }
        }
    }

    fn read_cookies(&self) -> std::sync::RwLockReadGuard<'_, CookieJar> {
        self.cookies
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write_cookies(&self) -> std::sync::RwLockWriteGuard<'_, CookieJar> {
        self.cookies
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

pub fn ensure_ok(code: Option<i64>, message: &Option<String>) -> Result<(), PlatformError> {
    match code {
        Some(200) => Ok(()),
        Some(301) => Err(PlatformError::Unauthorized { platform: ID }),
        Some(401) => {
            // 网易云网页接口也会用 401 表示业务拒绝（例如“下架歌曲无法收藏”）。
            // 只有缺少消息或消息明确提到登录时，才按登录态失效处理。
            let text = message.as_deref().map(str::trim).unwrap_or_default();
            if text.is_empty() || looks_like_login_error(text) {
                Err(PlatformError::Unauthorized { platform: ID })
            } else {
                Err(PlatformError::unavailable(
                    ID,
                    format!("网页接口拒绝操作: {text}"),
                ))
            }
        }
        Some(403 | 429 | -460 | -462) => Err(PlatformError::RiskControl {
            platform: ID,
            message: "网页接口要求额外验证或触发限流".into(),
        }),
        Some(code) => Err(PlatformError::BadResponse {
            platform: ID,
            message: format!(
                "网页接口返回 code={code}: {}",
                message.as_deref().unwrap_or("未知错误")
            ),
        }),
        None => Err(PlatformError::BadResponse {
            platform: ID,
            message: "网页接口缺少 code".into(),
        }),
    }
}

fn looks_like_login_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    message.contains("登录")
        || message.contains("登陆")
        || message.contains("未授权")
        || lower.contains("login")
        || lower.contains("unauthorized")
}

fn map_request_error(error: reqwest::Error) -> PlatformError {
    let message = if error.is_timeout() {
        "网页请求超时"
    } else if error.is_connect() {
        "网页连接失败"
    } else if error.is_decode() {
        "网页响应解析失败"
    } else {
        "网页请求失败"
    };
    PlatformError::Network {
        platform: ID,
        message: message.into(),
    }
}

fn map_status(status: StatusCode) -> PlatformError {
    if status == StatusCode::UNAUTHORIZED {
        return PlatformError::Unauthorized { platform: ID };
    }
    if status == StatusCode::FORBIDDEN || status == StatusCode::TOO_MANY_REQUESTS {
        return PlatformError::RiskControl {
            platform: ID,
            message: format!("网页接口返回 HTTP {}", status.as_u16()),
        };
    }
    PlatformError::Network {
        platform: ID,
        message: format!("网页接口返回 HTTP {}", status.as_u16()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_401_keeps_business_errors_distinct_from_login_failures() {
        let unauthorized = ensure_ok(Some(401), &None).unwrap_err();
        assert!(matches!(unauthorized, PlatformError::Unauthorized { .. }));

        let login = ensure_ok(Some(401), &Some("请先登录".into())).unwrap_err();
        assert!(matches!(login, PlatformError::Unauthorized { .. }));

        let removed = ensure_ok(Some(401), &Some("下架歌曲无法收藏".into())).unwrap_err();
        match removed {
            PlatformError::Unavailable { reason, .. } => {
                assert!(reason.contains("下架歌曲无法收藏"));
            }
            other => panic!("下架歌曲应映射为不可用，实际为 {other:?}"),
        }
    }
}
