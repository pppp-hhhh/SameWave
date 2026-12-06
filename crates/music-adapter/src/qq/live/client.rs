//! QQ 社区 Web 网关客户端。
//!
//! 只负责发请求、带公共 Header、检查外层与业务块错误；
//! 搜索 / 详情 / 取流各自的信封与映射在对应模块里。
//! 不实现 `zzc` / `ag-1` 签名，命中签名要求时明确报不可用。

use super::auth_refresh;
use super::config::QqLiveConfig;
use super::error::{ensure_block, ensure_envelope, map_http};
use crate::qq::auth::QqAuth;
use crate::qq::ID;
use crate::utils::HttpClient;
use music_core::PlatformError;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::sync::Mutex;

pub const REFERER: &str = "https://y.qq.com/";
pub const ORIGIN: &str = "https://y.qq.com";

/// QQ 社区 Web 网关客户端。
#[derive(Clone)]
pub struct QqClient {
    http: HttpClient,
    config: QqLiveConfig,
    refresh_lock: Arc<Mutex<()>>,
}

impl QqClient {
    pub fn new(config: QqLiveConfig) -> Result<Self, PlatformError> {
        let http = HttpClient::new().map_err(map_http)?;
        Ok(Self {
            http,
            config,
            refresh_lock: Arc::new(Mutex::new(())),
        })
    }

    pub fn config(&self) -> &QqLiveConfig {
        &self.config
    }

    /// 发 JSON POST。外层 `code` 与常见 `req*` 业务块先统一检查；
    /// 登录票据过期时单飞刷新一次，再重试原请求。
    pub async fn post(&self, body: &Value) -> Result<Value, PlatformError> {
        let before_key = self.config.auth.authst();
        match self.request_once(body).await {
            Err(PlatformError::Unauthorized { .. }) if self.config.auth.is_logged_in() => {
                let lock = self.refresh_lock.clone();
                let _guard = lock.lock().await;
                if self.config.auth.authst() == before_key
                    && auth_refresh::refresh(self).await.is_err()
                {
                    return Err(PlatformError::Unauthorized { platform: ID });
                }
                drop(_guard);
                self.request_once(body).await
            }
            other => other,
        }
    }

    async fn request_once(&self, body: &Value) -> Result<Value, PlatformError> {
        let value: Value = self
            .http
            .post_json_with_headers(&self.config.endpoint, &self.api_headers(), body)
            .await
            .map_err(map_http)?;
        ensure_envelope(&value)?;
        ensure_req_blocks(&value)?;
        Ok(value)
    }

    /// 手动刷新登录票据。自动刷新复用同一把单飞锁。
    pub async fn refresh_auth(&self) -> Result<(), PlatformError> {
        if !self.config.auth.is_logged_in() {
            return Err(PlatformError::Unauthorized { platform: ID });
        }
        let _guard = self.refresh_lock.lock().await;
        auth_refresh::refresh(self).await
    }

    /// 旧版 Web GET 文本接口（歌手简介 XML）。仍使用同一套 Cookie / Referer / UA。
    pub async fn get_text(
        &self,
        url: &str,
        params: &[(String, String)],
    ) -> Result<String, PlatformError> {
        self.http
            .get_text_with_headers(url, params, &self.api_headers())
            .await
            .map_err(map_http)
    }

    /// 旧版 Web GET JSON 接口（评论写操作等）。仍使用同一套 Cookie / Referer / UA。
    pub async fn get_json(
        &self,
        url: &str,
        params: &[(String, String)],
    ) -> Result<Value, PlatformError> {
        self.http
            .get_json_with_headers(url, params, &self.api_headers())
            .await
            .map_err(map_http)
    }

    /// 从响应中取业务块并检查块级 `code` / `data.retCode`。
    ///
    /// 不同接口族使用的信封 key 不同：
    /// - 搜索模块要求 key 与 module 同名；
    /// - 详情 / vkey 通常用 `req_0` 或 `req`；
    /// - 少数详情响应直接返回顶层 `data`。
    pub fn pick_block<'a>(
        &self,
        value: &'a Value,
        keys: &[&str],
    ) -> Result<&'a Value, PlatformError> {
        for key in keys {
            if let Some(block) = value.get(*key) {
                if block.is_object() {
                    ensure_block(block)?;
                    return Ok(block);
                }
            }
        }

        if value.get("data").is_some() {
            ensure_block(value)?;
            return Ok(value);
        }

        Err(PlatformError::bad_response(
            ID,
            format!("响应缺少业务块 {}", keys.join("/")),
        ))
    }

    /// 用 Range 请求探测媒体是否可读。只返回状态码，不读响应体。
    pub async fn range_status(&self, url: &str) -> Result<u16, PlatformError> {
        self.http
            .range_status(url, &self.media_headers(), "bytes=0-1")
            .await
            .map_err(map_http)
    }

    pub(super) fn api_headers(&self) -> Vec<(String, String)> {
        let mut headers = base_headers(&self.config.user_agent);
        if let Some(cookie) = self.config.auth.cookie_header() {
            headers.push(("Cookie".into(), cookie));
        }
        headers
    }

    /// 请求 CDN 时不带 Cookie，避免把账号票据发给第三方域名。
    fn media_headers(&self) -> Vec<(String, String)> {
        vec![
            ("Referer".into(), REFERER.into()),
            ("Origin".into(), ORIGIN.into()),
            ("User-Agent".into(), self.config.user_agent.clone()),
        ]
    }
}

fn base_headers(user_agent: &str) -> Vec<(String, String)> {
    vec![
        ("Referer".into(), REFERER.into()),
        ("Origin".into(), ORIGIN.into()),
        ("User-Agent".into(), user_agent.into()),
        ("Accept".into(), "application/json, text/plain, */*".into()),
    ]
}

/// 组装 `musicu.fcg` 的公共 `comm` 块。
///
/// 登录态下把音乐票据放进 `authst`；匿名请求只带 `uin=0`。
pub fn comm(auth: &QqAuth) -> Value {
    let mut value = json!({
        "uin": auth.uin_or_zero(),
        "format": "json",
        "ct": 24,
        "cv": 0,
        "g_tk": auth.g_tk(),
    });
    if let Some(authst) = auth.authst() {
        value["authst"] = Value::String(authst.to_string());
    }
    if let Some(login_type) = auth.login_type() {
        value["tmeLoginType"] = login_type
            .parse::<i64>()
            .map(Value::from)
            .unwrap_or_else(|_| Value::String(login_type));
    }
    value
}

fn ensure_req_blocks(value: &Value) -> Result<(), PlatformError> {
    for key in ["req", "req_0", "req_1"] {
        if let Some(block) = value.get(key).filter(|block| block.is_object()) {
            ensure_block(block)?;
        }
    }
    Ok(())
}
