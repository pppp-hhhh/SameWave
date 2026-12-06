//! 酷狗社区网关客户端。
//!
//! 负责公共参数、设备头、签名、GET/POST 与统一错误码；不负责业务映射。
//! 错误信息不包含完整 URL、query 或 Cookie，避免泄露 token 与设备标识。

use super::config::LiveConfig;
use super::sign::sign_params;
use super::ID;
use music_core::PlatformError;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// 网关返回的统一外壳。
#[derive(Debug, Deserialize)]
pub struct KugouEnvelope {
    #[serde(default)]
    pub status: Value,
    #[serde(default)]
    pub error_code: Value,
    #[serde(default)]
    pub errcode: Value,
    #[serde(default, alias = "errorMsg")]
    pub error_msg: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub msg: Option<String>,
    #[serde(default)]
    pub data: Value,
    #[serde(flatten, default)]
    pub extra: serde_json::Map<String, Value>,
    #[serde(default, alias = "ssaCode")]
    pub ssa_code: Value,
    #[serde(skip)]
    pub ssa_header: Option<String>,
}

impl KugouEnvelope {
    pub fn code(&self) -> i64 {
        let primary = value_i64(&self.error_code).unwrap_or(0);
        if primary != 0 {
            primary
        } else {
            value_i64(&self.errcode).unwrap_or(0)
        }
    }

    pub fn is_success(&self) -> bool {
        if self.code() != 0 {
            return false;
        }
        matches!(value_i64(&self.status), None | Some(1))
    }

    pub fn message(&self) -> Option<&str> {
        self.error_msg
            .as_deref()
            .or(self.error.as_deref())
            .or(self.msg.as_deref())
            .filter(|text| !text.trim().is_empty())
    }

    /// 兼容没有 `data` 包装、字段直接位于顶层的接口。
    pub fn payload(self) -> Value {
        if self.data.is_null() {
            Value::Object(self.extra)
        } else {
            self.data
        }
    }

    pub fn error(&self) -> PlatformError {
        let code = self.code();
        let status = value_i64(&self.status);
        let message = self.message().unwrap_or("未知错误");

        match code {
            152 | 20017 | 20018 => PlatformError::Unauthorized { platform: ID },
            20006 if is_signature_error(message) => PlatformError::config(
                ID,
                format!(
                    "签名校验失败，请检查 KUGOU_SIGN_SALT / KUGOU_DFID（error_code=20006: {message}）"
                ),
            ),
            20006 | 20028 | 34139 => PlatformError::RiskControl {
                platform: ID,
                message: format!("需要完成设备/安全验证（error_code={code}: {message}）"),
            },
            20030 => PlatformError::unavailable(
                ID,
                format!("试听/播放次数已用尽（error_code=20030: {message}）"),
            ),
            39901 => PlatformError::unavailable(
                ID,
                format!("概念版返回会员/付费拦截（error_code=39901: {message}）"),
            ),
            82007 | 82011 => PlatformError::unavailable(ID, format!("文件不存在: {message}")),
            _ => match status {
                Some(3) => PlatformError::unavailable(ID, format!("服务端禁止访问: {message}")),
                Some(2) => PlatformError::RiskControl {
                    platform: ID,
                    message: format!("服务端要求设备验证或付费处理（未绕过验证）: {message}"),
                },
                Some(5) => PlatformError::bad_response(ID, format!("取流服务异常: {message}")),
                Some(0) => PlatformError::unavailable(ID, format!("接口返回失败: {message}")),
                _ => PlatformError::bad_response(
                    ID,
                    format!(
                        "接口返回 status={} error_code={code}: {message}",
                        status.map_or_else(|| "null".to_string(), |value| value.to_string())
                    ),
                ),
            },
        }
    }
}

/// 酷狗社区网关客户端。
#[derive(Clone)]
pub struct KugouClient {
    http: reqwest::Client,
    config: LiveConfig,
}

impl KugouClient {
    pub fn new(config: &LiveConfig) -> Result<Self, PlatformError> {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .connect_timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(|_| PlatformError::network(ID, "HTTP 客户端初始化失败"))?;
        Ok(Self {
            http,
            config: config.clone(),
        })
    }

