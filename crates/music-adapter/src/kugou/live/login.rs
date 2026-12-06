//! 酷狗扫码登录。
//!
//! 流程：
//! 1. `GET /v2/qrcode` 取二维码 key；
//! 2. 轮询 `GET /v2/get_userinfo_qrcode`；
//! 3. `data.status=4` 时拿到 token / userid，写入内存会话与本地文件。
//!
//! 登录签名材料只从环境变量读入，代码不内置真实盐值；`Debug` 不输出凭据。

use super::client::{value_i64, KugouEnvelope};
use super::config::{load_session_from_path, save_session_to, LoginConfig, StoredSession};
use super::crypto::{aes_hex_decrypt, aes_hex_encrypt, rsa_raw_encrypt_login};
use super::sign::{md5_hex, sign_meta, sign_params};
use super::ID;
use music_core::PlatformError;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const ENDPOINT_QR_KEY: &str = "/v2/qrcode";
pub const ENDPOINT_QR_POLL: &str = "/v2/get_userinfo_qrcode";
pub const ENDPOINT_SMS_SEND: &str = "/v7/send_mobile_code";
pub const ENDPOINT_SMS_LOGIN: &str = "/v7/login_by_verifycode";
pub const ENDPOINT_TOKEN_REFRESH: &str = "/v5/login_by_token";
pub const ENDPOINT_OPENPLAT_LOGIN: &str = "/v6/login_by_openplat";
pub const QR_PAGE: &str = "https://h5.kugou.com/apps/loginQRCode/html/index.html";
pub const POLL_INTERVAL: Duration = Duration::from_secs(1);
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);
const LOGIN_T3: &str = "MCwwLDAsMCwwLDAsMCwwLDA=";
const WX_TOKEN_PATH: &str = "/cgi-bin/token";
const WX_TICKET_PATH: &str = "/cgi-bin/ticket/getticket";
const WX_QR_PATH: &str = "/connect/sdk/qrconnect";
const WX_POLL_PATH: &str = "/connect/l/qrconnect";
const WX_ACCESS_TOKEN_PATH: &str = "/sns/oauth2/access_token";

/// 一次二维码登录会话。
pub(crate) struct QrLoginSession {
    pub qr_url: String,
    key: String,
}

impl std::fmt::Debug for QrLoginSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QrLoginSession")
            .field("qr_url", &self.qr_url)
            .field("key", &"<redacted>")
            .finish()
    }
}

/// 单次轮询结果。
pub(crate) enum QrPoll {
    Waiting,
    Scanned,
    Confirmed(StoredSession),
    Expired,
    Unknown(String),
}

/// 酷狗扫码登录入口。
pub struct KugouQrLogin {
    config: LoginConfig,
    http: reqwest::Client,
}

/// 导入酷狗会话 JSON（通常来自另一台设备的 `kugou-token.json`）。
///
/// 只做结构校验；token 是否仍有效由后续真实请求确认。
pub fn import_session(input: &str) -> Result<StoredSession, PlatformError> {
    let session: StoredSession = serde_json::from_str(input)
        .map_err(|error| PlatformError::config(ID, format!("酷狗会话 JSON 结构异常: {error}")))?;
    if !session.is_logged_in() {
        return Err(PlatformError::config(ID, "酷狗会话 JSON 缺少非空 token"));
    }
    Ok(session)
}

