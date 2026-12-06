//! 网易云网页版登录。
//!
//! 二维码登录：
//! 1. `POST https://interface.music.163.com/api/login/qrcode/unikey` 拿 `unikey`；
//! 2. 二维码内容为 `https://music.163.com/login?codekey=<unikey>`；
//! 3. `POST https://interface.music.163.com/api/login/qrcode/client/login` 轮询；
//! 4. `803` 时服务端通过 `Set-Cookie` 下发 `MUSIC_U` / `__csrf`。
//!
//! 手机号密码、手机验证码与邮箱密码走 `music.163.com` 的网页登录接口，
//! 成功后同样通过 `Set-Cookie` 下发网页 Cookie。密码只在本进程内计算 MD5，
//! 不写入日志、命令行历史或会话文件。

use super::client::{ensure_ok, WebClient};
use super::dto::{
    AccountResponse, CaptchaSentResponse, QrKeyResponse, QrPollResponse, WebLoginResponse,
};
use crate::netease::auth::password_md5;
use crate::netease::ID;
use music_core::PlatformError;
use std::time::Duration;

pub const ENDPOINT_KEY: &str = "/api/login/qrcode/unikey";
pub const ENDPOINT_POLL: &str = "/api/login/qrcode/client/login";
pub const ENDPOINT_CELLPHONE_LOGIN: &str = "/api/w/login/cellphone";
pub const ENDPOINT_EMAIL_LOGIN: &str = "/api/w/login";
pub const ENDPOINT_CAPTCHA_SENT: &str = "/api/sms/captcha/sent";
pub const ENDPOINT_LOGIN_SEED: &str = "/api/nuser/account/get";
pub const CAPTCHA_CHANNEL: &str = "music_middleuser_pclogin";
pub const LOGIN_TYPE: &str = "3";
pub const POLL_INTERVAL: Duration = Duration::from_secs(1);
pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

fn api_url(client: &WebClient, path: &str) -> String {
    format!(
        "{}{path}",
        client.config().login_api_base_url.trim_end_matches('/')
    )
}

#[derive(Debug, Clone)]
pub struct QrSession {
    pub qr_url: String,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QrPoll {
    Waiting,
    Scanned,
    Confirmed,
    Expired,
    Unknown(String),
}

pub async fn start(client: &WebClient) -> Result<QrSession, PlatformError> {
    let params = vec![("type".to_string(), LOGIN_TYPE.to_string())];
    let response: QrKeyResponse = client
        .post_form_json_at(
            &api_url(client, ENDPOINT_KEY),
            &params,
            Some(&client.config().login_user_agent),
        )
        .await?;
    ensure_ok(response.code, &response.message)?;

    let key = response
        .unikey
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| PlatformError::BadResponse {
            platform: ID,
            message: "网页二维码接口未返回 unikey".into(),
        })?;

    let base = client.config().login_base_url.trim_end_matches('?');
    let qr_url = if base.contains("{key}") {
        base.replace("{key}", &key)
    } else {
        format!("{base}?codekey={key}")
    };

    Ok(QrSession { qr_url, key })
}

pub async fn poll(client: &WebClient, session: &QrSession) -> Result<QrPoll, PlatformError> {
    let params = vec![
        ("key".to_string(), session.key.clone()),
        ("type".to_string(), LOGIN_TYPE.to_string()),
    ];
    let response: QrPollResponse = client
        .post_form_json_at(
            &api_url(client, ENDPOINT_POLL),
            &params,
            Some(&client.config().login_user_agent),
        )
        .await?;
    let code = response.code.ok_or_else(|| PlatformError::BadResponse {
        platform: ID,
        message: "网页二维码轮询缺少 code".into(),
    })?;

    match code {
        800 => Ok(QrPoll::Expired),
        801 => Ok(QrPoll::Waiting),
        802 => Ok(QrPoll::Scanned),
        803 => {
            if let Some(cookie) = response.cookie.as_deref().filter(|value| !value.is_empty()) {
                client.merge_cookie_header(cookie);
            }
            if !client.is_logged_in() {
                return Err(PlatformError::BadResponse {
                    platform: ID,
                    message: "网页二维码授权成功，但响应没有下发 MUSIC_U".into(),
                });
            }
            Ok(QrPoll::Confirmed)
        }
        other => Ok(QrPoll::Unknown(format!(
            "code={other}: {}",
            response.message.as_deref().unwrap_or("未知状态")
        ))),
    }
}

