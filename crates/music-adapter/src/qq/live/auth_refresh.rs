//! QQ 音乐票据续期。
//!
//! 两条路径：
//! - QQ 网页扫码：`QQConnectLogin.LoginServer/QQLogin`，用旧 `musickey` 换新；
//! - 微信 / 移动端：`music.login.LoginServer/Login`，用 refresh token 换新。
//!
//! 续期只在本机内存和已保存的 0600 会话文件中更新，不打印票据。
use super::client::{QqClient, ORIGIN, REFERER};
use super::cookie::CookieJar;
use crate::qq::ID;
use music_core::PlatformError;
use reqwest::header::{COOKIE, ORIGIN as H_ORIGIN, REFERER as H_REFERER, SET_COOKIE, USER_AGENT};
use reqwest::Client;
use serde_json::{json, Value};
use std::time::Duration;

pub(super) const QQ_MODULE: &str = "QQConnectLogin.LoginServer";
pub(super) const QQ_METHOD: &str = "QQLogin";
pub(super) const LOGIN_MODULE: &str = "music.login.LoginServer";
pub(super) const LOGIN_METHOD: &str = "Login";
pub(super) const EXPIRED_IN: i64 = 7_776_000;

pub async fn refresh(client: &QqClient) -> Result<(), PlatformError> {
    let auth = &client.config().auth;
    let uin = auth
        .uin()
        .ok_or(PlatformError::Unauthorized { platform: ID })?;
    let musickey = auth
        .authst()
        .ok_or(PlatformError::Unauthorized { platform: ID })?;
    let login_type = auth.login_type().unwrap_or_else(|| "2".to_string());

    let mut jar = CookieJar::default();
    if let Some(cookie) = auth.cookie_header() {
        jar.merge_header(&cookie);
    }
    if jar.get("guid").is_none() {
        jar.insert("guid", auth.guid());
    }

    let http = Client::builder()
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(10))
        .user_agent(client.config().user_agent.clone())
        .build()
        .map_err(|_| PlatformError::network(ID, "票据刷新 HTTP 客户端初始化失败"))?;

    let mut last_error = None;
    let mut attempts: Vec<RefreshAttempt> = Vec::new();
    if login_type == "1" && auth.refresh_token().is_some() {
        attempts.push(RefreshAttempt::Mobile);
        attempts.push(RefreshAttempt::Qq);
    } else {
        attempts.push(RefreshAttempt::Qq);
        if auth.refresh_token().is_some() {
            attempts.push(RefreshAttempt::Mobile);
        }
    }

    for attempt in attempts {
        let result = match attempt {
            RefreshAttempt::Qq => {
                try_refresh(&http, client, &mut jar, qq_envelope(auth, &uin, &musickey)).await
            }
            RefreshAttempt::Mobile => {
                try_refresh(
                    &http,
                    client,
                    &mut jar,
                    mobile_envelope(auth, &uin, &musickey),
                )
                .await
            }
        };

        match result {
            Ok(()) => {
                if let Some(path) = client.config().cookie_file.as_deref() {
                    jar.save(path).map_err(|error| {
                        PlatformError::network(ID, format!("刷新后会话保存失败: {error}"))
                    })?;
                }
                if let Some(header) = jar.header() {
                    auth.replace_cookie(&header);
                }
                return Ok(());
            }
            Err(error) => last_error = Some(error),
        }
    }

    Err(last_error.unwrap_or(PlatformError::Unauthorized { platform: ID }))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RefreshAttempt {
    Qq,
    Mobile,
}

fn qq_envelope(auth: &crate::qq::auth::QqAuth, uin: &str, musickey: &str) -> Value {
    json!({
        "comm": {
            "uin": uin,
            "format": "json",
            "ct": 24,
            "cv": 0,
            "g_tk": auth.g_tk(),
        },
        "req": {
            "module": QQ_MODULE,
            "method": QQ_METHOD,
            "param": {
                "expired_in": EXPIRED_IN,
                "musicid": uin,
                "musickey": musickey,
            }
        }
    })
}

