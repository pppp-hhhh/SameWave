//! 从公开社区源码同步酷狗签名材料。
//!
//! 只在用户显式执行 `music kugou-salt sync`，或 `music login kugou`
//! 缺少登录材料且 `KUGOU_SALT_AUTO` 未关闭时联网。普通搜索、播放与
//! TUI 启动不会触发下载，酷狗公开接口可直接使用。解析结果只写入
//! macOS Keychain，不写仓库、不写日志；错误信息也不包含材料值。

use super::config::{gateway_sign_salt, login_sign_salt, url_key_sign_salt, ConfigError};
use super::keychain::{self, Item};
use std::env;
use std::fmt;
use std::time::Duration;

/// 默认来源固定到社区仓库的一个版本，避免跟随可变分支。
///
/// 可用 `KUGOU_SALT_SOURCE_URL` 或 `--source` 覆盖。
pub const DEFAULT_SOURCE_URL: &str =
    "https://raw.githubusercontent.com/MakcRe/KuGouMusicApi/v1.6.3/util/helper.js";

const MAX_SOURCE_BYTES: usize = 512 * 1024;

/// 一次同步得到的三项签名材料。
#[derive(Clone, PartialEq, Eq)]
pub struct SaltBundle {
    pub login: String,
    pub sign: String,
    pub url_key: String,
}

impl fmt::Debug for SaltBundle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SaltBundle")
            .field("login", &"<redacted>")
            .field("sign", &"<redacted>")
            .field("url_key", &"<redacted>")
            .finish()
    }
}

/// 当前三项材料是否已配置（环境变量或 Keychain）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaltStatus {
    pub login: bool,
    pub sign: bool,
    pub url_key: bool,
}

impl SaltStatus {
    pub fn all(self) -> bool {
        self.login && self.gateway()
    }

    pub fn gateway(self) -> bool {
        self.sign && self.url_key
    }
}

/// 自动同步需要满足的条件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// 只需要扫码登录材料。
    Login,
    /// 只需要社区网关搜索/取流材料。
    Gateway,
    /// 三项都需要。
    All,
}

/// 同步结果。`source` 是实际使用的来源 URL，不包含材料值。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncReport {
    pub source: String,
    pub stored: usize,
    pub skipped: bool,
}

/// 读取三项材料是否已配置。
pub fn salt_status() -> Result<SaltStatus, ConfigError> {
    Ok(SaltStatus {
        login: login_sign_salt()?.is_some(),
        sign: gateway_sign_salt()?.is_some(),
        url_key: url_key_sign_salt()?.is_some(),
    })
}

/// 自动同步；材料已齐全、用户关闭自动同步或非 macOS 时返回 `None`。
pub async fn auto_sync_kugou_salts(need: Need) -> Result<Option<SyncReport>, ConfigError> {
    let status = salt_status()?;
    let missing = match need {
        Need::Login => !status.login,
        Need::Gateway => !status.gateway(),
        Need::All => !status.all(),
    };
    if !missing || !auto_enabled() || !cfg!(target_os = "macos") {
        return Ok(None);
    }
    sync_kugou_salts(None, false).await.map(Some)
}

/// 从来源获取三项材料并写入 Keychain。
pub async fn sync_kugou_salts(
    source: Option<&str>,
    force: bool,
) -> Result<SyncReport, ConfigError> {
    let source = source_url(source);
    if !cfg!(target_os = "macos") {
        return Err(ConfigError::KeychainUnsupported);
    }
    if !force && salt_status()?.all() {
        return Ok(SyncReport {
            source,
            stored: 0,
            skipped: true,
        });
    }

    let bundle = fetch(&source).await?;
    for (item, value) in [
        (Item::Login, &bundle.login),
        (Item::Sign, &bundle.sign),
        (Item::UrlKey, &bundle.url_key),
    ] {
        keychain::store_value(item, value)?;
    }

    Ok(SyncReport {
        source,
        stored: 3,
        skipped: false,
    })
}

/// 从指定来源下载并解析。
pub async fn fetch(source_url: &str) -> Result<SaltBundle, ConfigError> {
    let bytes = match download_http(source_url).await {
        Ok(bytes) => bytes,
        Err(primary) => download_curl(source_url).await.map_err(|fallback| {
            ConfigError::SaltSync(format!("{primary}; curl 备用下载失败: {fallback}"))
        })?,
    };
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| ConfigError::SaltSync("来源不是 UTF-8 文本".into()))?;
    parse(text)
}