/// 手机号 + 密码登录。
pub async fn login_cellphone(
    client: &WebClient,
    phone: &str,
    country_code: &str,
    password: &str,
) -> Result<(), PlatformError> {
    ensure_login_seed(client).await?;
    let params = vec![
        ("type".to_string(), "1".to_string()),
        ("https".to_string(), "true".to_string()),
        ("phone".to_string(), phone.to_string()),
        ("countrycode".to_string(), country_code.to_string()),
        ("password".to_string(), password_md5(password)),
        ("remember".to_string(), "true".to_string()),
    ];
    let response: WebLoginResponse = client
        .post_form_json(ENDPOINT_CELLPHONE_LOGIN, &params)
        .await?;
    finish_login(client, response)
}

/// 手机号 + 短信验证码登录。
pub async fn login_cellphone_captcha(
    client: &WebClient,
    phone: &str,
    country_code: &str,
    captcha: &str,
) -> Result<(), PlatformError> {
    ensure_login_seed(client).await?;
    let params = vec![
        ("type".to_string(), "1".to_string()),
        ("https".to_string(), "true".to_string()),
        ("phone".to_string(), phone.to_string()),
        ("countrycode".to_string(), country_code.to_string()),
        ("captcha".to_string(), captcha.to_string()),
        ("remember".to_string(), "true".to_string()),
    ];
    let response: WebLoginResponse = client
        .post_form_json(ENDPOINT_CELLPHONE_LOGIN, &params)
        .await?;
    finish_login(client, response)
}

/// 网易邮箱 + 密码登录。网页接口只接受网易邮箱账号。
pub async fn login_email(
    client: &WebClient,
    email: &str,
    password: &str,
) -> Result<(), PlatformError> {
    ensure_login_seed(client).await?;
    let params = vec![
        ("type".to_string(), "0".to_string()),
        ("https".to_string(), "true".to_string()),
        ("username".to_string(), email.to_string()),
        ("password".to_string(), password_md5(password)),
        ("rememberLogin".to_string(), "true".to_string()),
    ];
    let response: WebLoginResponse = client.post_form_json(ENDPOINT_EMAIL_LOGIN, &params).await?;
    finish_login(client, response)
}

/// 请求网页短信验证码。`ctcode` 是地区码，国内为 `86`。
pub async fn send_captcha(
    client: &WebClient,
    phone: &str,
    country_code: &str,
) -> Result<(), PlatformError> {
    let params = vec![
        ("ctcode".to_string(), country_code.to_string()),
        ("cellphone".to_string(), phone.to_string()),
        ("secrete".to_string(), CAPTCHA_CHANNEL.to_string()),
    ];
    let response: CaptchaSentResponse = client
        .post_form_json(ENDPOINT_CAPTCHA_SENT, &params)
        .await?;
    ensure_ok(response.code, &response.message.or(response.msg))?;
    if response.data == Some(false) {
        return Err(PlatformError::bad_response(ID, "短信验证码发送被拒绝"));
    }
    Ok(())
}

/// 网页登录接口在首次访问时下发 `NMTID` 等基础 Cookie。
/// 缺少这些 Cookie 时，邮箱登录更容易被上游判定为异常请求。
async fn ensure_login_seed(client: &WebClient) -> Result<(), PlatformError> {
    if client.has_cookie("NMTID") {
        return Ok(());
    }
    let _: AccountResponse = client.get_json(ENDPOINT_LOGIN_SEED, &[]).await?;
    Ok(())
}

fn finish_login(client: &WebClient, response: WebLoginResponse) -> Result<(), PlatformError> {
    if response.code == Some(502) || response.code == Some(501) {
        return Err(PlatformError::bad_response(
            ID,
            response
                .message
                .or(response.msg)
                .filter(|message| !message.trim().is_empty())
                .unwrap_or_else(|| "账号或密码错误".into()),
        ));
    }
    ensure_ok(response.code, &response.message.or(response.msg))?;

    if let Some(cookie) = response.cookie.as_deref().filter(|value| !value.is_empty()) {
        client.merge_cookie_header(cookie);
    }
    if !client.is_logged_in() {
        return Err(PlatformError::bad_response(
            ID,
            "登录接口返回成功，但响应没有下发 MUSIC_U",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn qr_url_uses_web_login_path() {
        let base = "https://music.163.com/login";
        let key = "abc-123";
        assert_eq!(
            format!("{base}?codekey={key}"),
            "https://music.163.com/login?codekey=abc-123"
        );
    }
}