    pub async fn get(
        &self,
        path: &str,
        params: BTreeMap<String, String>,
        router: Option<&str>,
    ) -> Result<KugouEnvelope, PlatformError> {
        self.send_at(
            &self.config.base_url,
            "GET",
            path,
            params,
            None,
            router,
            true,
            None,
        )
        .await
    }

    pub async fn post(
        &self,
        path: &str,
        params: BTreeMap<String, String>,
        body: &Value,
        router: Option<&str>,
    ) -> Result<KugouEnvelope, PlatformError> {
        let body = if body.is_null() {
            None
        } else {
            Some(serde_json::to_string(body).map_err(|error| {
                PlatformError::bad_response(ID, format!("请求体序列化失败: {error}"))
            })?)
        };
        self.send_at(
            &self.config.base_url,
            "POST",
            path,
            params,
            body,
            router,
            true,
            None,
        )
        .await
    }

    /// 同一套签名/设备头，但允许请求另一个酷狗子域。
    pub async fn get_at(
        &self,
        base_url: &str,
        path: &str,
        params: BTreeMap<String, String>,
        router: Option<&str>,
    ) -> Result<KugouEnvelope, PlatformError> {
        self.send_at(base_url, "GET", path, params, None, router, true, None)
            .await
    }

    /// 同一套签名与设备头，POST 到另一个酷狗子域。
    pub async fn post_at(
        &self,
        base_url: &str,
        path: &str,
        params: BTreeMap<String, String>,
        body: &Value,
        router: Option<&str>,
    ) -> Result<KugouEnvelope, PlatformError> {
        let body = if body.is_null() {
            None
        } else {
            Some(serde_json::to_string(body).map_err(|error| {
                PlatformError::bad_response(ID, format!("请求体序列化失败: {error}"))
            })?)
        };
        self.send_at(base_url, "POST", path, params, body, router, true, None)
            .await
    }

    /// 带 `kg-tid` 路由标识的 GET；KMR 内容接口要求该头。
    pub async fn get_with_tid(
        &self,
        path: &str,
        params: BTreeMap<String, String>,
        router: Option<&str>,
        tid: &str,
    ) -> Result<KugouEnvelope, PlatformError> {
        self.send_at(
            &self.config.base_url,
            "GET",
            path,
            params,
            None,
            router,
            true,
            Some(tid),
        )
        .await
    }

    /// 带 `kg-tid` 路由标识的 POST；KMR 内容接口要求该头。
    pub async fn post_with_tid(
        &self,
        path: &str,
        params: BTreeMap<String, String>,
        body: &Value,
        router: Option<&str>,
        tid: &str,
    ) -> Result<KugouEnvelope, PlatformError> {
        let body = if body.is_null() {
            None
        } else {
            Some(serde_json::to_string(body).map_err(|error| {
                PlatformError::bad_response(ID, format!("请求体序列化失败: {error}"))
            })?)
        };
        self.send_at(
            &self.config.base_url,
            "POST",
            path,
            params,
            body,
            router,
            true,
            Some(tid),
        )
        .await
    }

    /// 不注入公共参数、但保留标准签名的 POST。
    ///
    /// MV 详情等接口要求签名范围只包含调用方参数，公共参数会让服务端拒绝。
    pub async fn post_exact(
        &self,
        path: &str,
        params: BTreeMap<String, String>,
        body: &Value,
        router: Option<&str>,
    ) -> Result<KugouEnvelope, PlatformError> {
        let body = if body.is_null() {
            None
        } else {
            Some(serde_json::to_string(body).map_err(|error| {
                PlatformError::bad_response(ID, format!("请求体序列化失败: {error}"))
            })?)
        };
        self.send_at(
            &self.config.base_url,
            "POST",
            path,
            params,
            body,
            router,
            false,
            None,
        )
        .await
    }