impl KugouQrLogin {
    pub fn new(config: LoginConfig) -> Result<Self, PlatformError> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| PlatformError::network(ID, "酷狗登录 HTTP 客户端初始化失败"))?;
        Ok(Self { config, http })
    }

    pub fn from_env() -> Result<Self, PlatformError> {
        let config = LoginConfig::from_env()
            .map_err(|error| PlatformError::config(ID, format!("酷狗登录配置不完整: {error}")))?;
        Self::new(config)
    }

    /// 发送手机验证码。
    pub async fn send_mobile_code(&self, mobile: &str) -> Result<(), PlatformError> {
        send_mobile_code(&self.http, &self.config, mobile).await
    }

    /// 手机号 + 验证码登录，成功后保存会话。
    pub async fn login_with_mobile_code(
        &self,
        mobile: &str,
        code: &str,
    ) -> Result<StoredSession, PlatformError> {
        let session = login_with_mobile_code(&self.http, &self.config, mobile, code).await?;
        persist(&self.config, &session)?;
        Ok(session)
    }

    /// 用现有 token 刷新登录态，成功后保存会话。
    pub async fn refresh_session(&self) -> Result<StoredSession, PlatformError> {
        let session = refresh_session(&self.http, &self.config).await?;
        persist(&self.config, &session)?;
        Ok(session)
    }

    /// 创建微信扫码会话。
    pub async fn wechat_qr_session(&self) -> Result<WechatQrSession, PlatformError> {
        wechat_qr_session(&self.http, &self.config).await
    }

    /// 轮询微信扫码状态。
    pub async fn wechat_poll(&self, uuid: &str) -> Result<WechatPoll, PlatformError> {
        wechat_poll(&self.http, &self.config, uuid).await
    }

    /// 微信确认后换取酷狗会话。
    pub async fn login_with_wechat_code(&self, code: &str) -> Result<StoredSession, PlatformError> {
        let session = login_with_wechat_code(&self.http, &self.config, code).await?;
        persist(&self.config, &session)?;
        Ok(session)
    }

    /// 扫码登录，成功后保存会话文件。
    ///
    /// `on_qr` 收到二维码内容；`on_status` 收到等待/已扫码状态。
    pub async fn login_with_qr<F, G>(
        &self,
        mut on_qr: F,
        mut on_status: G,
    ) -> Result<(), PlatformError>
    where
        F: FnMut(&str),
        G: FnMut(&str),
    {
        let session = start(&self.http, &self.config).await?;
        on_qr(&session.qr_url);

        let started = tokio::time::Instant::now();
        let mut last_status = String::new();

        loop {
            if started.elapsed() >= LOGIN_TIMEOUT {
                return Err(PlatformError::network(
                    ID,
                    "酷狗二维码登录超时，请重新执行 login",
                ));
            }
            tokio::time::sleep(POLL_INTERVAL).await;

            match poll(&self.http, &self.config, &session).await? {
                QrPoll::Waiting => notify_once(&mut last_status, "等待扫码", &mut on_status),
                QrPoll::Scanned => {
                    notify_once(&mut last_status, "已扫码，请在手机上确认", &mut on_status)
                }
                QrPoll::Confirmed(stored) => {
                    if let Some(path) = &self.config.session_file {
                        save_session_to(path, &stored).map_err(|error| {
                            PlatformError::bad_response(
                                ID,
                                format!("登录成功，但会话保存失败: {error}"),
                            )
                        })?;
                    }
                    on_status("登录成功");
                    return Ok(());
                }
                QrPoll::Expired => {
                    return Err(PlatformError::Unauthorized { platform: ID });
                }
                QrPoll::Unknown(message) => {
                    return Err(PlatformError::bad_response(
                        ID,
                        format!("酷狗二维码登录失败: {message}"),
                    ));
                }
            }
        }
    }
}

fn persist(config: &LoginConfig, session: &StoredSession) -> Result<(), PlatformError> {
    if let Some(path) = &config.session_file {
        save_session_to(path, session).map_err(|error| {
            PlatformError::bad_response(ID, format!("登录会话保存失败: {error}"))
        })?;
    }
    Ok(())
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default()
}

fn require_mobile(mobile: &str) -> Result<&str, PlatformError> {
    let mobile = mobile.trim();
    if mobile.is_empty() {
        return Err(PlatformError::config(ID, "手机号不能为空"));
    }
    Ok(mobile)
}

pub async fn send_mobile_code(
    http: &reqwest::Client,
    config: &LoginConfig,
    mobile: &str,
) -> Result<(), PlatformError> {
    let mobile = require_mobile(mobile)?;
    let body = json!({ "businessid": 5, "mobile": mobile, "plat": 3 });
    let envelope = post(http, config, ENDPOINT_SMS_SEND, &body, true).await?;
    if !envelope.is_success() {
        return Err(login_error(&envelope));
    }
    Ok(())
}

pub async fn login_with_mobile_code(
    http: &reqwest::Client,
    config: &LoginConfig,
    mobile: &str,
    code: &str,
) -> Result<StoredSession, PlatformError> {
    let mobile = require_mobile(mobile)?;
    let code = code.trim();
    if code.is_empty() {
        return Err(PlatformError::config(ID, "验证码不能为空"));
    }
    let encrypt = aes_hex_encrypt(&json!({ "mobile": mobile, "code": code }), None, None)?;
    let date_ms = now_millis();
    let pk = rsa_raw_encrypt_login(
        &json!({ "clienttime_ms": date_ms, "key": encrypt.key }).to_string(),
        config.edition,
    )?;
    let key = sign_meta(
        &date_ms.to_string(),
        &config.appid,
        &config.clientver,
        &config.sign_salt,
    );
    let masked = if mobile.len() >= 11 {
        format!("{}*****{}", &mobile[..2], &mobile[10..11])
    } else {
        mobile.to_string()
    };
    let body = json!({
        "plat": 1,
        "support_multi": 1,
        "t1": 0,
        "t2": 0,
        "t3": LOGIN_T3,
        "clienttime_ms": date_ms,
        "mobile": masked,
        "key": key,
        "pk": pk,
        "params": encrypt.ciphertext,
    });
    let envelope = post(http, config, ENDPOINT_SMS_LOGIN, &body, true).await?;
    if !envelope.is_success() {
        return Err(login_error(&envelope));
    }
    session_from_data(&envelope.data, Some(&encrypt.key), config)
}