async fn download_http(source_url: &str) -> Result<Vec<u8>, ConfigError> {
    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .connect_timeout(Duration::from_secs(5))
        .user_agent(concat!(
            "music-player/",
            env!("CARGO_PKG_VERSION"),
            " salt-sync"
        ));
    if let Some(proxy) = proxy_url() {
        let proxy = if proxy.contains("://") {
            proxy
        } else {
            format!("http://{proxy}")
        };
        builder = builder.proxy(
            reqwest::Proxy::all(&proxy)
                .map_err(|error| ConfigError::SaltSync(format!("代理地址无效: {error}")))?,
        );
    }
    let client = builder
        .build()
        .map_err(|error| ConfigError::SaltSync(format!("HTTP 客户端初始化失败: {error}")))?;

    let response =
        client.get(source_url).send().await.map_err(|error| {
            ConfigError::SaltSync(format!("下载来源失败: {}", describe(&error)))
        })?;
    if !response.status().is_success() {
        return Err(ConfigError::SaltSync(format!(
            "来源返回 HTTP {}",
            response.status().as_u16()
        )));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_SOURCE_BYTES as u64)
    {
        return Err(ConfigError::SaltSync("来源文件过大".into()));
    }

    let bytes = response
        .bytes()
        .await
        .map_err(|error| ConfigError::SaltSync(format!("读取来源失败: {}", describe(&error))))?;
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err(ConfigError::SaltSync("来源文件过大".into()));
    }
    Ok(bytes.to_vec())
}

/// 备用下载：`curl` 会复用系统代理与 `~/.curlrc`，覆盖部分网络环境。
async fn download_curl(source_url: &str) -> Result<Vec<u8>, String> {
    let url = source_url.to_string();
    tokio::task::spawn_blocking(move || {
        let output = std::process::Command::new("curl")
            .args(["-fsSL", "--max-time", "10", &url])
            .output()
            .map_err(|error| format!("无法执行 curl: {error}"))?;
        if !output.status.success() {
            return Err(format!(
                "curl 退出码 {}",
                output
                    .status
                    .code()
                    .map_or_else(|| "未知".to_string(), |code| code.to_string())
            ));
        }
        if output.stdout.len() > MAX_SOURCE_BYTES {
            return Err("来源文件过大".into());
        }
        Ok(output.stdout)
    })
    .await
    .map_err(|error| format!("curl 任务失败: {error}"))?
}

/// 从社区 `helper.js` 文本中解析三项标准版材料。
pub fn parse(source: &str) -> Result<SaltBundle, ConfigError> {
    Ok(SaltBundle {
        login: extract_direct(source, "signatureWebParams")?,
        sign: extract_standard(source, "signatureAndroidParams")?,
        url_key: extract_standard(source, "signKey")?,
    })
}

fn source_url(explicit: Option<&str>) -> String {
    explicit
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| {
            env::var("KUGOU_SALT_SOURCE_URL")
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
        })
        .unwrap_or_else(|| DEFAULT_SOURCE_URL.to_string())
}

fn auto_enabled() -> bool {
    match env::var("KUGOU_SALT_AUTO") {
        Ok(value) => !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "no" | "off"
        ),
        Err(_) => true,
    }
}

fn proxy_url() -> Option<String> {
    [
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
    ]
    .iter()
    .find_map(|name| {
        env::var(name)
            .ok()
            .map(|value| value.trim().trim_matches(['"', '\'']).trim().to_string())
            .filter(|value| !value.is_empty())
    })
}

fn extract_direct(source: &str, name: &str) -> Result<String, ConfigError> {
    let window = function_window(source, name)?;
    let rest = assignment_rest(window, name)?;
    read_quoted(rest, name)
}

fn extract_standard(source: &str, name: &str) -> Result<String, ConfigError> {
    let window = function_window(source, name)?;
    let rest = assignment_rest(window, name)?;
    let question = rest
        .find('?')
        .ok_or_else(|| ConfigError::SaltSync(format!("{name} 中找不到标准版分支")))?;
    let after_question = &rest[question + 1..];
    let colon = after_question
        .find(':')
        .ok_or_else(|| ConfigError::SaltSync(format!("{name} 中找不到标准版分支")))?;
    read_quoted(&after_question[colon + 1..], name)
}