    /// 只发送调用方给定的参数，不注入公共参数、不额外计算 `signature`。
    ///
    /// 少数社区端点（相似歌曲、云歌单）有自己的签名范围，公共签名会破坏契约。
    pub async fn get_exact_at(
        &self,
        base_url: &str,
        path: &str,
        params: BTreeMap<String, String>,
        router: Option<&str>,
    ) -> Result<KugouEnvelope, PlatformError> {
        let url = format!("{}{}", base_url.trim_end_matches('/'), path);
        let query = params
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect::<Vec<_>>();
        let mut request = self
            .http
            .get(&url)
            .query(&query)
            .header(reqwest::header::USER_AGENT, &self.config.user_agent)
            .header("dfid", &self.config.device.dfid)
            .header("mid", &self.config.device.mid);
        if let Some(router) = router {
            request = request.header("x-router", router);
        }
        if let Some(cookie) = self.cookie_header() {
            request = request.header(reqwest::header::COOKIE, cookie);
        }
        read_envelope(request.send().await.map_err(map_request_error)?).await
    }

    /// 只发送调用方给定的 query，body 原样发送；不计算公共签名。
    pub async fn post_raw_exact_at(
        &self,
        base_url: &str,
        path: &str,
        params: BTreeMap<String, String>,
        body: &[u8],
        content_type: &str,
        router: Option<&str>,
    ) -> Result<Vec<u8>, PlatformError> {
        let url = format!("{}{}", base_url.trim_end_matches('/'), path);
        let query = params
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect::<Vec<_>>();
        let mut request = self
            .http
            .post(&url)
            .query(&query)
            .header(reqwest::header::USER_AGENT, &self.config.user_agent)
            .header(reqwest::header::CONTENT_TYPE, content_type)
            .header("dfid", &self.config.device.dfid)
            .header("mid", &self.config.device.mid)
            .body(body.to_vec());
        if let Some(router) = router {
            request = request.header("x-router", router);
        }
        if let Some(cookie) = self.cookie_header() {
            request = request.header(reqwest::header::COOKIE, cookie);
        }
        let response = request.send().await.map_err(map_request_error)?;
        ensure_http(response.status().as_u16())?;
        response
            .bytes()
            .await
            .map(|bytes| bytes.to_vec())
            .map_err(|_| PlatformError::network(ID, "响应体读取失败"))
    }