pub async fn refresh_session(
    http: &reqwest::Client,
    config: &LoginConfig,
) -> Result<StoredSession, PlatformError> {
    let key = config
        .token_aes_key
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            PlatformError::config(
                ID,
                "token 刷新需要外部注入 KUGOU_LOGIN_AES_KEY / KUGOU_LOGIN_AES_IV",
            )
        })?;
    let iv = config
        .token_aes_iv
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            PlatformError::config(
                ID,
                "token 刷新需要外部注入 KUGOU_LOGIN_AES_KEY / KUGOU_LOGIN_AES_IV",
            )
        })?;
    let stored = if let Some(path) = &config.session_file {
        load_session_from_path(path)
    } else {
        super::config::load_session()
    }
    .ok_or(PlatformError::Unauthorized { platform: ID })?;
    if stored.token.trim().is_empty() {
        return Err(PlatformError::Unauthorized { platform: ID });
    }
    let date_ms = now_millis();
    let p3 = aes_hex_encrypt(
        &json!({ "clienttime": date_ms / 1000, "token": stored.token }),
        Some(key),
        Some(iv),
    )?;
    let params = aes_hex_encrypt(&json!({}), None, None)?;
    let pk = rsa_raw_encrypt_login(
        &json!({ "clienttime_ms": date_ms, "key": params.key }).to_string(),
        config.edition,
    )?;
    let body = json!({
        "dfid": config.device.dfid,
        "p3": p3.ciphertext,
        "plat": 1,
        "t1": 0,
        "t2": 0,
        "t3": LOGIN_T3,
        "pk": pk,
        "params": params.ciphertext,
        "userid": stored.userid.as_deref().unwrap_or("0"),
        "clienttime_ms": date_ms,
    });
    let envelope = post(http, config, ENDPOINT_TOKEN_REFRESH, &body, false).await?;
    if !envelope.is_success() {
        return Err(login_error(&envelope));
    }
    session_from_data(&envelope.data, Some(&params.key), config)
}

/// 微信扫码会话；`qr_url` 可直接渲染成二维码。
#[derive(Debug, Clone)]
pub struct WechatQrSession {
    pub uuid: String,
    pub qr_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WechatPoll {
    Waiting,
    Scanned,
    Confirmed(String),
    Expired,
}

pub async fn wechat_qr_session(
    http: &reqwest::Client,
    config: &LoginConfig,
) -> Result<WechatQrSession, PlatformError> {
    let (appid, secret) = wechat_credentials(config)?;
    let token: Value = wechat_get(
        http,
        &config.wx_api_base_url,
        WX_TOKEN_PATH,
        &[
            ("appid", appid),
            ("secret", secret),
            ("grant_type", "client_credential"),
        ],
    )
    .await?;
    let access_token = token
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or_else(|| PlatformError::config(ID, "微信 access_token 获取失败"))?;
    let ticket: Value = wechat_get(
        http,
        &config.wx_api_base_url,
        WX_TICKET_PATH,
        &[("access_token", access_token), ("type", "2")],
    )
    .await?;
    let ticket = ticket
        .get("ticket")
        .and_then(Value::as_str)
        .ok_or_else(|| PlatformError::config(ID, "微信 sdk ticket 获取失败"))?;

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default();
    let nonce = md5_hex(&format!(
        "{}-{}",
        timestamp,
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.subsec_nanos())
            .unwrap_or_default()
    ));
    let signature = sha1_hex(&format!(
        "appid={appid}&noncestr={nonce}&sdk_ticket={ticket}&timestamp={timestamp}"
    ));
    let response: Value = wechat_get(
        http,
        &config.wx_open_base_url,
        WX_QR_PATH,
        &[
            ("appid", appid),
            ("noncestr", &nonce),
            ("timestamp", &timestamp.to_string()),
            ("scope", "snsapi_userinfo"),
            ("signature", &signature),
        ],
    )
    .await?;
    let uuid = response
        .get("uuid")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| PlatformError::bad_response(ID, "微信二维码响应缺少 uuid"))?;
    Ok(WechatQrSession {
        uuid: uuid.to_string(),
        qr_url: format!("{}/connect/confirm?uuid={uuid}", config.wx_open_base_url),
    })
}

pub async fn wechat_poll(
    http: &reqwest::Client,
    config: &LoginConfig,
    uuid: &str,
) -> Result<WechatPoll, PlatformError> {
    let value: Value = wechat_get(
        http,
        &config.wx_long_base_url,
        WX_POLL_PATH,
        &[("f", "json"), ("uuid", uuid)],
    )
    .await?;
    let code = value
        .get("wx_errcode")
        .or_else(|| value.get("errcode"))
        .and_then(value_i64)
        .unwrap_or(0);
    match code {
        408 => Ok(WechatPoll::Waiting),
        404 => Ok(WechatPoll::Scanned),
        405 => value
            .get("wx_code")
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .map(|code| WechatPoll::Confirmed(code.to_string()))
            .ok_or_else(|| PlatformError::bad_response(ID, "微信确认后缺少授权 code")),
        402 => Ok(WechatPoll::Expired),
        other => Err(PlatformError::bad_response(
            ID,
            format!("微信扫码返回未知状态: {other}"),
        )),
    }
}

