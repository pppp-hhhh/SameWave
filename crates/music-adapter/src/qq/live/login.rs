//! QQ 音乐扫码登录。
//!
//! 这是 QQ 互联网页授权链路，不是 QQ 客户端登录：
//! 1. `ptqrshow` 取二维码 PNG 与 `qrsig`；
//! 2. `ptqrlogin` 轮询（66 待扫 / 67 待确认 / 65、68 过期 / 0 成功）；
//! 3. 访问成功返回的 `check_sig` 跳转链，拿 `p_skey` / `skey`；
//! 4. `graph.qq.com/oauth2.0/authorize` 换 `code`；
//! 5. `QQConnectLogin.LoginServer/QQLogin` 换 `qm_keyst`。
//!
//! 全程只操作内存 Cookie；登录成功后由调用方决定是否写入 `0600` 会话文件。

use super::cookie::{default_cookie_file, CookieJar};
use crate::qq::auth::{hash33, QqAuth};
use crate::qq::ID;
use music_core::PlatformError;
use reqwest::header::{HeaderMap, ACCEPT, COOKIE, ORIGIN, REFERER, SET_COOKIE, USER_AGENT};
use reqwest::{Client, Response, StatusCode};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;
use std::{env, fmt, fs};

pub const QR_SHOW_URL: &str = "https://ssl.ptlogin2.qq.com/ptqrshow";
pub const QR_POLL_URL: &str = "https://ssl.ptlogin2.qq.com/ptqrlogin";
pub const AUTHORIZE_URL: &str = "https://graph.qq.com/oauth2.0/authorize";
pub const MUSICU_URL: &str = "https://u.y.qq.com/cgi-bin/musicu.fcg";
pub const WECHAT_QR_PAGE_URL: &str = "https://open.weixin.qq.com/connect/qrconnect";
pub const WECHAT_QR_IMAGE_BASE: &str = "https://open.weixin.qq.com/connect/qrcode";
pub const WECHAT_POLL_URL: &str = "https://lp.open.weixin.qq.com/connect/l/qrconnect";
pub const WECHAT_APPID: &str = "wx48db31d50e334801";
pub const PT_APPID: &str = "716027609";
pub const PT_DAID: &str = "383";
pub const PT_AID: &str = "100497308";
pub const PT_U1: &str = "https://graph.qq.com/oauth2.0/login_jump";
pub const AUTHORIZE_REDIRECT: &str =
    "https://y.qq.com/portal/wx_redirect.html?login_type=1&surl=https://y.qq.com/";
pub const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) \
AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

pub const POLL_INTERVAL: Duration = Duration::from_secs(2);
pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);
pub const QR_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// 登录所需端点；测试时可整体指向 wiremock。
#[derive(Clone)]
pub struct QqLoginConfig {
    pub qr_show_url: String,
    pub qr_poll_url: String,
    pub authorize_url: String,
    pub musicu_url: String,
    pub wechat_qr_page_url: String,
    pub wechat_qr_image_base: String,
    pub wechat_poll_url: String,
    pub user_agent: String,
    pub cookie_file: Option<PathBuf>,
}

impl Default for QqLoginConfig {
    fn default() -> Self {
        Self {
            qr_show_url: QR_SHOW_URL.into(),
            qr_poll_url: QR_POLL_URL.into(),
            authorize_url: AUTHORIZE_URL.into(),
            musicu_url: MUSICU_URL.into(),
            wechat_qr_page_url: WECHAT_QR_PAGE_URL.into(),
            wechat_qr_image_base: WECHAT_QR_IMAGE_BASE.into(),
            wechat_poll_url: WECHAT_POLL_URL.into(),
            user_agent: DEFAULT_USER_AGENT.into(),
            cookie_file: default_cookie_file(),
        }
    }
}

impl QqLoginConfig {
    /// 测试与离线验证使用的配置：不落盘。
    pub fn offline(base_url: impl Into<String>) -> Self {
        let base = base_url.into();
        Self {
            qr_show_url: format!("{base}/ptqrshow"),
            qr_poll_url: format!("{base}/ptqrlogin"),
            authorize_url: format!("{base}/oauth2/authorize"),
            musicu_url: format!("{base}/musicu.fcg"),
            wechat_qr_page_url: format!("{base}/wechat/qrconnect"),
            wechat_qr_image_base: format!("{base}/wechat/qrcode"),
            wechat_poll_url: format!("{base}/wechat/l/qrconnect"),
            user_agent: DEFAULT_USER_AGENT.into(),
            cookie_file: None,
        }
    }
}

impl fmt::Debug for QqLoginConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QqLoginConfig")
            .field("qr_show_url", &self.qr_show_url)
            .field("qr_poll_url", &self.qr_poll_url)
            .field("authorize_url", &self.authorize_url)
            .field("musicu_url", &self.musicu_url)
            .field("wechat_qr_page_url", &self.wechat_qr_page_url)
            .field("wechat_qr_image_base", &self.wechat_qr_image_base)
            .field("wechat_poll_url", &self.wechat_poll_url)
            .field("cookie_file", &self.cookie_file)
            .finish()
    }
}

/// 一次扫码会话。
pub struct QqLoginSession {
    pub qrsig: String,
    pub image_png: Vec<u8>,
    jar: CookieJar,
}