    /// POST 原始字节并返回原始响应，用于设备注册等加密接口。
    pub async fn post_raw_at(
        &self,
        base_url: &str,
        path: &str,
        params: BTreeMap<String, String>,
        body: &[u8],
        content_type: &str,
        router: Option<&str>,
    ) -> Result<Vec<u8>, PlatformError> {
        let clienttime = now_secs().to_string();
        let body_text = std::str::from_utf8(body)
            .map_err(|_| PlatformError::bad_response(ID, "请求体不是合法 UTF-8"))?;
        let mut merged = self.common_params(&clienttime);
        merged.extend(params);
        sign_params(&mut merged, body_text, &self.config.sign_salt);

        let url = format!("{}{}", base_url.trim_end_matches('/'), path);
        let query = merged
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect::<Vec<_>>();
        let mut request = self
            .http
            .post(&url)
            .query(&query)
            .header(reqwest::header::USER_AGENT, &self.config.user_agent)
            .header(reqwest::header::CONTENT_TYPE, content_type)
            .header("dfid", &self.config.device.dfid)
            .header("mid", &self.config.device.mid)
            .header("clienttime", &clienttime)
            .body(body.to_vec());
        if let Some(router) = router {
            request = request.header("x-router", router);
        }
        if let Some(cookie) = self.cookie_header() {
            request = request.header(reqwest::header::COOKIE, cookie);
        }

        let response = request.send().await.map_err(map_request_error)?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(match status {
                401 => PlatformError::Unauthorized { platform: ID },
                403 | 429 => PlatformError::RiskControl {
                    platform: ID,
                    message: format!("服务端拒绝请求或触发限流（HTTP {status}）"),
                },
                _ => PlatformError::network(ID, format!("HTTP {status}")),
            });
        }
        if let Some(value) = response
            .headers()
            .get("ssa-code")
            .and_then(|value| value.to_str().ok())
            .filter(|value| !value.is_empty() && *value != "0")
        {
            return Err(PlatformError::RiskControl {
                platform: ID,
                message: format!("触发 SSA 二次验证（ssa-code={value}）"),
            });
        }
        response
            .bytes()
            .await
            .map(|bytes| bytes.to_vec())
            .map_err(|_| PlatformError::network(ID, "响应体读取失败"))
    }

    async fn send_at(
        &self,
        base_url: &str,
        method: &str,
        path: &str,
        params: BTreeMap<String, String>,
        body: Option<String>,
        router: Option<&str>,
        include_common: bool,
        kg_tid: Option<&str>,
    ) -> Result<KugouEnvelope, PlatformError> {
        let clienttime = now_secs().to_string();
        let body_text = body.as_deref().unwrap_or("");

        let mut merged = if include_common {
            self.common_params(&clienttime)
        } else {
            BTreeMap::new()
        };
        merged.extend(params);
        sign_params(&mut merged, body_text, &self.config.sign_salt);

        let url = format!("{}{}", base_url.trim_end_matches('/'), path);
        let query = merged
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect::<Vec<_>>();

        let mut request = if method == "POST" {
            let mut request = self.http.post(&url);
            if let Some(body) = body {
                request = request
                    .header(
                        reqwest::header::CONTENT_TYPE,
                        "application/json;charset=utf-8",
                    )
                    .body(body);
            }
            request
        } else {
            self.http.get(&url)
        };

        request = request
            .query(&query)
            .header(reqwest::header::USER_AGENT, &self.config.user_agent)
            .header("dfid", &self.config.device.dfid)
            .header("mid", &self.config.device.mid)
            .header("clienttime", &clienttime);

        if let Some(router) = router {
            request = request.header("x-router", router);
        }
        if let Some(tid) = kg_tid {
            request = request.header("kg-tid", tid);
        }
        if let Some(cookie) = self.cookie_header() {
            request = request.header(reqwest::header::COOKIE, cookie);
        }

        let response = request.send().await.map_err(map_request_error)?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(match status {
                401 => PlatformError::Unauthorized { platform: ID },
                403 | 429 => PlatformError::RiskControl {
                    platform: ID,
                    message: format!("服务端拒绝请求或触发限流（HTTP {status}）"),
                },
                _ => PlatformError::network(ID, format!("HTTP {status}")),
            });
        }

        let ssa_header = response
            .headers()
            .get("ssa-code")
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let text = response
            .text()
            .await
            .map_err(|_| PlatformError::network(ID, "响应体读取失败"))?;
        let mut envelope: KugouEnvelope = serde_json::from_str(&text).map_err(|_| {
            let preview: String = text.chars().take(160).collect();
            PlatformError::bad_response(
                ID,
                format!("响应不是合法 JSON（{} 字节: {preview}）", text.len()),
            )
        })?;
        envelope.ssa_header = ssa_header;

        if !ssa_flag_is_inactive(&envelope.ssa_code)
            || envelope
                .ssa_header
                .as_deref()
                .is_some_and(|value| !value.is_empty() && value != "0")
            || !ssa_flag_is_inactive(
                envelope
                    .data
                    .get("ssaCode")
                    .or_else(|| envelope.data.get("ssa_code"))
                    .unwrap_or(&Value::Null),
            )
        {
            return Err(PlatformError::RiskControl {
                platform: ID,
                message: "触发 SSA 二次验证，需要人工处理".into(),
            });
        }
        if !envelope.is_success() {
            tracing::debug!(
                status = ?envelope.status,
                error_code = ?envelope.error_code,
                message = envelope.message().unwrap_or(""),
                "酷狗接口返回失败"
            );
            return Err(envelope.error());
        }
        Ok(envelope)
    }

    fn common_params(&self, clienttime: &str) -> BTreeMap<String, String> {
        let mut params = BTreeMap::new();
        params.insert("dfid".into(), self.config.device.dfid.clone());
        params.insert("mid".into(), self.config.device.mid.clone());
        params.insert("uuid".into(), self.config.device.uuid.clone());
        params.insert("appid".into(), self.config.appid.clone());
        params.insert("clientver".into(), self.config.clientver.clone());
        params.insert("clienttime".into(), clienttime.to_string());
        if let Some(token) = &self.config.token {
            params.insert("token".into(), token.clone());
        }
        if let Some(userid) = &self.config.userid {
            params.insert("userid".into(), userid.clone());
        }
        params
    }

    fn cookie_header(&self) -> Option<String> {
        let mut parts = Vec::new();
        // 取流接口会同时校验 query/header 与 Cookie 中的设备标识；
        // 只带 header 时服务端可能返回 status=1 但 data=null。
        if !self.config.device.dfid.trim().is_empty() {
            parts.push(format!("dfid={}", self.config.device.dfid));
        }
        if !self.config.device.mid.trim().is_empty() {
            parts.push(format!("KUGOU_API_MID={}", self.config.device.mid));
        }
        let guid = if self.config.device.uuid.trim().is_empty() || self.config.device.uuid == "-" {
            self.config.device.mid.as_str()
        } else {
            self.config.device.uuid.as_str()
        };
        if !guid.trim().is_empty() {
            parts.push(format!("KUGOU_API_GUID={guid}"));
        }
        if let Some(token) = &self.config.token {
            parts.push(format!("token={token}"));
        }
        if let Some(userid) = &self.config.userid {
            parts.push(format!("userid={userid}"));
        }
        if let Some(vip_token) = &self.config.vip_token {
            parts.push(format!("vip_token={vip_token}"));
        }
        if let Some(vip_type) = &self.config.vip_type {
            parts.push(format!("vip_type={vip_type}"));
        }
        parts.push(format!("dfid={}", self.config.device.dfid));
        Some(parts.join("; "))
    }
}