pub async fn login_with_wechat_code(
    http: &reqwest::Client,
    config: &LoginConfig,
    code: &str,
) -> Result<StoredSession, PlatformError> {
    let (appid, secret) = wechat_credentials(config)?;
    let token: Value = wechat_get(
        http,
        &config.wx_api_base_url,
        WX_ACCESS_TOKEN_PATH,
        &[
            ("appid", appid),
            ("secret", secret),
            ("code", code),
            ("grant_type", "authorization_code"),
        ],
    )
    .await?;
    let access_token = token
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or_else(|| PlatformError::config(ID, "微信授权 code 换取 access_token 失败"))?;
    let openid = token
        .get("openid")
        .and_then(Value::as_str)
        .ok_or_else(|| PlatformError::config(ID, "微信授权响应缺少 openid"))?;

    let date_ms = now_millis();
    let encrypt = aes_hex_encrypt(&json!({ "access_token": access_token }), None, None)?;
    let pk = rsa_raw_encrypt_login(
        &json!({ "clienttime_ms": date_ms, "key": encrypt.key }).to_string(),
        config.edition,
    )?;
    let body = json!({
        "dev": "",
        "force_login": 1,
        "partnerid": 36,
        "clienttime_ms": date_ms,
        "t1": 0,
        "t2": 0,
        "t3": LOGIN_T3,
        "openid": openid,
        "params": encrypt.ciphertext,
        "pk": pk,
    });
    let envelope = post(http, config, ENDPOINT_OPENPLAT_LOGIN, &body, false).await?;
    if !envelope.is_success() {
        return Err(login_error(&envelope));
    }
    session_from_data(&envelope.data, Some(&encrypt.key), config)
}

fn wechat_credentials(config: &LoginConfig) -> Result<(&str, &str), PlatformError> {
    let appid = config
        .wx_appid
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            PlatformError::config(ID, "微信登录需要外部注入 KUGOU_WX_APPID / KUGOU_WX_SECRET")
        })?;
    let secret = config
        .wx_secret
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            PlatformError::config(ID, "微信登录需要外部注入 KUGOU_WX_APPID / KUGOU_WX_SECRET")
        })?;
    Ok((appid, secret))
}

async fn wechat_get(
    http: &reqwest::Client,
    base: &str,
    path: &str,
    params: &[(&str, &str)],
) -> Result<Value, PlatformError> {
    let response = http
        .get(format!("{}{}", base.trim_end_matches('/'), path))
        .query(params)
        .header(reqwest::header::USER_AGENT, "SameWave/0.1")
        .send()
        .await
        .map_err(|_| PlatformError::network(ID, "微信登录请求失败"))?;
    if !response.status().is_success() {
        return Err(PlatformError::network(
            ID,
            format!("微信接口返回 HTTP {}", response.status()),
        ));
    }
    response
        .json()
        .await
        .map_err(|_| PlatformError::bad_response(ID, "微信登录响应不是合法 JSON"))
}