fn mobile_envelope(auth: &crate::qq::auth::QqAuth, uin: &str, musickey: &str) -> Value {
    let musicid = auth.musicid().unwrap_or_else(|| uin.to_string());
    let mut param = json!({
        "str_musicid": musicid,
        "musickey": musickey,
        "loginMode": 2,
    });
    for (name, value) in [
        ("openid", auth.openid()),
        ("refresh_token", auth.refresh_token()),
        ("refresh_key", auth.refresh_key()),
        ("access_token", auth.access_token()),
    ] {
        if let Some(value) = value {
            param[name] = Value::String(value);
        }
    }

    json!({
        "comm": {
            "uin": uin,
            "format": "json",
            "ct": 11,
            "cv": 14090008,
            "v": 14090008,
            "tmeAppID": "qqmusic",
            "tmeLoginType": auth.login_type().and_then(|value| value.parse::<i64>().ok()).unwrap_or(1),
            "g_tk": auth.g_tk(),
        },
        "req_1": {
            "module": LOGIN_MODULE,
            "method": LOGIN_METHOD,
            "param": param
        }
    })
}

async fn try_refresh(
    http: &Client,
    client: &QqClient,
    jar: &mut CookieJar,
    body: Value,
) -> Result<(), PlatformError> {
    let before_key = jar
        .get("qm_keyst")
        .or_else(|| jar.get("qqmusic_key"))
        .or_else(|| jar.get("musickey"))
        .unwrap_or_default()
        .to_string();

    let request = http
        .post(&client.config().endpoint)
        .header(H_REFERER, REFERER)
        .header(H_ORIGIN, ORIGIN)
        .header(USER_AGENT, &client.config().user_agent)
        .header(COOKIE, jar.header().unwrap_or_default())
        .json(&body);

    let response = request
        .send()
        .await
        .map_err(|_| PlatformError::network(ID, "票据续期请求失败"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(PlatformError::Unauthorized { platform: ID });
    }
    for value in response.headers().get_all(SET_COOKIE) {
        if let Ok(text) = value.to_str() {
            jar.merge_set_cookie(text);
        }
    }
    let text = response
        .text()
        .await
        .map_err(|_| PlatformError::network(ID, "票据续期响应读取失败"))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|_| PlatformError::bad_response(ID, "票据续期响应不是合法 JSON"))?;

    merge_login_payload(jar, &value);

    let after_key = jar
        .get("qm_keyst")
        .or_else(|| jar.get("qqmusic_key"))
        .or_else(|| jar.get("musickey"))
        .unwrap_or_default()
        .to_string();
    if after_key.is_empty() || after_key == before_key {
        return Err(PlatformError::Unauthorized { platform: ID });
    }
    for name in ["qm_keyst", "qqmusic_key", "musickey"] {
        jar.insert(name, after_key.clone());
    }
    Ok(())
}

fn merge_login_payload(jar: &mut CookieJar, value: &Value) {
    for (name, targets) in [
        ("qm_keyst", &["musickey", "qqmusic_key", "qm_keyst"][..]),
        ("musicid", &["str_musicid", "musicid"][..]),
        ("openid", &["openid"][..]),
        ("unionid", &["unionid"][..]),
        ("refresh_token", &["refresh_token"][..]),
        ("refresh_key", &["refresh_key"][..]),
        ("access_token", &["access_token"][..]),
        ("expired_at", &["expired_at", "expires_at"][..]),
    ] {
        if let Some(found) = find_scalar(value, targets) {
            jar.insert(name, found);
        }
    }
}

fn find_scalar(value: &Value, keys: &[&str]) -> Option<String> {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if keys.iter().any(|target| key == target) {
                    if let Some(text) = scalar_string(child) {
                        return Some(text);
                    }
                }
                if let Some(found) = find_scalar(child, keys) {
                    return Some(found);
                }
            }
            None
        }
        Value::Array(items) => items.iter().find_map(|item| find_scalar(item, keys)),
        _ => None,
    }
}

fn scalar_string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => {
            let text = text.trim();
            (!text.is_empty()).then(|| text.to_string())
        }
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}
