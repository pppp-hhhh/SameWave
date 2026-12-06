//! HTTP 请求封装（跨平台通用）。
//!
//! 只做与平台无关的事情：超时、连接复用、GET + query、JSON 解析与错误归一。
//! 平台签名、业务参数和响应里的业务错误码由各平台目录自己处理。
//!
//! 安全约定：
//! - 不把完整 URL 或 query 写进错误/日志，因为 query 里可能带 `sign`、`accessToken`；
//! - 非 2xx 只保留状态码，不回传响应体。

use reqwest::header::{HeaderName, HeaderValue};
use reqwest::Client;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::time::Duration;

/// 通用 HTTP 错误。
#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    #[error("HTTP 客户端初始化失败")]
    Init,

    #[error("网络请求失败: {0}")]
    Request(String),

    #[error("服务端返回 HTTP {0}")]
    Status(u16),

    #[error("响应解析失败: {0}")]
    Decode(String),
}

/// 通用 HTTP 客户端。
#[derive(Clone)]
pub struct HttpClient {
    client: Client,
}

impl HttpClient {
    pub fn new() -> Result<Self, HttpError> {
        let client = Client::builder()
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(10))
            .user_agent("music-player/0.1 (local-cli)")
            .build()
            .map_err(|_| HttpError::Init)?;
        Ok(Self { client })
    }

    /// 发起 GET，参数放在 query，返回反序列化后的 JSON。
    pub async fn get_json<T: DeserializeOwned>(
        &self,
        url: &str,
        params: &[(String, String)],
    ) -> Result<T, HttpError> {
        let response = self
            .client
            .get(url)
            .query(params)
            .send()
            .await
            .map_err(|e| HttpError::Request(describe_request_error(&e)))?;

        let status = response.status();
        if !status.is_success() {
            return Err(HttpError::Status(status.as_u16()));
        }

        let body = response
            .text()
            .await
            .map_err(|e| HttpError::Request(describe_request_error(&e)))?;

        serde_json::from_str(&body).map_err(|e| HttpError::Decode(e.to_string()))
    }

    /// 发起 GET 并返回纯文本。用于公网 IP 这类非 JSON 小响应。
    pub async fn get_text(&self, url: &str) -> Result<String, HttpError> {
        let response = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|e| HttpError::Request(describe_request_error(&e)))?;

        let status = response.status();
        if !status.is_success() {
            return Err(HttpError::Status(status.as_u16()));
        }

        let body = response
            .text()
            .await
            .map_err(|e| HttpError::Request(describe_request_error(&e)))?;
        Ok(body)
    }

    /// 发起带自定义 Header 的 GET，返回反序列化后的 JSON。
    pub async fn get_json_with_headers<T: DeserializeOwned>(
        &self,
        url: &str,
        params: &[(String, String)],
        headers: &[(String, String)],
    ) -> Result<T, HttpError> {
        let request = self.client.get(url).query(params);
        let response = with_headers(request, headers)
            .send()
            .await
            .map_err(|e| HttpError::Request(describe_request_error(&e)))?;
        decode_json(response).await
    }

    /// 发起带自定义 Header 的 GET，返回纯文本（用于旧版 XML 接口）。
    pub async fn get_text_with_headers(
        &self,
        url: &str,
        params: &[(String, String)],
        headers: &[(String, String)],
    ) -> Result<String, HttpError> {
        let request = self.client.get(url).query(params);
        let response = with_headers(request, headers)
            .send()
            .await
            .map_err(|e| HttpError::Request(describe_request_error(&e)))?;
        let status = response.status();
        if !status.is_success() {
            return Err(HttpError::Status(status.as_u16()));
        }
        response
            .text()
            .await
            .map_err(|e| HttpError::Request(describe_request_error(&e)))
    }

    /// 发起 JSON POST，Header 由调用方提供（Cookie、Referer、UA 等）。
    pub async fn post_json_with_headers<T: DeserializeOwned>(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &Value,
    ) -> Result<T, HttpError> {
        let request = self.client.post(url).json(body);
        let response = with_headers(request, headers)
            .send()
            .await
            .map_err(|e| HttpError::Request(describe_request_error(&e)))?;
        decode_json(response).await
    }

    /// 用 Range 请求探测媒体是否可读，只返回状态码，不读取响应体。
    pub async fn range_status(
        &self,
        url: &str,
        headers: &[(String, String)],
        range: &str,
    ) -> Result<u16, HttpError> {
        let request = self.client.get(url).header("Range", range);
        let response = with_headers(request, headers)
            .send()
            .await
            .map_err(|e| HttpError::Request(describe_request_error(&e)))?;
        Ok(response.status().as_u16())
    }
}

fn with_headers(
    mut request: reqwest::RequestBuilder,
    headers: &[(String, String)],
) -> reqwest::RequestBuilder {
    for (name, value) in headers {
        let Ok(name) = HeaderName::from_bytes(name.as_bytes()) else {
            continue;
        };
        let Ok(value) = HeaderValue::from_str(value) else {
            continue;
        };
        request = request.header(name, value);
    }
    request
}

async fn decode_json<T: DeserializeOwned>(response: reqwest::Response) -> Result<T, HttpError> {
    let status = response.status();
    if !status.is_success() {
        return Err(HttpError::Status(status.as_u16()));
    }

    let body = response
        .text()
        .await
        .map_err(|e| HttpError::Request(describe_request_error(&e)))?;
    serde_json::from_str(&body).map_err(|e| HttpError::Decode(e.to_string()))
}

/// reqwest 的错误文本里可能带完整 URL，这里只输出错误类别。
fn describe_request_error(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "请求超时".to_string()
    } else if error.is_connect() {
        "连接失败".to_string()
    } else if error.is_decode() {
        "响应不是合法 JSON".to_string()
    } else if error.is_body() {
        "响应体读取失败".to_string()
    } else {
        "请求失败".to_string()
    }
}