fn sha1_hex(input: &str) -> String {
    let digest = Sha1::digest(input.as_bytes());
    let mut out = String::with_capacity(40);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn session_from_data(
    data: &Value,
    decrypt_key: Option<&str>,
    config: &LoginConfig,
) -> Result<StoredSession, PlatformError> {
    let mut data = data.clone();
    if let (Some(secu), Some(key)) = (data.get("secu_params").and_then(Value::as_str), decrypt_key)
    {
        if let Ok(Value::Object(extra)) = aes_hex_decrypt(secu, key) {
            if let Value::Object(current) = &mut data {
                current.extend(extra);
            }
        }
    }
    let token = text_field(&data, &["token", "secu_token"])
        .ok_or_else(|| PlatformError::bad_response(ID, "登录成功但响应缺少 token"))?;
    Ok(StoredSession {
        token,
        userid: data
            .get("userid")
            .and_then(value_text)
            .filter(|value| !value.is_empty() && value != "0"),
        nickname: text_field(&data, &["nickname", "username"]),
        vip_token: text_field(&data, &["vip_token"]),
        vip_type: data
            .get("vip_type")
            .and_then(value_text)
            .filter(|value| !value.is_empty() && value != "0"),
        dfid: Some(config.device.dfid.clone()),
        mid: Some(config.device.mid.clone()),
        uuid: Some(config.device.uuid.clone()),
    })
}

async fn post(
    http: &reqwest::Client,
    config: &LoginConfig,
    path: &str,
    body: &Value,
    support_calm: bool,
) -> Result<KugouEnvelope, PlatformError> {
    let body_text = body.to_string();
    let mut params = common_params(config);
    sign_params(&mut params, &body_text, &config.sign_salt);
    let clienttime = params
        .get("clienttime")
        .cloned()
        .unwrap_or_else(|| "0".into());
    let mut request = http
        .post(format!("{}{}", config.base_url, path))
        .query(
            &params
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect::<Vec<_>>(),
        )
        .header(reqwest::header::USER_AGENT, &config.user_agent)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/json;charset=utf-8",
        )
        .header("dfid", &config.device.dfid)
        .header("mid", &config.device.mid)
        .header("clienttime", clienttime)
        .header(
            reqwest::header::COOKIE,
            format!(
                "dfid={}; KUGOU_API_MID={}",
                config.device.dfid, config.device.mid
            ),
        )
        .body(body_text);
    if support_calm {
        request = request.header("support-calm", "1");
    }
    let response = request
        .send()
        .await
        .map_err(|_| PlatformError::network(ID, "酷狗登录请求失败"))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(PlatformError::network(
            ID,
            format!("酷狗登录接口返回 HTTP {status}"),
        ));
    }
    response
        .json()
        .await
        .map_err(|_| PlatformError::bad_response(ID, "酷狗登录响应不是合法 JSON"))
}

pub(crate) async fn start(
    http: &reqwest::Client,
    config: &LoginConfig,
) -> Result<QrLoginSession, PlatformError> {
    let mut params = common_params(config);
    params.insert("type".into(), "1".into());
    params.insert("plat".into(), "4".into());
    params.insert("srcappid".into(), config.srcappid.clone());
    params.insert(
        "qrcode_txt".into(),
        format!("{QR_PAGE}?appid={}&", config.platform_appid),
    );

    let envelope = send(http, config, ENDPOINT_QR_KEY, params).await?;
    let key = envelope
        .data
        .get("qrcode")
        .and_then(Value::as_str)
        .filter(|key| !key.trim().is_empty())
        .ok_or_else(|| PlatformError::bad_response(ID, "二维码响应缺少 qrcode"))?;

    Ok(QrLoginSession {
        qr_url: format!("{QR_PAGE}?qrcode={key}"),
        key: key.to_string(),
    })
}

pub(crate) async fn poll(
    http: &reqwest::Client,
    config: &LoginConfig,
    session: &QrLoginSession,
) -> Result<QrPoll, PlatformError> {
    let mut params = common_params(config);
    // 二维码 key 用登录 appid（1001）生成，但轮询授权结果要用平台 appid
    // （标准版 1005 / 概念版 3116），否则拿到的 token 不能用于云歌单接口。
    params.insert("appid".into(), config.platform_appid.clone());
    params.insert("plat".into(), "4".into());
    params.insert("srcappid".into(), config.srcappid.clone());
    params.insert("qrcode".into(), session.key.clone());

    let envelope = send(http, config, ENDPOINT_QR_POLL, params).await?;
    let status = envelope
        .data
        .get("status")
        .and_then(value_i64)
        .ok_or_else(|| PlatformError::bad_response(ID, "二维码轮询缺少 status"))?;

    match status {
        1 => Ok(QrPoll::Waiting),
        2 => Ok(QrPoll::Scanned),
        4 => {
            let token = envelope
                .data
                .get("token")
                .and_then(Value::as_str)
                .filter(|token| !token.trim().is_empty())
                .ok_or_else(|| PlatformError::bad_response(ID, "二维码授权成功但未返回 token"))?;
            let userid = envelope
                .data
                .get("userid")
                .and_then(value_text)
                .filter(|userid| !userid.is_empty());
            Ok(QrPoll::Confirmed(StoredSession {
                token: token.to_string(),
                userid,
                nickname: text_field(&envelope.data, &["nickname", "username"]),
                vip_token: text_field(&envelope.data, &["vip_token"]),
                vip_type: envelope
                    .data
                    .get("vip_type")
                    .and_then(value_text)
                    .filter(|value| !value.is_empty() && value != "0"),
                dfid: Some(config.device.dfid.clone()),
                mid: Some(config.device.mid.clone()),
                uuid: Some(config.device.uuid.clone()),
            }))
        }
        0 => Ok(QrPoll::Expired),
        other => Ok(QrPoll::Unknown(format!("data.status={other}"))),
    }
}

fn common_params(config: &LoginConfig) -> BTreeMap<String, String> {
    let mut params = BTreeMap::new();
    params.insert("dfid".into(), config.device.dfid.clone());
    params.insert("mid".into(), config.device.mid.clone());
    params.insert("uuid".into(), config.device.uuid.clone());
    params.insert("appid".into(), config.appid.clone());
    params.insert("clientver".into(), config.clientver.clone());
    params.insert(
        "clienttime".into(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs().to_string())
            .unwrap_or_else(|_| "0".into()),
    );
    params
}