/// 测试用：按收到的 query 重算签名。
#[cfg(test)]
pub fn expected_signature(params: &BTreeMap<String, String>, body: &str, salt: &str) -> String {
    let mut params = params.clone();
    params.remove("signature");
    super::sign::signature_for(&params, body, salt)
}

pub fn value_i64(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

async fn read_envelope(response: reqwest::Response) -> Result<KugouEnvelope, PlatformError> {
    ensure_http(response.status().as_u16())?;
    let ssa_header = response
        .headers()
        .get("ssa-code")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let text = response
        .text()
        .await
        .map_err(|_| PlatformError::network(ID, "响应体读取失败"))?;
    let mut envelope: KugouEnvelope = serde_json::from_str(&text)
        .map_err(|_| PlatformError::bad_response(ID, "响应不是合法 JSON"))?;
    envelope.ssa_header = ssa_header;
    if !ssa_flag_is_inactive(&envelope.ssa_code)
        || envelope
            .ssa_header
            .as_deref()
            .is_some_and(|value| !value.is_empty() && value != "0")
        || !ssa_flag_is_inactive(
            envelope
                .data
                .get("ssaCode")
                .or_else(|| envelope.data.get("ssa_code"))
                .unwrap_or(&Value::Null),
        )
    {
        return Err(PlatformError::RiskControl {
            platform: ID,
            message: "触发 SSA 二次验证，需要人工处理".into(),
        });
    }
    if !envelope.is_success() {
        return Err(envelope.error());
    }
    Ok(envelope)
}

fn ensure_http(status: u16) -> Result<(), PlatformError> {
    if (200..300).contains(&status) {
        return Ok(());
    }
    Err(match status {
        401 => PlatformError::Unauthorized { platform: ID },
        403 | 429 => PlatformError::RiskControl {
            platform: ID,
            message: format!("服务端拒绝请求或触发限流（HTTP {status}）"),
        },
        _ => PlatformError::network(ID, format!("HTTP {status}")),
    })
}

fn ssa_flag_is_inactive(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(flag) => !flag,
        Value::Number(number) => number.as_i64() == Some(0),
        Value::String(text) => text.trim().is_empty() || text.trim() == "0",
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
    }
}

fn is_signature_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("signature") || message.contains("签名")
}

fn map_request_error(error: reqwest::Error) -> PlatformError {
    let message = if error.is_timeout() {
        "请求超时"
    } else if error.is_connect() {
        "连接失败"
    } else if error.is_decode() {
        "响应不是合法 JSON"
    } else if error.is_body() {
        "响应体读取失败"
    } else {
        "请求失败"
    };
    PlatformError::network(ID, message)
}

pub(crate) fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs().min(i64::MAX as u64) as i64)
        .unwrap_or(0)
}