fn function_window<'a>(source: &'a str, name: &str) -> Result<&'a str, ConfigError> {
    let const_marker = format!("const {name}");
    let function_marker = format!("function {name}");
    let start = [const_marker, function_marker]
        .iter()
        .filter_map(|marker| source.find(marker))
        .min()
        .ok_or_else(|| ConfigError::SaltSync(format!("来源中找不到 {name} 定义")))?;
    let end = (start + 2000).min(source.len());
    Ok(&source[start..end])
}

fn assignment_rest<'a>(window: &'a str, name: &str) -> Result<&'a str, ConfigError> {
    let index = window
        .find("const str")
        .ok_or_else(|| ConfigError::SaltSync(format!("{name} 中找不到盐值赋值")))?;
    let rest = &window[index + "const str".len()..];
    let eq = rest
        .find('=')
        .ok_or_else(|| ConfigError::SaltSync(format!("{name} 中找不到盐值赋值")))?;
    Ok(&rest[eq + 1..])
}

fn read_quoted(input: &str, name: &str) -> Result<String, ConfigError> {
    let input = input.trim_start();
    let quote = input
        .chars()
        .next()
        .filter(|ch| matches!(ch, '\'' | '"' | '`'))
        .ok_or_else(|| ConfigError::SaltSync(format!("{name} 的标准版盐值不是字符串")))?;
    let rest = &input[quote.len_utf8()..];
    let end = rest
        .find(quote)
        .ok_or_else(|| ConfigError::SaltSync(format!("{name} 的标准版盐值字符串未闭合")))?;
    let salt = &rest[..end];
    validate_salt(salt, name)?;
    Ok(salt.to_string())
}

fn validate_salt(salt: &str, name: &str) -> Result<(), ConfigError> {
    if (16..=64).contains(&salt.len()) && salt.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        Ok(())
    } else {
        Err(ConfigError::SaltSync(format!("{name} 的签名材料格式异常")))
    }
}

fn describe(error: &reqwest::Error) -> String {
    let mut parts = vec![error.to_string()];
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        parts.push(cause.to_string());
        source = cause.source();
    }
    parts.join(": ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn source(lite: &str, standard: &str) -> String {
        format!(
            r#"
const signatureWebParams = (params, data) => {{
  const str = 'webSalt1234567890';
  return str;
}};

const signatureAndroidParams = (params, data) => {{
  const isLite = process.env.platform === 'lite';
  const str = isLite ? '{lite}' : `{standard}`;
  return str;
}};

const signKey = (hash, mid, userid, appid) => {{
  const isLite = process.env.platform === 'lite';
  const str = isLite ? '{lite}' : '{standard}';
  return str;
}};
"#
        )
    }

    #[test]
    fn parses_standard_branches() {
        let parsed =
            parse(&source("liteSalt1234567890", "standardSalt1234567890")).expect("应能解析");
        assert_eq!(parsed.login, "webSalt1234567890");
        assert_eq!(parsed.sign, "standardSalt1234567890");
        assert_eq!(parsed.url_key, "standardSalt1234567890");
        assert!(!format!("{parsed:?}").contains("standardSalt"));
    }

    #[test]
    fn rejects_missing_function() {
        let error = parse("const something = 1;").expect_err("应失败");
        assert!(error.to_string().contains("signatureWebParams"));
    }

    #[test]
    fn rejects_invalid_salt() {
        let error = parse(&source("liteSalt1234567890", "not-a-valid-salt")).expect_err("应失败");
        assert!(error.to_string().contains("格式异常"));
    }

    #[test]
    fn debug_redacts_salts() {
        let parsed =
            parse(&source("liteSalt1234567890", "standardSalt1234567890")).expect("应能解析");
        let debug = format!("{parsed:?}");
        assert!(!debug.contains("webSalt"));
        assert!(!debug.contains("standardSalt"));
    }

    #[tokio::test]
    async fn fetch_parses_remote_source() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(source("liteSalt1234567890", "standardSalt1234567890")),
            )
            .mount(&server)
            .await;

        let parsed = fetch(&server.uri()).await.expect("应能下载并解析");
        assert_eq!(parsed.login, "webSalt1234567890");
        assert_eq!(parsed.sign, "standardSalt1234567890");
    }
}