async fn send(
    http: &reqwest::Client,
    config: &LoginConfig,
    path: &str,
    mut params: BTreeMap<String, String>,
) -> Result<KugouEnvelope, PlatformError> {
    sign_params(&mut params, "", &config.sign_salt);
    let clienttime = params
        .get("clienttime")
        .cloned()
        .unwrap_or_else(|| "0".into());
    let response = http
        .get(format!("{}{}", config.base_url, path))
        .query(
            &params
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect::<Vec<_>>(),
        )
        .header(reqwest::header::USER_AGENT, &config.user_agent)
        .header("dfid", &config.device.dfid)
        .header("mid", &config.device.mid)
        .header("clienttime", clienttime)
        .header(
            reqwest::header::COOKIE,
            format!(
                "dfid={}; KUGOU_API_MID={}",
                config.device.dfid, config.device.mid
            ),
        )
        .send()
        .await
        .map_err(|_| PlatformError::network(ID, "酷狗登录请求失败"))?;

    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(PlatformError::network(
            ID,
            format!("酷狗登录接口返回 HTTP {status}"),
        ));
    }

    let envelope: KugouEnvelope = response
        .json()
        .await
        .map_err(|_| PlatformError::bad_response(ID, "酷狗登录响应不是合法 JSON"))?;
    if !envelope.is_success() {
        return Err(login_error(&envelope));
    }
    Ok(envelope)
}

fn login_error(envelope: &KugouEnvelope) -> PlatformError {
    let code = envelope.code();
    let message = envelope
        .message()
        .or_else(|| envelope.data.as_str())
        .unwrap_or("未知错误");
    if code == 20006 {
        return PlatformError::config(
            ID,
            format!(
                "酷狗登录签名被拒，请检查 KUGOU_LOGIN_SIGN_SALT（error_code=20006: {message}）"
            ),
        );
    }
    envelope.error()
}

