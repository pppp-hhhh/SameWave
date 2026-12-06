//! QQ 接口错误归一。
//!
//! 社区接口的失败可能出现在四层：
//! HTTP 状态、外层 `code`、业务块 `code`、`data.retCode` / 单文件 `result`。
//! 这里只保留可行动的信息，不打印完整请求或响应体。

use crate::qq::ID;
use crate::utils::HttpError;
use music_core::PlatformError;
use serde_json::Value;

pub fn map_http(error: HttpError) -> PlatformError {
    match error {
        HttpError::Init => PlatformError::Network {
            platform: ID,
            message: "HTTP 客户端初始化失败".into(),
        },
        HttpError::Request(message) => PlatformError::Network {
            platform: ID,
            message,
        },
        HttpError::Status(401 | 403) => PlatformError::Unauthorized { platform: ID },
        HttpError::Status(429) => PlatformError::RiskControl {
            platform: ID,
            message: "请求频率受限（HTTP 429）".into(),
        },
        HttpError::Status(status) => PlatformError::Network {
            platform: ID,
            message: format!("HTTP {status}"),
        },
        HttpError::Decode(message) => PlatformError::BadResponse {
            platform: ID,
            message,
        },
    }
}

pub fn map_code(code: i64, message: &str) -> PlatformError {
    match code {
        301 | 1000 | 104400 | 104401 | 11106 | 11107 | 11108 | 11109 => {
            PlatformError::Unauthorized { platform: ID }
        }
        2000 => PlatformError::RiskControl {
            platform: ID,
            message: "接口要求 zzc/ag-1 签名，本项目不实现".into(),
        },
        2001 => PlatformError::RiskControl {
            platform: ID,
            message: "接口临时失败（code=2001），请稍后重试".into(),
        },
        104003 => PlatformError::Unavailable {
            platform: ID,
            reason: "无播放权限（需要登录/VIP/购买或受版权限制）".into(),
        },
        104004 => PlatformError::Unavailable {
            platform: ID,
            reason: "vkey 获取失败".into(),
        },
        104013 => PlatformError::Unavailable {
            platform: ID,
            reason: "播放设备受限".into(),
        },
        _ => PlatformError::BadResponse {
            platform: ID,
            message: format!("返回码 {code}: {message}"),
        },
    }
}

/// 检查外层 `code`。缺失视为调用方自行处理。
pub fn ensure_envelope(value: &Value) -> Result<(), PlatformError> {
    if let Some(code) = super::dto::code_i64(value, "code") {
        if code != 0 {
            return Err(map_code(code, message_of(value)));
        }
    }
    Ok(())
}

/// 检查业务块 `code` 与内层 `data.retCode`。
pub fn ensure_block(block: &Value) -> Result<(), PlatformError> {
    if let Some(code) = super::dto::code_i64(block, "code") {
        if code != 0 {
            return Err(map_code(code, message_of(block)));
        }
    }

    if let Some(data) = block.get("data") {
        if let Some(ret_code) =
            super::dto::code_i64(data, "retCode").or_else(|| super::dto::code_i64(data, "retcode"))
        {
            if ret_code != 0 {
                return Err(map_code(ret_code, message_of(block)));
            }
        }
    }

    Ok(())
}

pub fn message_of(value: &Value) -> &str {
    value
        .get("msg")
        .and_then(Value::as_str)
        .or_else(|| value.get("message").and_then(Value::as_str))
        .or_else(|| value.get("error").and_then(Value::as_str))
        .unwrap_or("未知错误")
}