impl fmt::Debug for QqLoginSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QqLoginSession")
            .field("qrsig", &"<redacted>")
            .field("image_bytes", &self.image_png.len())
            .finish()
    }
}

/// 单次轮询结果。
#[derive(Debug)]
pub enum LoginState {
    Waiting,
    Scanned,
    Expired,
    Confirmed { auth: QqAuth, nickname: String },
}

/// 微信扫码会话。二维码图片通常是 JPEG，不保证有 PNG 头。
pub struct WechatLoginSession {
    pub uuid: String,
    pub image_bytes: Vec<u8>,
}

impl fmt::Debug for WechatLoginSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WechatLoginSession")
            .field("uuid", &"<redacted>")
            .field("image_bytes", &self.image_bytes.len())
            .finish()
    }
}

#[derive(Debug)]
pub enum WechatLoginState {
    Waiting,
    Scanned,
    Confirmed { code: String },
    Expired,
    Refused,
}

pub struct QqLoginClient {
    http: Client,
    config: QqLoginConfig,
}

impl QqLoginClient {
    pub fn new(config: QqLoginConfig) -> Result<Self, PlatformError> {
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(10))
            .user_agent(&config.user_agent)
            .build()
            .map_err(|_| PlatformError::network(ID, "QQ 登录 HTTP 客户端初始化失败"))?;
        Ok(Self { http, config })
    }

    pub fn from_env() -> Result<Self, PlatformError> {
        let mut config = QqLoginConfig::default();
        if let Some(path) = env_non_empty(super::config::ENV_COOKIE_FILE) {
            config.cookie_file = Some(PathBuf::from(path));
        }
        Self::new(config)
    }

    pub fn config(&self) -> &QqLoginConfig {
        &self.config
    }

    pub async fn start(&self) -> Result<QqLoginSession, PlatformError> {
        let params = [
            ("appid", PT_APPID),
            ("e", "2"),
            ("l", "M"),
            ("s", "3"),
            ("d", "72"),
            ("v", "4"),
            ("t", "0.123456"),
            ("daid", PT_DAID),
            ("pt_3rd_aid", PT_AID),
            ("u1", PT_U1),
        ];
        let response = self
            .http
            .get(&self.config.qr_show_url)
            .query(&params)
            .header(REFERER, "https://xui.ptlogin2.qq.com/")
            .header(ACCEPT, "image/avif,image/webp,image/apng,image/*,*/*;q=0.8")
            .header(USER_AGENT, &self.config.user_agent)
            .send()
            .await
            .map_err(|error| request_error("二维码请求失败", &error))?;

        let status = response.status();
        let mut jar = CookieJar::default();
        capture_cookies(response.headers(), &mut jar);
        let bytes = response
            .bytes()
            .await
            .map_err(|error| request_error("二维码响应读取失败", &error))?;
        ensure_success(status, "二维码请求")?;
        if bytes.is_empty() {
            return Err(PlatformError::bad_response(ID, "二维码响应为空"));
        }

        let qrsig = jar
            .get("qrsig")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| PlatformError::bad_response(ID, "二维码响应未下发 qrsig"))?
            .to_string();

        Ok(QqLoginSession {
            qrsig,
            image_png: bytes.to_vec(),
            jar,
        })
    }

    /// 微信 OAuth 扫码：先取授权页解析 uuid，再下载二维码图片。
    /// 整个流程有独立的 15 秒超时，避免 TUI 长期停在“正在申请二维码”。
    pub async fn start_wechat(&self) -> Result<WechatLoginSession, PlatformError> {
        let response = tokio::time::timeout(
            QR_REQUEST_TIMEOUT,
            self.http
                .get(&self.config.wechat_qr_page_url)
                .query(&[
                    ("appid", WECHAT_APPID),
                    (
                        "redirect_uri",
                        "https://y.qq.com/portal/wx_redirect.html?login_type=2&surl=https://y.qq.com/",
                    ),
                    ("response_type", "code"),
                    ("scope", "snsapi_login"),
                    ("state", "STATE"),
                    (
                        "href",
                        "https://y.qq.com/mediastyle/music_v17/src/css/popup_wechat.css",
                    ),
                    ("login_type", "jssdk"),
                ])
                .header(REFERER, "https://y.qq.com/")
                .header(USER_AGENT, &self.config.user_agent)
                .send(),
        )
        .await
        .map_err(|_| PlatformError::network(ID, "微信二维码页面请求超时"))?
        .map_err(|error| request_error("微信二维码页面请求失败", &error))?;

        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|error| request_error("微信二维码页面读取失败", &error))?;
        ensure_success(status, "微信二维码页面")?;
        let uuid = parse_wechat_uuid(&text)
            .ok_or_else(|| PlatformError::bad_response(ID, "微信授权页没有 uuid"))?;

        let image_url = format!(
            "{}/{}",
            self.config.wechat_qr_image_base.trim_end_matches('/'),
            uuid
        );
        let response = tokio::time::timeout(
            QR_REQUEST_TIMEOUT,
            self.http
                .get(&image_url)
                .header(REFERER, "https://open.weixin.qq.com/")
                .header(USER_AGENT, &self.config.user_agent)
                .send(),
        )
        .await
        .map_err(|_| PlatformError::network(ID, "微信二维码图片请求超时"))?
        .map_err(|error| request_error("微信二维码图片请求失败", &error))?;
        let status = response.status();
        let bytes = response
            .bytes()
            .await
            .map_err(|error| request_error("微信二维码图片读取失败", &error))?;
        ensure_success(status, "微信二维码图片")?;
        if bytes.is_empty() {
            return Err(PlatformError::bad_response(ID, "微信二维码图片为空"));
        }

        Ok(WechatLoginSession {
            uuid,
            image_bytes: bytes.to_vec(),
        })
    }

    /// 长轮询微信扫码结果。
    pub async fn poll_wechat(
        &self,
        session: &WechatLoginSession,
    ) -> Result<WechatLoginState, PlatformError> {
        let timestamp = now_millis().to_string();
        let text = self
            .http
            .get(&self.config.wechat_poll_url)
            .query(&[("uuid", session.uuid.as_str()), ("_", timestamp.as_str())])
            .header(REFERER, "https://open.weixin.qq.com/")
            .header(USER_AGENT, &self.config.user_agent)
            .send()
            .await
            .map_err(|error| request_error("微信扫码轮询失败", &error))?
            .text()
            .await
            .map_err(|error| request_error("微信扫码轮询响应读取失败", &error))?;
        let (code, wx_code) = parse_wechat_poll(&text)
            .ok_or_else(|| PlatformError::bad_response(ID, "微信扫码轮询响应无法解析"))?;
        match code {
            408 => Ok(WechatLoginState::Waiting),
            404 => Ok(WechatLoginState::Scanned),
            405 => {
                let code = wx_code
                    .filter(|value| !value.trim().is_empty())
                    .ok_or_else(|| PlatformError::bad_response(ID, "微信已确认但缺少 code"))?;
                Ok(WechatLoginState::Confirmed { code })
            }
            402 => Ok(WechatLoginState::Expired),
            403 => Ok(WechatLoginState::Refused),
            other => Err(PlatformError::bad_response(
                ID,
                format!("微信扫码返回未知状态 {other}"),
            )),
        }
    }

    /// 用微信授权 code 换 QQ 音乐票据。返回登录态与昵称。
    pub async fn exchange_wechat_code(
        &self,
        code: &str,
    ) -> Result<(QqAuth, String), PlatformError> {
        if code.trim().is_empty() {
            return Err(PlatformError::bad_response(ID, "微信 code 为空"));
        }
        let body = json!({
            "comm": {
                "ct": 11,
                "cv": 14090008,
                "v": 14090008,
                "tmeAppID": "qqmusic",
                "tmeLoginType": 1,
            },
            "req": {
                "module": "music.login.LoginServer",
                "method": "Login",
                "param": {
                    "code": code,
                    "strAppid": WECHAT_APPID,
                }
            }
        });

        let response = self
            .http
            .post(&self.config.musicu_url)
            .header(REFERER, "https://y.qq.com/")
            .header(ORIGIN, "https://y.qq.com")
            .header(USER_AGENT, &self.config.user_agent)
            .json(&body)
            .send()
            .await
            .map_err(|error| request_error("微信换票请求失败", &error))?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|error| request_error("微信换票响应读取失败", &error))?;
        ensure_success(status, "微信换票")?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|_| PlatformError::bad_response(ID, "微信换票响应不是合法 JSON"))?;

        if let Some(code) = value
            .get("req")
            .and_then(|req| req.get("code"))
            .and_then(Value::as_i64)
            .or_else(|| value.get("code").and_then(Value::as_i64))
        {
            if code != 0 {
                return Err(super::error::map_code(code, "微信登录换票失败"));
            }
        }
        let data = value
            .get("req")
            .and_then(|req| req.get("data"))
            .or_else(|| value.get("data"))
            .ok_or_else(|| PlatformError::bad_response(ID, "微信换票响应缺少 data"))?;

        let musickey = find_scalar(data, &["musickey", "qqmusic_key"])
            .ok_or_else(|| PlatformError::bad_response(ID, "微信换票未返回 musickey"))?;
        let musicid = find_scalar(data, &["str_musicid", "musicid", "uin"])
            .ok_or_else(|| PlatformError::bad_response(ID, "微信换票未返回 musicid"))?;
        let uin = musicid
            .trim()
            .strip_prefix('o')
            .or_else(|| musicid.trim().strip_prefix('O'))
            .unwrap_or_else(|| musicid.trim())
            .to_string();
        if uin.is_empty() {
            return Err(PlatformError::bad_response(ID, "微信换票返回空 musicid"));
        }

        let mut jar = CookieJar::default();
        jar.insert("login_type", "2");
        jar.insert("wxuin", uin.clone());
        jar.insert("uin", format!("o{uin}"));
        jar.insert("qqmusic_uin", format!("o{uin}"));
        jar.insert("qm_keyst", musickey.clone());
        jar.insert("qqmusic_key", musickey.clone());
        jar.insert("tmeLoginType", "1");
        for (name, keys) in [
            ("musicid", &["str_musicid", "musicid"][..]),
            ("openid", &["openid"][..]),
            ("unionid", &["unionid"][..]),
            ("refresh_token", &["refresh_token"][..]),
            ("refresh_key", &["refresh_key"][..]),
            ("access_token", &["access_token"][..]),
            ("expired_at", &["expired_at", "expires_at"][..]),
        ] {
            if let Some(value) = find_scalar(data, keys) {
                jar.insert(name, value);
            }
        }
        let header = jar
            .header()
            .ok_or_else(|| PlatformError::bad_response(ID, "微信换票未生成 Cookie"))?;
        let auth = QqAuth::from_cookie(&header);
        if !auth.is_logged_in() {
            return Err(PlatformError::bad_response(
                ID,
                "微信换票结果不是有效登录态",
            ));
        }
        let nickname =
            find_scalar(data, &["nick", "nickname"]).unwrap_or_else(|| "微信用户".to_string());
        Ok((auth, nickname))
    }

    pub async fn poll(&self, session: &mut QqLoginSession) -> Result<LoginState, PlatformError> {
        let ptqrtoken = (hash33(&session.qrsig, 0) & 0x7fff_ffff).to_string();
        let params = [
            ("u1", PT_U1.to_string()),
            ("ptqrtoken", ptqrtoken),
            ("ptredirect", "0".into()),
            ("h", "1".into()),
            ("t", "1".into()),
            ("g", "1".into()),
            ("from_ui", "1".into()),
            ("ptlang", "2052".into()),
            ("action", format!("0-0-{}", now_millis())),
            ("js_ver", "23111510".into()),
            ("js_type", "1".into()),
            ("login_sig", String::new()),
            ("pt_uistyle", "40".into()),
            ("aid", PT_APPID.into()),
            ("daid", PT_DAID.into()),
            ("pt_3rd_aid", PT_AID.into()),
        ];

        let text = self
            .get_text(
                &self.config.qr_poll_url,
                &params,
                "https://xui.ptlogin2.qq.com/",
                &mut session.jar,
            )
            .await?;
        let callback = parse_ptui(&text)
            .ok_or_else(|| PlatformError::bad_response(ID, "二维码轮询响应无法解析"))?;

        match callback.code.as_str() {
            "66" => Ok(LoginState::Waiting),
            "67" => Ok(LoginState::Scanned),
            "65" | "68" => Ok(LoginState::Expired),
            "0" => {
                if callback.url.trim().is_empty() {
                    return Err(PlatformError::bad_response(
                        ID,
                        "登录成功但缺少 check_sig 地址",
                    ));
                }
                let auth = self.complete(session, &callback.url).await?;
                Ok(LoginState::Confirmed {
                    auth,
                    nickname: callback.nickname,
                })
            }
            _ => Err(PlatformError::bad_response(
                ID,
                format!(
                    "二维码轮询返回未知状态 {}: {}",
                    callback.code, callback.message
                ),
            )),
        }
    }

    /// 把登录成功后的 Cookie 写入会话文件。
    pub fn save_session(&self, auth: &QqAuth) -> Result<Option<PathBuf>, PlatformError> {
        let Some(path) = &self.config.cookie_file else {
            return Ok(None);
        };
        let Some(header) = auth.cookie_header() else {
            return Err(PlatformError::bad_response(ID, "没有可保存的 Cookie"));
        };
        let mut jar = CookieJar::default();
        jar.merge_header(&header);
        jar.save(path)
            .map_err(|error| PlatformError::network(ID, format!("Cookie 保存失败: {error}")))?;
        Ok(Some(path.clone()))
    }

    /// 导入浏览器 Cookie / 会话文件中的请求头，并做本地字段校验。
    ///
    /// 网络登录态由调用方用返回的 `QqAuth` 构造平台后调用 `status()` 验证。
    pub fn import_cookie(&self, cookie: &str) -> Result<QqAuth, PlatformError> {
        let auth = QqAuth::from_cookie(cookie);
        if !auth.is_logged_in() {
            return Err(PlatformError::config(
                ID,
                "Cookie 缺少 uin / qm_keyst / skey，无法构成 QQ 音乐登录态",
            ));
        }
        Ok(auth)
    }

    /// 删除已保存的 QQ 会话文件。返回删除的路径；文件不存在时返回 `None`。
    pub fn clear_session(&self) -> Result<Option<PathBuf>, PlatformError> {
        let Some(path) = &self.config.cookie_file else {
            return Ok(None);
        };
        match fs::remove_file(path) {
            Ok(()) => Ok(Some(path.clone())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(PlatformError::network(
                ID,
                format!("删除 QQ 会话文件失败: {error}"),
            )),
        }
    }

    async fn complete(
        &self,
        session: &mut QqLoginSession,
        check_sig_url: &str,
    ) -> Result<QqAuth, PlatformError> {
        let check_uin = query_uin(check_sig_url);

        // 1) 跟随 check_sig 跳转链，收集 p_skey / skey。
        let mut current = check_sig_url.to_string();
        for _ in 0..6 {
            let response = self
                .send_get(&current, "https://xui.ptlogin2.qq.com/", &mut session.jar)
                .await?;
            let status = response.status();
            let location = header_value(&response, "location");
            capture_cookies(response.headers(), &mut session.jar);
            drop(response);

            if has_login_key(&session.jar) {
                break;
            }
            if !status.is_redirection() {
                break;
            }
            let Some(location) = location else { break };
            current = resolve_location(&current, &location);
        }

        let p_skey = session
            .jar
            .get("p_skey")
            .or_else(|| session.jar.get("skey"))
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| PlatformError::bad_response(ID, "check_sig 未下发 p_skey / skey"))?
            .to_string();

        // 2) graph.qq.com authorize 换 code。
        let g_tk = (hash33(&p_skey, 5381) & 0x7fff_ffff).to_string();
        let form = [
            ("response_type", "code"),
            ("client_id", PT_AID),
            ("redirect_uri", AUTHORIZE_REDIRECT),
            ("scope", "get_user_info,get_app_friends"),
            ("state", "state"),
            ("switch", ""),
            ("from_ptlogin", "1"),
            ("src", "1"),
            ("update_auth", "1"),
            ("openapi", "1010_1030"),
            ("g_tk", g_tk.as_str()),
            ("auth_time", ""),
            ("ui", "DFEC5395-9E69-4D3E-96A6-300BB770874D"),
        ];
        let auth_time = now_millis().to_string();
        let form: Vec<(&str, String)> = form
            .into_iter()
            .map(|(key, value)| {
                let value = if key == "auth_time" {
                    auth_time.clone()
                } else {
                    value.to_string()
                };
                (key, value)
            })
            .collect();

        let response = self
            .http
            .post(&self.config.authorize_url)
            .header(REFERER, "https://graph.qq.com/")
            .header(ORIGIN, "https://graph.qq.com")
            .header(USER_AGENT, &self.config.user_agent)
            .header(COOKIE, cookie_header(&session.jar))
            .form(&form)
            .send()
            .await
            .map_err(|error| request_error("授权请求失败", &error))?;
        capture_cookies(response.headers(), &mut session.jar);
        let mut status = response.status();
        let mut location = header_value(&response, "location");
        let mut body = response
            .text()
            .await
            .map_err(|error| request_error("授权响应读取失败", &error))?;
        ensure_success_or_redirect(status, "授权请求")?;

        // 有些跳转把 code 放在响应体内，或者需要再跟几跳。
        for _ in 0..4 {
            if let Some(code) = extract_code(&location, &body) {
                return self
                    .finish_login(session, &code, check_uin.as_deref())
                    .await;
            }
            if !status.is_redirection() || location.is_none() {
                break;
            }
            let next = resolve_location(&self.config.authorize_url, location.as_deref().unwrap());
            let response = self
                .send_get(&next, "https://graph.qq.com/", &mut session.jar)
                .await?;
            status = response.status();
            location = header_value(&response, "location");
            capture_cookies(response.headers(), &mut session.jar);
            body = response
                .text()
                .await
                .map_err(|error| request_error("授权跳转响应读取失败", &error))?;
        }

        Err(PlatformError::bad_response(ID, "授权跳转未返回 code"))
    }

    async fn finish_login(
        &self,
        session: &mut QqLoginSession,
        code: &str,
        check_uin: Option<&str>,
    ) -> Result<QqAuth, PlatformError> {
        let body = json!({
            "comm": { "g_tk": 5381, "platform": "yqq", "ct": 24, "cv": 0 },
            "req": {
                "module": "QQConnectLogin.LoginServer",
                "method": "QQLogin",
                "param": { "code": code }
            }
        })
        .to_string();

        let response = self
            .http
            .post(&self.config.musicu_url)
            .header(REFERER, "https://y.qq.com/")
            .header(ORIGIN, "https://y.qq.com")
            .header(USER_AGENT, &self.config.user_agent)
            .header(COOKIE, cookie_header(&session.jar))
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .map_err(|error| request_error("QQLogin 请求失败", &error))?;
        capture_cookies(response.headers(), &mut session.jar);
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|error| request_error("QQLogin 响应读取失败", &error))?;
        ensure_success(status, "QQLogin")?;

        if let Ok(value) = serde_json::from_str::<Value>(&text) {
            if let Some(code) = value
                .get("req")
                .and_then(|req| req.get("code"))
                .and_then(Value::as_i64)
            {
                if code != 0 {
                    return Err(PlatformError::bad_response(
                        ID,
                        format!("QQLogin 返回 code={code}"),
                    ));
                }
            }
            if let Some(data) = value.get("req").and_then(|req| req.get("data")) {
                if let Some(key) = data
                    .get("musickey")
                    .or_else(|| data.get("qqmusic_key"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    session.jar.insert("qm_keyst", key);
                    session.jar.insert("qqmusic_key", key);
                }
                if let Some(uin) = data
                    .get("musicid")
                    .or_else(|| data.get("uin"))
                    .and_then(|value| value.as_i64().map(|v| v.to_string()))
                    .filter(|value| !value.is_empty())
                {
                    if session.jar.get("uin").is_none() {
                        session.jar.insert("uin", format!("o{uin}"));
                    }
                }
            }
        }

        if let Some(uin) = check_uin {
            session.jar.insert("uin", format!("o{uin}"));
            if session.jar.get("qqmusic_uin").is_none() {
                session.jar.insert("qqmusic_uin", format!("o{uin}"));
            }
        }

        if !session.jar.is_logged_in() {
            return Err(PlatformError::bad_response(ID, "登录成功但未拿到 qm_keyst"));
        }
        let header = cookie_header(&session.jar);
        let auth = QqAuth::from_cookie(&header);
        if auth.authst().is_none() {
            return Err(PlatformError::bad_response(
                ID,
                "登录成功但 Cookie 缺少音乐票据",
            ));
        }
        Ok(auth)
    }

    async fn get_text(
        &self,
        url: &str,
        params: &[(&str, String)],
        referer: &str,
        jar: &mut CookieJar,
    ) -> Result<String, PlatformError> {
        let response = self
            .http
            .get(url)
            .query(params)
            .header(REFERER, referer)
            .header(USER_AGENT, &self.config.user_agent)
            .header(COOKIE, cookie_header(jar))
            .send()
            .await
            .map_err(|error| request_error("登录请求失败", &error))?;
        capture_cookies(response.headers(), jar);
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|error| request_error("登录响应读取失败", &error))?;
        ensure_success(status, "登录请求")?;
        Ok(text)
    }

    async fn send_get(
        &self,
        url: &str,
        referer: &str,
        jar: &mut CookieJar,
    ) -> Result<Response, PlatformError> {
        self.http
            .get(url)
            .header(REFERER, referer)
            .header(USER_AGENT, &self.config.user_agent)
            .header(COOKIE, cookie_header(jar))
            .send()
            .await
            .map_err(|error| request_error("登录跳转失败", &error))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct PtuiCallback {
    pub code: String,
    pub url: String,
    pub message: String,
    pub nickname: String,
}

/// 解析 `ptuiCB('0','0','url','0','msg', 'nick')`。
pub fn parse_ptui(text: &str) -> Option<PtuiCallback> {
    let body = text.trim().strip_prefix("ptuiCB(")?.strip_suffix(')')?;
    let mut args = Vec::new();
    let mut chars = body.chars();
    while let Some(ch) = chars.next() {
        if ch != '\'' {
            continue;
        }
        let mut value = String::new();
        for ch in chars.by_ref() {
            if ch == '\'' {
                break;
            }
            value.push(ch);
        }
        args.push(value);
    }
    if args.len() < 6 {
        return None;
    }
    Some(PtuiCallback {
        code: args[0].clone(),
        url: args[2].clone(),
        message: args[4].clone(),
        nickname: args[5].clone(),
    })
}

/// 从微信授权页解析 `uuid=...` 或 `/connect/qrcode/<uuid>`。
pub fn parse_wechat_uuid(html: &str) -> Option<String> {
    for marker in ["uuid=", "uuid=\"", "uuid='"] {
        let mut rest = html;
        while let Some(index) = rest.find(marker) {
            let start = index + marker.len();
            let value = rest[start..].trim_start_matches(['"', '\'', ' ']);
            let end = value
                .find(|ch: char| matches!(ch, '"' | '\'' | '&' | '?' | '#' | '<' | '>' | ' '))
                .unwrap_or(value.len());
            let candidate = value[..end].trim();
            if !candidate.is_empty()
                && candidate
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
            {
                return Some(candidate.to_string());
            }
            rest = &rest[start..];
        }
    }

    if let Some(index) = html.find("/connect/qrcode/") {
        let start = index + "/connect/qrcode/".len();
        let value = &html[start..];
        let end = value
            .find(|ch: char| !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.')))
            .unwrap_or(value.len());
        let candidate = value[..end].trim();
        if !candidate.is_empty() {
            return Some(candidate.to_string());
        }
    }
    None
}

/// 解析 `window.wx_errcode=408;window.wx_code='...'`。
pub fn parse_wechat_poll(text: &str) -> Option<(i64, Option<String>)> {
    let code_start = text
        .find("wx_errcode=")
        .or_else(|| text.find("wx_errcode:"))?;
    let value = &text[code_start + "wx_errcode=".len()..];
    let number: String = value
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let code = number.parse::<i64>().ok()?;

    let wx_code = text
        .find("wx_code=")
        .or_else(|| text.find("wx_code:"))
        .and_then(|index| {
            let value = &text[index + "wx_code=".len()..];
            let value = value.trim_start();
            let value = value
                .strip_prefix('\'')
                .or_else(|| value.strip_prefix('"'))
                .unwrap_or(value);
            let end = value
                .find(|ch: char| matches!(ch, '\'' | '"' | ';' | '\n' | '\r'))
                .unwrap_or(value.len());
            let candidate = value[..end].trim();
            (!candidate.is_empty()).then(|| candidate.to_string())
        });
    Some((code, wx_code))
}

fn find_scalar(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| find_key_scalar(value, key))
}

/// 按字段名的优先级递归查找；不能依赖 JSON map 的遍历顺序。
fn find_key_scalar(value: &Value, key: &str) -> Option<String> {
    match value {
        Value::Object(map) => {
            if let Some(child) = map.get(key) {
                if let Some(text) = scalar_string(child) {
                    return Some(text);
                }
            }
            map.values().find_map(|child| find_key_scalar(child, key))
        }
        Value::Array(items) => items.iter().find_map(|item| find_key_scalar(item, key)),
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

fn request_error(message: &str, error: &reqwest::Error) -> PlatformError {
    PlatformError::network(ID, format!("{message}: {error}"))
}

fn ensure_success(status: StatusCode, action: &str) -> Result<(), PlatformError> {
    if status.is_success() {
        Ok(())
    } else {
        Err(PlatformError::network(
            ID,
            format!("{action}返回 HTTP {}", status.as_u16()),
        ))
    }
}

fn ensure_success_or_redirect(status: StatusCode, action: &str) -> Result<(), PlatformError> {
    if status.is_success() || status.is_redirection() {
        Ok(())
    } else {
        Err(PlatformError::network(
            ID,
            format!("{action}返回 HTTP {}", status.as_u16()),
        ))
    }
}

fn capture_cookies(headers: &HeaderMap, jar: &mut CookieJar) {
    for value in headers.get_all(SET_COOKIE) {
        if let Ok(text) = value.to_str() {
            jar.merge_set_cookie(text);
        }
    }
}

fn cookie_header(jar: &CookieJar) -> String {
    jar.header().unwrap_or_default()
}

fn has_login_key(jar: &CookieJar) -> bool {
    ["p_skey", "skey"]
        .iter()
        .any(|name| jar.get(name).is_some_and(|value| !value.trim().is_empty()))
}

fn header_value(response: &Response, name: &str) -> Option<String> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}

fn now_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

fn extract_code(location: &Option<String>, body: &str) -> Option<String> {
    if let Some(location) = location {
        if let Some(code) = query_value(location, "code") {
            return Some(code);
        }
    }
    let marker = "code=";
    let start = body.find(marker)? + marker.len();
    let rest = &body[start..];
    let end = rest
        .find(|ch: char| matches!(ch, '&' | '"' | '\'' | ' ' | '<' | '\n' | '\r'))
        .unwrap_or(rest.len());
    let code = rest[..end].trim();
    (!code.is_empty()).then(|| code.to_string())
}

fn query_value(url: &str, name: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    for pair in query.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        if key == name {
            return Some(value.trim_matches('"').trim_matches('\'').to_string());
        }
    }
    None
}

fn query_uin(url: &str) -> Option<String> {
    let raw = query_value(url, "uin")?;
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    (!digits.is_empty()).then_some(digits)
}

fn resolve_location(base: &str, location: &str) -> String {
    let location = location.trim();
    if location.starts_with("http://") || location.starts_with("https://") {
        return location.to_string();
    }
    if let Some(rest) = location.strip_prefix("//") {
        return format!("https://{rest}");
    }
    let origin = origin_of(base);
    if location.starts_with('/') {
        return format!("{origin}{location}");
    }
    let dir = base.rsplit_once('/').map(|(dir, _)| dir).unwrap_or(base);
    format!("{dir}/{location}")
}

fn origin_of(url: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap_or(("https", url));
    let host = rest.split('/').next().unwrap_or(rest);
    format!("{scheme}://{host}")
}

fn env_non_empty(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use wiremock::matchers::{body_partial_json, method, path};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    #[test]
    fn parses_ptui_callback() {
        let text = "ptuiCB('66','0','','0','二维码未失效。', '')";
        let parsed = parse_ptui(text).expect("应可解析");
        assert_eq!(parsed.code, "66");
        assert_eq!(parsed.message, "二维码未失效。");

        let text = "ptuiCB('0','0','https://ptlogin2.y.qq.com/check_sig?uin=o123456&ptsigx=abc','0','登录成功！', '小明')";
        let parsed = parse_ptui(text).expect("应可解析");
        assert_eq!(parsed.code, "0");
        assert_eq!(
            parsed.url,
            "https://ptlogin2.y.qq.com/check_sig?uin=o123456&ptsigx=abc"
        );
        assert_eq!(parsed.nickname, "小明");
    }

    #[test]
    fn extracts_code_from_location_or_body() {
        assert_eq!(
            extract_code(&Some("https://y.qq.com/x?code=ABC123&state=1".into()), ""),
            Some("ABC123".into())
        );
        assert_eq!(
            extract_code(&None, "top.location.href='x?code=BODY1&a=2';"),
            Some("BODY1".into())
        );
        assert_eq!(extract_code(&None, "no code here"), None);
    }

    #[test]
    fn resolves_relative_locations() {
        assert_eq!(
            resolve_location("https://a.qq.com/x/y?z=1", "/next"),
            "https://a.qq.com/next"
        );
        assert_eq!(
            resolve_location("https://a.qq.com/x/y", "//b.qq.com/z"),
            "https://b.qq.com/z"
        );
        assert_eq!(
            resolve_location("https://a.qq.com/x/y", "next?code=1"),
            "https://a.qq.com/x/next?code=1"
        );
    }

    #[test]
    fn extracts_uin_from_check_sig_url() {
        assert_eq!(
            query_uin("https://ptlogin2.y.qq.com/check_sig?uin=o123456&ptsigx=abc"),
            Some("123456".into())
        );
        assert_eq!(query_uin("https://x/check_sig"), None);
    }

    #[test]
    fn imports_cookie_only_when_login_fields_are_present() {
        let client = QqLoginClient::new(QqLoginConfig::offline("https://example.invalid"))
            .expect("登录客户端应可初始化");
        assert!(client.import_cookie("uin=123").is_err());
        let auth = client
            .import_cookie("uin=123; qm_keyst=fake-key; skey=fake-skey")
            .expect("完整 Cookie 应可导入");
        assert!(auth.is_logged_in());
    }

    #[test]
    fn saves_and_clears_session_file() {
        let unique = format!(
            "music-player-qq-login-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("系统时间应有效")
                .as_nanos()
        );
        let path = std::env::temp_dir().join(unique);
        let config = QqLoginConfig {
            cookie_file: Some(path.clone()),
            ..QqLoginConfig::offline("https://example.invalid")
        };
        let client = QqLoginClient::new(config).expect("登录客户端应可初始化");
        let auth = client
            .import_cookie("uin=123; qm_keyst=fake-key")
            .expect("Cookie 应可导入");

        assert_eq!(
            client.save_session(&auth).expect("会话应可保存"),
            Some(path.clone())
        );
        assert!(path.exists());
        assert_eq!(
            client.clear_session().expect("会话应可删除"),
            Some(path.clone())
        );
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn wechat_qr_start_poll_and_exchange_keeps_refresh_material() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/wechat/qrconnect"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string("<script>var uuid=\"wxuuid123\";</script>"),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/wechat/qrcode/wxuuid123"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![1, 2, 3, 4]))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/wechat/l/qrconnect"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string("window.wx_errcode=405;window.wx_code='wx-code-1';"),
            )
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/musicu.fcg"))
            .and(body_partial_json(json!({
                "req": {
                    "module": "music.login.LoginServer",
                    "method": "Login",
                    "param": { "code": "wx-code-1", "strAppid": WECHAT_APPID }
                }
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "code": 0,
                "req": {
                    "code": 0,
                    "data": {
                        "musickey": "W_X_new_key",
                        "str_musicid": "o9876543210",
                        "musicid": 0,
                        "openid": "openid-2",
                        "refresh_token": "refresh-2",
                        "refresh_key": "refresh-key-2",
                        "nick": "微信用户"
                    }
                }
            })))
            .mount(&server)
            .await;
        let client =
            QqLoginClient::new(QqLoginConfig::offline(server.uri())).expect("登录客户端应可初始化");

        let session = client.start_wechat().await.expect("应获取微信二维码");
        assert_eq!(session.uuid, "wxuuid123");
        assert_eq!(session.image_bytes, vec![1, 2, 3, 4]);
        let state = client.poll_wechat(&session).await.expect("应确认微信扫码");
        let WechatLoginState::Confirmed { code } = state else {
            panic!("微信扫码应返回确认状态");
        };
        assert_eq!(code, "wx-code-1");

        let (auth, nickname) = client
            .exchange_wechat_code(&code)
            .await
            .expect("微信 code 应可换取登录态");
        assert_eq!(nickname, "微信用户");
        assert_eq!(auth.uin().as_deref(), Some("9876543210"));
        assert_eq!(auth.authst().as_deref(), Some("W_X_new_key"));
        assert_eq!(auth.login_type().as_deref(), Some("1"));
        assert_eq!(auth.refresh_token().as_deref(), Some("refresh-2"));
        assert_eq!(auth.refresh_key().as_deref(), Some("refresh-key-2"));
        assert_eq!(auth.openid().as_deref(), Some("openid-2"));
    }

    #[tokio::test]
    async fn wechat_poll_maps_all_status_codes() {
        let server = MockServer::start().await;
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        Mock::given(method("GET"))
            .and(path("/wechat/l/qrconnect"))
            .respond_with(move |_: &Request| {
                let index = counter.fetch_add(1, Ordering::SeqCst);
                let body = match index {
                    0 => "window.wx_errcode=408;window.wx_code='';".to_string(),
                    1 => "window.wx_errcode=404;window.wx_code='';".to_string(),
                    2 => "window.wx_errcode=405;window.wx_code='ok';".to_string(),
                    3 => "window.wx_errcode=402;window.wx_code='';".to_string(),
                    _ => "window.wx_errcode=403;window.wx_code='';".to_string(),
                };
                ResponseTemplate::new(200).set_body_string(body)
            })
            .mount(&server)
            .await;
        let client =
            QqLoginClient::new(QqLoginConfig::offline(server.uri())).expect("登录客户端应可初始化");
        let session = WechatLoginSession {
            uuid: "wxuuid123".into(),
            image_bytes: Vec::new(),
        };

        assert!(matches!(
            client.poll_wechat(&session).await.expect("应等待扫码"),
            WechatLoginState::Waiting
        ));
        assert!(matches!(
            client.poll_wechat(&session).await.expect("应已扫码"),
            WechatLoginState::Scanned
        ));
        assert!(matches!(
            client.poll_wechat(&session).await.expect("应已确认"),
            WechatLoginState::Confirmed { .. }
        ));
        assert!(matches!(
            client.poll_wechat(&session).await.expect("应已过期"),
            WechatLoginState::Expired
        ));
        assert!(matches!(
            client.poll_wechat(&session).await.expect("应已取消"),
            WechatLoginState::Refused
        ));
    }
}