fn text_field(data: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| data.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn value_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn notify_once(last: &mut String, status: &str, on_status: &mut impl FnMut(&str)) {
    if last != status {
        *last = status.to_string();
        on_status(status);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kugou::live::client::expected_signature;
    use serde_json::json;
    use std::collections::HashMap;
    use std::fs;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    fn config(server: &MockServer) -> LoginConfig {
        LoginConfig::new(server.uri(), "test-login-salt").with_session_file(temp_path("session"))
    }

    fn temp_path(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        std::env::temp_dir().join(format!(
            "kugou-login-{tag}-{}-{nanos}.json",
            std::process::id()
        ))
    }

    fn query_map(request: &Request) -> HashMap<String, String> {
        request.url.query_pairs().into_owned().collect()
    }

    fn body_text(request: &Request) -> String {
        String::from_utf8_lossy(&request.body).to_string()
    }

    fn assert_signature(request: &Request) {
        let params = query_map(request);
        let mut sorted = BTreeMap::new();
        for (key, value) in &params {
            if key != "signature" {
                sorted.insert(key.clone(), value.clone());
            }
        }
        assert_eq!(
            params.get("signature").expect("应包含 signature"),
            &expected_signature(&sorted, &body_text(request), "test-login-salt")
        );
    }

    #[tokio::test]
    async fn start_signs_request_and_builds_qr_url() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(ENDPOINT_QR_KEY))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": 1,
                "error_code": 0,
                "data": {"qrcode": "abc123"}
            })))
            .mount(&server)
            .await;

        let cfg = config(&server);
        let session = start(&reqwest::Client::new(), &cfg)
            .await
            .expect("二维码应可创建");
        assert_eq!(
            session.qr_url,
            "https://h5.kugou.com/apps/loginQRCode/html/index.html?qrcode=abc123"
        );

        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 1);
        let params = query_map(&requests[0]);
        assert_eq!(params.get("appid").map(String::as_str), Some("1001"));
        assert_eq!(params.get("plat").map(String::as_str), Some("4"));
        assert_eq!(params.get("type").map(String::as_str), Some("1"));
        assert_eq!(params.get("srcappid").map(String::as_str), Some("2919"));
        assert_eq!(params.get("dfid").map(String::as_str), Some("test-dfid"));
        assert_signature(&requests[0]);
    }

    #[tokio::test]
    async fn poll_maps_waiting_scanned_confirmed_and_expired() {
        for (status, expected) in [(1_u64, "waiting"), (2, "scanned"), (0, "expired")] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path(ENDPOINT_QR_KEY))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                    "status": 1,
                    "error_code": 0,
                    "data": {"qrcode": "key"}
                })))
                .mount(&server)
                .await;
            Mock::given(method("GET"))
                .and(path(ENDPOINT_QR_POLL))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                    "status": 1,
                    "error_code": 0,
                    "data": {"status": status}
                })))
                .mount(&server)
                .await;

            let cfg = config(&server);
            let http = reqwest::Client::new();
            let session = start(&http, &cfg).await.expect("二维码应可创建");
            let polled = poll(&http, &cfg, &session).await.expect("轮询应成功");
            match (expected, polled) {
                ("waiting", QrPoll::Waiting)
                | ("scanned", QrPoll::Scanned)
                | ("expired", QrPoll::Expired) => {}
                _ => panic!("状态映射错误: {expected}"),
            }

            let requests = server.received_requests().await.unwrap();
            let poll_request = requests
                .iter()
                .find(|request| request.url.path() == ENDPOINT_QR_POLL)
                .expect("应有轮询请求");
            assert_eq!(
                query_map(poll_request).get("qrcode").map(String::as_str),
                Some("key")
            );
            assert_eq!(
                query_map(poll_request).get("appid").map(String::as_str),
                Some("1005")
            );
            assert_signature(poll_request);
        }
    }

    #[tokio::test]
    async fn poll_confirmed_returns_session_and_keeps_credentials_out_of_debug() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(ENDPOINT_QR_KEY))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": 1,
                "error_code": 0,
                "data": {"qrcode": "key"}
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(ENDPOINT_QR_POLL))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": 1,
                "error_code": 0,
                "data": {
                    "status": 4,
                    "token": "user-token",
                    "userid": 42,
                    "nickname": "测试用户",
                    "vip_type": 1
                }
            })))
            .mount(&server)
            .await;

        let cfg = config(&server);
        let path = cfg.session_file.clone().unwrap();
        let http = reqwest::Client::new();
        let session = start(&http, &cfg).await.expect("二维码应可创建");
        let QrPoll::Confirmed(stored) = poll(&http, &cfg, &session).await.expect("轮询应成功")
        else {
            panic!("应返回授权成功");
        };
        assert_eq!(stored.token, "user-token");
        assert_eq!(stored.userid.as_deref(), Some("42"));
        assert_eq!(stored.nickname.as_deref(), Some("测试用户"));
        assert_eq!(stored.vip_type.as_deref(), Some("1"));
        assert!(!format!("{stored:?}").contains("user-token"));

        save_session_to(&path, &stored).expect("会话应可保存");
        let reloaded = crate::kugou::live::config::load_session_from_path(&path).unwrap();
        assert_eq!(reloaded.token, "user-token");
        let _ = fs::remove_file(path);
    }

    #[tokio::test]
    async fn signature_error_points_to_login_salt() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(ENDPOINT_QR_KEY))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": 0,
                "error_code": 20006,
                "error_msg": "err signature",
                "data": null
            })))
            .mount(&server)
            .await;

        let error = start(&reqwest::Client::new(), &config(&server))
            .await
            .expect_err("签名错误应失败");
        match error {
            PlatformError::Config { message, .. } => {
                assert!(message.contains("KUGOU_LOGIN_SIGN_SALT"));
            }
            other => panic!("应映射为配置错误，实际: {other}"),
        }
    }

    #[tokio::test]
    async fn login_with_qr_saves_session_and_reports_status() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(ENDPOINT_QR_KEY))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": 1,
                "error_code": 0,
                "data": {"qrcode": "key"}
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(ENDPOINT_QR_POLL))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": 1,
                "error_code": 0,
                "data": {"status": 4, "token": "user-token", "userid": "42"}
            })))
            .mount(&server)
            .await;

        let cfg = config(&server);
        let path = cfg.session_file.clone().unwrap();
        let platform = KugouQrLogin::new(cfg).expect("登录客户端应可初始化");
        let mut qr_url = String::new();
        let mut statuses = Vec::new();
        platform
            .login_with_qr(
                |url| qr_url = url.to_string(),
                |status| statuses.push(status.to_string()),
            )
            .await
            .expect("扫码登录应成功");

        assert!(qr_url.ends_with("?qrcode=key"));
        assert_eq!(statuses.last().map(String::as_str), Some("登录成功"));
        let stored = crate::kugou::live::config::load_session_from_path(&path).unwrap();
        assert_eq!(stored.token, "user-token");
        let _ = fs::remove_file(path);
    }

    #[tokio::test]
    async fn mobile_captcha_login_sends_encrypted_payload_and_saves_session() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path(ENDPOINT_SMS_SEND))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": 1, "error_code": 0, "data": {}
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path(ENDPOINT_SMS_LOGIN))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": 1,
                "error_code": 0,
                "data": {"token": "sms-token", "userid": 42, "nickname": "短信用户"}
            })))
            .mount(&server)
            .await;

        let cfg = config(&server);
        let path = cfg.session_file.clone().unwrap();
        let platform = KugouQrLogin::new(cfg).unwrap();
        platform.send_mobile_code("13800138000").await.unwrap();
        let stored = platform
            .login_with_mobile_code("13800138000", "1234")
            .await
            .unwrap();
        assert_eq!(stored.token, "sms-token");
        assert_eq!(stored.nickname.as_deref(), Some("短信用户"));

        let requests = server.received_requests().await.unwrap();
        let login = requests
            .iter()
            .find(|request| request.url.path() == ENDPOINT_SMS_LOGIN)
            .unwrap();
        assert_signature(login);
        let body: Value = serde_json::from_slice(&login.body).unwrap();
        assert_eq!(body["mobile"], "13*****0");
        assert!(body["params"]
            .as_str()
            .is_some_and(|value| !value.is_empty()));
        assert_eq!(body["pk"].as_str().map(str::len), Some(256));
        assert_eq!(body["t3"], LOGIN_T3);
        assert_eq!(
            crate::kugou::live::config::load_session_from_path(&path)
                .unwrap()
                .token,
            "sms-token"
        );
        let _ = fs::remove_file(path);
    }

    #[tokio::test]
    async fn wechat_qr_creation_poll_and_code_login_are_offline_testable() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(WX_TOKEN_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": "wx-token", "expires_in": 7200
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(WX_TICKET_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "errcode": 0, "ticket": "wx-ticket"
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(WX_QR_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "errcode": 0, "uuid": "wx-uuid"
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(WX_POLL_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "wx_errcode": 405, "wx_code": "wx-code"
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(WX_ACCESS_TOKEN_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": "wx-user-token", "openid": "wx-openid"
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path(ENDPOINT_OPENPLAT_LOGIN))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": 1,
                "error_code": 0,
                "data": {"token": "wechat-kugou-token", "userid": 7}
            })))
            .mount(&server)
            .await;

        let cfg = LoginConfig::new(server.uri(), "test-login-salt")
            .with_wechat("wx-app", "wx-secret")
            .with_wechat_bases(server.uri(), server.uri(), server.uri())
            .with_session_file(temp_path("wechat"));
        let platform = KugouQrLogin::new(cfg).unwrap();
        let session = platform.wechat_qr_session().await.unwrap();
        assert_eq!(session.uuid, "wx-uuid");
        assert!(session.qr_url.ends_with("/connect/confirm?uuid=wx-uuid"));
        assert_eq!(
            platform.wechat_poll(&session.uuid).await.unwrap(),
            WechatPoll::Confirmed("wx-code".to_string())
        );
        let stored = platform.login_with_wechat_code("wx-code").await.unwrap();
        assert_eq!(stored.token, "wechat-kugou-token");

        let requests = server.received_requests().await.unwrap();
        let openplat = requests
            .iter()
            .find(|request| request.url.path() == ENDPOINT_OPENPLAT_LOGIN)
            .unwrap();
        let body: Value = serde_json::from_slice(&openplat.body).unwrap();
        assert_eq!(body["partnerid"], 36);
        assert_eq!(body["openid"], "wx-openid");
        assert_eq!(body["pk"].as_str().map(str::len), Some(256));
        assert!(body["params"]
            .as_str()
            .is_some_and(|value| !value.is_empty()));
    }

    #[tokio::test]
    async fn token_refresh_uses_injected_cipher_and_rotates_session() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path(ENDPOINT_TOKEN_REFRESH))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": 1,
                "error_code": 0,
                "data": {"token": "rotated-token", "userid": 42}
            })))
            .mount(&server)
            .await;

        let path = temp_path("refresh");
        let cfg = config(&server)
            .with_session_file(path.clone())
            .with_token_cipher("0123456789abcdef", "fedcba9876543210");
        save_session_to(
            &path,
            &StoredSession {
                token: "old-token".into(),
                userid: Some("42".into()),
                nickname: Some("测试用户".into()),
                vip_token: None,
                vip_type: None,
                dfid: Some("test-dfid".into()),
                mid: Some("test-mid".into()),
                uuid: Some("test-uuid".into()),
            },
        )
        .unwrap();
        let platform = KugouQrLogin::new(cfg).unwrap();
        let stored = platform.refresh_session().await.unwrap();
        assert_eq!(stored.token, "rotated-token");

        let requests = server.received_requests().await.unwrap();
        let refresh = requests
            .iter()
            .find(|request| request.url.path() == ENDPOINT_TOKEN_REFRESH)
            .unwrap();
        let body: Value = serde_json::from_slice(&refresh.body).unwrap();
        assert!(body["p3"].as_str().is_some_and(|value| !value.is_empty()));
        assert!(body["params"]
            .as_str()
            .is_some_and(|value| !value.is_empty()));
        assert_eq!(body["pk"].as_str().map(str::len), Some(256));
        let _ = fs::remove_file(path);
    }
}
