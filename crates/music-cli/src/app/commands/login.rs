//! 三平台登录、会话导入/刷新/登出与二维码落地。

use super::super::parse_platform;
use crate::browser_cookie::{self, BrowserCookieSource, BrowserKind};
use crate::render;
use anyhow::{anyhow, Result};
use music_core::{LoginMethod, LoginMethodKind, PlatformId, PlatformStatus};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

/// `music login` 的输入选项。
#[derive(Debug, Default)]
pub struct LoginOptions {
    pub method: Option<String>,
    pub phone: Option<String>,
    pub country_code: String,
    pub email: Option<String>,
    pub captcha: Option<String>,
    pub password_stdin: bool,
    pub reset_kugou_salt: bool,
    pub input_file: Option<PathBuf>,
    pub input_stdin: bool,
    pub browser: Option<String>,
    pub profile: Option<String>,
    pub clear_session: bool,
    pub list_methods: bool,
    pub send_code: bool,
    pub refresh: bool,
}

/// 登录入口：列出方式、导入会话、删除会话或进入二维码流程。
pub async fn cmd_login(platform: &str, options: LoginOptions) -> Result<()> {
    let id = parse_platform(platform)?;

    if options.list_methods {
        print_login_methods(id);
        return Ok(());
    }

    if options.clear_session {
        return clear_login_session(id);
    }

    if options.refresh {
        return refresh_platform(id).await;
    }

    let browser = options
        .browser
        .as_deref()
        .map(|value| {
            BrowserKind::parse(value).ok_or_else(|| {
                anyhow!(
                    "未知浏览器 `{value}`；可用: chrome|chromium|brave|arc|dia|edge|firefox|safari"
                )
            })
        })
        .transpose()?;

    if browser.is_some() || options.profile.is_some() {
        if !matches!(id, PlatformId::Netease | PlatformId::QQ) {
            return Err(anyhow!(
                "{} 的登录会话是 token JSON，不是浏览器 Cookie；请使用 `--input-file <路径>` 导入",
                id.display_name()
            ));
        }
        if let Some(method_id) = options.method.as_deref() {
            let method = resolve_login_method(id, Some(method_id))?;
            if method.kind != LoginMethodKind::ImportedCookie {
                return Err(anyhow!(
                    "{} 的登录方式 `{}` 不接受浏览器 Cookie；请使用 `--method {}`",
                    id.display_name(),
                    method.id,
                    import_method_id(id)
                ));
            }
        }
        return import_from_browser(id, browser, options.profile.as_deref()).await;
    }

    if options.input_file.is_some() || options.input_stdin {
        let method = options
            .method
            .as_deref()
            .map(|method| resolve_login_method(id, Some(method)))
            .transpose()?;
        if let Some(method) = method.filter(|method| method.kind != LoginMethodKind::ImportedCookie)
        {
            return Err(anyhow!(
                "{} 的登录方式 `{}` 不接受会话导入；请使用 `--method {}`",
                id.display_name(),
                method.id,
                import_method_id(id)
            ));
        }
        let payload = read_login_payload(&options)?;
        return import_login_payload(id, &payload).await;
    }

    let selected = resolve_login_method(id, options.method.as_deref())?;

    if selected.kind == LoginMethodKind::ImportedCookie {
        if matches!(id, PlatformId::Netease | PlatformId::QQ) {
            return import_from_browser(id, None, None).await;
        }
        return Err(anyhow!(
            "{} 的登录方式 `{}` 需要酷狗 token 会话 JSON；请追加 `--input-file <路径>` 或 `--input-stdin`",
            id.display_name(),
            selected.id
        ));
    }

    if id == PlatformId::Netease && selected.id == music_adapter::netease::auth::LOGIN_METHOD_WEB_QR
    {
        return cmd_login_netease().await;
    }
    if id == PlatformId::Netease
        && selected.id == music_adapter::netease::auth::LOGIN_METHOD_MOBILE_PASSWORD
    {
        return cmd_login_netease_mobile_password(&options).await;
    }
    if id == PlatformId::Netease
        && selected.id == music_adapter::netease::auth::LOGIN_METHOD_MOBILE_CAPTCHA
    {
        return cmd_login_netease_mobile_captcha(&options).await;
    }
    if id == PlatformId::Netease
        && selected.id == music_adapter::netease::auth::LOGIN_METHOD_EMAIL_PASSWORD
    {
        return cmd_login_netease_email_password(&options).await;
    }
    if id == PlatformId::Kugou && selected.id == music_adapter::kugou::auth::LOGIN_METHOD_APP_QR {
        return cmd_login_kugou(options.reset_kugou_salt).await;
    }
    if id == PlatformId::Kugou
        && selected.id == music_adapter::kugou::auth::LOGIN_METHOD_MOBILE_CAPTCHA
    {
        return cmd_login_kugou_mobile(&options).await;
    }
    if id == PlatformId::Kugou && selected.id == music_adapter::kugou::auth::LOGIN_METHOD_WECHAT_QR
    {
        return cmd_login_kugou_wechat().await;
    }
    if id == PlatformId::QQ && selected.id == music_adapter::qq::auth::LOGIN_METHOD_QQ_QR {
        return cmd_login_qq().await;
    }
    if id == PlatformId::QQ && selected.id == music_adapter::qq::auth::LOGIN_METHOD_WECHAT_QR {
        return cmd_login_qq_wechat().await;
    }

    Err(anyhow!(
        "{} 的登录方式 `{}` 已声明可用，但执行器尚未注册",
        id.display_name(),
        selected.id
    ))
}

fn print_login_methods(id: PlatformId) {
    render::header(&format!("{} 登录方式", id.display_name()));
    for method in login_methods_for(id) {
        println!(
            "  {:<16} {:<12} {:<6} {}",
            method.id,
            method.kind.label(),
            method.status.label(),
            method.label
        );
        render::note(&format!("  {}", method.note));
    }
    println!();
    render::note(&format!(
        "从浏览器导入: music login {} --method {}",
        id.as_str(),
        import_method_id(id)
    ));
    render::note(&format!(
        "兼容文件导入: music login {} --input-file <路径>  或  --input-stdin",
        id.as_str()
    ));
    render::note(&format!("删除本地会话: music logout {}", id.as_str()));
    render::note(&format!("刷新登录态: music refresh {}", id.as_str()));
    render::note("登出全部平台: music logout --all");
}

pub(crate) fn import_method_id(id: PlatformId) -> &'static str {
    match id {
        PlatformId::Netease => music_adapter::netease::auth::LOGIN_METHOD_WEB_COOKIE,
        PlatformId::Kugou => music_adapter::kugou::auth::LOGIN_METHOD_TOKEN_IMPORT,
        PlatformId::QQ => music_adapter::qq::auth::LOGIN_METHOD_COOKIE_IMPORT,
        PlatformId::Local => "local-file",
    }
}

fn read_login_payload(options: &LoginOptions) -> Result<String> {
    let payload = if let Some(path) = &options.input_file {
        if path == Path::new("-") {
            read_stdin()?
        } else {
            std::fs::read_to_string(path)
                .map_err(|error| anyhow!("读取登录文件 {} 失败: {error}", path.display()))?
        }
    } else {
        read_stdin()?
    };

    let payload = payload.trim().to_string();
    if payload.is_empty() {
        return Err(anyhow!("登录输入为空"));
    }
    Ok(payload)
}

fn read_stdin() -> Result<String> {
    use std::io::Read;

    let mut buffer = String::new();
    std::io::stdin()
        .read_to_string(&mut buffer)
        .map_err(|error| anyhow!("读取 stdin 失败: {error}"))?;
    Ok(buffer)
}

async fn import_login_payload(id: PlatformId, payload: &str) -> Result<()> {
    let report = crate::session::import_session(id, payload).await?;
    render_session_report(&report);
    Ok(())
}

async fn import_from_browser(
    id: PlatformId,
    browser: Option<BrowserKind>,
    profile: Option<&str>,
) -> Result<()> {
    let detected = browser_cookie::detect_sources();
    let candidates = browser_cookie::filter_sources(&detected, browser, profile);
    let source = choose_browser_source(id, &detected, &candidates, browser, profile)?;

    render::header(&format!("从浏览器导入{}登录态", id.display_name()));
    render::note(&format!("使用 {}", source.display_name()));
    render::note("Cookie 只在本机内存中读取并校验，不显示、不写日志。");

    let payload = browser_cookie::read_cookie_header(id, &source).await?;
    import_login_payload(id, &payload).await
}

fn choose_browser_source(
    platform: PlatformId,
    detected: &[BrowserCookieSource],
    candidates: &[&BrowserCookieSource],
    browser: Option<BrowserKind>,
    profile: Option<&str>,
) -> Result<BrowserCookieSource> {
    if detected.is_empty() {
        return Err(anyhow!(
            "没有检测到可读取的浏览器 Cookie 存储；请先在 Chrome / Firefox / Safari 等浏览器登录{}，或使用 `--input-file` 导入",
            platform.display_name()
        ));
    }
    if candidates.is_empty() {
        let filter = match (browser, profile) {
            (Some(browser), Some(profile)) => {
                format!(" {}（profile：{profile}）", browser.label())
            }
            (Some(browser), None) => format!(" {}", browser.label()),
            (None, Some(profile)) => format!(" profile `{profile}`"),
            (None, None) => String::new(),
        };
        return Err(anyhow!(
            "未检测到匹配{filter} 的浏览器 Cookie；已检测到: {}",
            detected
                .iter()
                .map(BrowserCookieSource::display_name)
                .collect::<Vec<_>>()
                .join("、")
        ));
    }
    if candidates.len() == 1 {
        return Ok((*candidates[0]).clone());
    }

    if !std::io::stdin().is_terminal() {
        return Err(anyhow!(
            "检测到多个浏览器 profile：{}；非交互环境请用 `--browser` 和 `--profile` 指定",
            candidates
                .iter()
                .map(|source| source.display_name())
                .collect::<Vec<_>>()
                .join("、")
        ));
    }

    println!();
    render::note(&format!(
        "检测到 {} 个浏览器 Cookie 来源：",
        candidates.len()
    ));
    for (index, source) in candidates.iter().enumerate() {
        println!("  {}. {}", index + 1, source.display_name());
    }
    render::note("Cookie 只在本机读取；不会输出 Cookie 值。");
    print!("选择要导入的浏览器 [1-{}]（默认 1）: ", candidates.len());
    use std::io::Write;
    std::io::stdout()
        .flush()
        .map_err(|error| anyhow!("刷新提示失败: {error}"))?;
    let mut input = String::new();
    std::io::stdin()
        .read_line(&mut input)
        .map_err(|error| anyhow!("读取浏览器选择失败: {error}"))?;
    let input = input.trim();
    let index = if input.is_empty() {
        0
    } else {
        input
            .parse::<usize>()
            .ok()
            .filter(|index| (1..=candidates.len()).contains(index))
            .map(|index| index - 1)
            .ok_or_else(|| anyhow!("浏览器选择必须是 1-{} 之间的数字", candidates.len()))?
    };
    Ok((*candidates[index]).clone())
}

fn render_session_report(report: &crate::session::SessionReport) {
    render::header(&report.title);
    for line in &report.lines {
        render::note(line);
    }
}

/// 刷新或复核指定平台的本地登录态。
pub async fn cmd_refresh(platform: &str) -> Result<()> {
    let id = parse_platform(platform)?;
    refresh_platform(id).await
}

async fn refresh_platform(id: PlatformId) -> Result<()> {
    if id == PlatformId::Kugou {
        prepare_kugou_login_salt(false).await?;
    }
    let report = crate::session::refresh_session(id).await?;
    render_session_report(&report);
    Ok(())
}

/// 登出：删除本地会话文件。默认只删除指定平台，`all=true` 时删除三个平台。
pub async fn cmd_logout(platform: &str, all: bool) -> Result<()> {
    let platforms: Vec<PlatformId> = if all {
        PlatformId::all().to_vec()
    } else {
        vec![parse_platform(platform)?]
    };
    if all {
        render::header("删除三个平台的本地登录会话");
    }
    for id in platforms {
        clear_login_session(id)?;
    }
    Ok(())
}

fn clear_login_session(id: PlatformId) -> Result<()> {
    let report = crate::session::clear_session(id)?;
    match (report.removed, report.path) {
        (true, Some(path)) => render::note(&format!(
            "已删除 {} 本地会话：{}",
            id.display_name(),
            path.display()
        )),
        (true, None) => render::note(&format!("已删除 {} 本地登录会话。", id.display_name())),
        (false, _) => render::note(&format!("没有找到 {} 本地登录会话。", id.display_name())),
    }
    Ok(())
}

fn login_methods_for(id: PlatformId) -> Vec<LoginMethod> {
    match id {
        PlatformId::Netease => music_adapter::netease::auth::login_methods(),
        PlatformId::Kugou => music_adapter::kugou::auth::login_methods(),
        PlatformId::QQ => music_adapter::qq::auth::login_methods(),
        PlatformId::Local => Vec::new(),
    }
}

pub(crate) fn resolve_login_method(id: PlatformId, requested: Option<&str>) -> Result<LoginMethod> {
    let methods = login_methods_for(id);
    let method = match requested.map(str::trim).filter(|value| !value.is_empty()) {
        Some(method_id) => methods
            .iter()
            .find(|method| method.id == method_id)
            .copied()
            .ok_or_else(|| {
                anyhow!(
                    "{} 没有登录方式 `{}`；可用: {}",
                    id.display_name(),
                    method_id,
                    describe_login_methods(&methods)
                )
            })?,
        None => methods
            .iter()
            .find(|method| method.is_available())
            .copied()
            .ok_or_else(|| anyhow!("{} 尚未声明可执行的登录方式", id.display_name()))?,
    };

    if !method.is_available() {
        return Err(anyhow!(
            "{} 的登录方式 `{}`（{}）尚未接入：{}；当前可用: {}",
            id.display_name(),
            method.id,
            method.status.label(),
            method.note,
            methods
                .iter()
                .filter(|method| method.is_available())
                .map(|method| method.id)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    Ok(method)
}

fn describe_login_methods(methods: &[LoginMethod]) -> String {
    methods
        .iter()
        .map(|method| format!("{} ({})", method.id, method.status.label()))
        .collect::<Vec<_>>()
        .join(", ")
}

async fn cmd_login_netease() -> Result<()> {
    let platform = music_adapter::netease::web::NeteaseWebPlatform::from_env()
        .map_err(|error| anyhow!("网易云网页版初始化失败: {error}"))?;

    render::header("网易云网页版登录");
    render::note("这是 music.163.com 的网页二维码，用网易云音乐 App 扫码。");
    platform
        .login_with_qr(print_login_qr, render::note)
        .await
        .map_err(|error| anyhow!("网易云网页登录失败: {error}"))?;
    render::note("网页 Cookie 已保存到用户配置目录；后续命令会自动复用它。");
    Ok(())
}

fn login_phone(options: &LoginOptions) -> Result<&str> {
    let phone = options
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| anyhow!("手机号登录需要 `--phone <手机号>`"))?;
    if !phone.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(anyhow!("手机号只能包含数字"));
    }
    Ok(phone)
}

fn login_country_code(options: &LoginOptions) -> Result<&str> {
    let code = options.country_code.trim();
    if code.is_empty() || !code.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(anyhow!("--country-code 只能包含数字，例如 86"));
    }
    Ok(code)
}

fn login_email(options: &LoginOptions) -> Result<&str> {
    let email = options
        .email
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| anyhow!("邮箱登录需要 `--email <网易邮箱>`"))?;
    if !email.contains('@') {
        return Err(anyhow!("邮箱格式不正确：{email}"));
    }
    Ok(email)
}

fn login_password(options: &LoginOptions, prompt: &str) -> Result<String> {
    let password = if options.password_stdin {
        read_stdin_line()?
    } else {
        rpassword::prompt_password(prompt).map_err(|error| anyhow!("读取登录密码失败: {error}"))?
    };
    if password.is_empty() {
        return Err(anyhow!("登录密码不能为空"));
    }
    Ok(password)
}

fn read_stdin_line() -> Result<String> {
    use std::io::BufRead;

    let stdin = std::io::stdin();
    let mut line = String::new();
    stdin
        .lock()
        .read_line(&mut line)
        .map_err(|error| anyhow!("读取 stdin 失败: {error}"))?;
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

fn login_captcha(options: &LoginOptions, prompt: &str) -> Result<String> {
    let captcha = if let Some(captcha) = options
        .captcha
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        captcha.to_string()
    } else {
        println!("{prompt}");
        read_stdin_line()?
    };
    if captcha.is_empty() {
        return Err(anyhow!("短信验证码不能为空"));
    }
    Ok(captcha)
}

pub(super) fn netease_web_platform() -> Result<music_adapter::netease::web::NeteaseWebPlatform> {
    music_adapter::netease::web::NeteaseWebPlatform::from_env()
        .map_err(|error| anyhow!("网易云网页版初始化失败: {error}"))
}

fn report_netease_login(status: &PlatformStatus) {
    render::header("网易云登录成功");
    render::note(&status.describe());
    render::note("网页 Cookie 已保存到用户配置目录（权限 0600）；后续命令会自动复用。");
}

async fn cmd_login_netease_mobile_password(options: &LoginOptions) -> Result<()> {
    let phone = login_phone(options)?;
    let country_code = login_country_code(options)?;
    let password = login_password(options, "请输入网易云账号密码（输入不回显）: ")?;
    let platform = netease_web_platform()?;

    render::header("网易云手机号密码登录");
    let status = platform
        .login_with_cellphone_password(phone, country_code, &password)
        .await
        .map_err(|error| anyhow!("网易云手机号登录失败: {error}"))?;
    report_netease_login(&status);
    Ok(())
}

async fn cmd_login_netease_mobile_captcha(options: &LoginOptions) -> Result<()> {
    let phone = login_phone(options)?;
    let country_code = login_country_code(options)?;
    let platform = netease_web_platform()?;

    render::header("网易云手机验证码登录");
    platform
        .send_login_captcha(phone, country_code)
        .await
        .map_err(|error| anyhow!("发送网易云短信验证码失败: {error}"))?;
    render::note("短信验证码已请求发送，请查看手机短信。");
    let captcha = login_captcha(options, "请输入短信验证码: ")?;
    let status = platform
        .login_with_cellphone_captcha(phone, country_code, &captcha)
        .await
        .map_err(|error| anyhow!("网易云短信验证码登录失败: {error}"))?;
    report_netease_login(&status);
    Ok(())
}

async fn cmd_login_netease_email_password(options: &LoginOptions) -> Result<()> {
    let email = login_email(options)?;
    let password = login_password(options, "请输入网易邮箱密码（输入不回显）: ")?;
    let platform = netease_web_platform()?;

    render::header("网易云邮箱密码登录");
    let status = platform
        .login_with_email_password(email, &password)
        .await
        .map_err(|error| anyhow!("网易云邮箱登录失败: {error}"))?;
    report_netease_login(&status);
    Ok(())
}

async fn cmd_login_qq() -> Result<()> {
    use music_adapter::qq::live::{
        LoginState, QqLoginClient, LOGIN_TIMEOUT, POLL_INTERVAL, QR_REQUEST_TIMEOUT,
    };
    use std::time::Instant;

    let client =
        QqLoginClient::from_env().map_err(|error| anyhow!("QQ 登录初始化失败: {error}"))?;
    render::header("QQ 音乐扫码登录");
    render::note("用手机 QQ 扫描二维码；这是 QQ 互联网页授权，不是 QQ 客户端登录。");

    let mut session = tokio::time::timeout(QR_REQUEST_TIMEOUT, client.start())
        .await
        .map_err(|_| anyhow!("获取 QQ 登录二维码超时，请检查网络后重试"))?
        .map_err(|error| anyhow!("获取 QQ 登录二维码失败: {error}"))?;
    let qr_path = match crate::qr::terminal_lines_from_image(&session.image_png) {
        Some(lines) => {
            println!();
            for line in lines {
                println!("{line}");
            }
            println!();
            render::note("请用手机 QQ 扫描上方的终端二维码。");
            None
        }
        None => {
            let path = write_login_qr(&session.image_png)?;
            render::note(&format!(
                "终端无法渲染二维码，已保存图片: {}",
                path.display()
            ));
            if !open_file(&path) {
                render::warn("无法自动打开图片，请手动打开上面的文件后扫码");
            }
            Some(path)
        }
    };
    render::note("等待扫码...");

    let deadline = Instant::now() + LOGIN_TIMEOUT;
    let mut scanned = false;
    loop {
        if Instant::now() >= deadline {
            if let Some(path) = &qr_path {
                cleanup_qr(path);
            }
            return Err(anyhow!("登录超时，请重新运行 music login qq"));
        }

        match client.poll(&mut session).await {
            Ok(LoginState::Waiting) => {}
            Ok(LoginState::Scanned) => {
                if !scanned {
                    render::note("已扫码，请在手机上确认登录");
                    scanned = true;
                }
            }
            Ok(LoginState::Expired) => {
                if let Some(path) = &qr_path {
                    cleanup_qr(path);
                }
                return Err(anyhow!("二维码已过期，请重新运行 music login qq"));
            }
            Ok(LoginState::Confirmed { auth, nickname }) => {
                let saved = client
                    .save_session(&auth)
                    .map_err(|error| anyhow!("保存 QQ 会话失败: {error}"))?;
                if let Some(path) = &qr_path {
                    cleanup_qr(path);
                }
                println!();
                let name = if nickname.trim().is_empty() {
                    "QQ 音乐账号".to_string()
                } else {
                    nickname
                };
                render::note(&format!(
                    "登录成功：{}（uin {}）",
                    name,
                    mask_uin(auth.uin().as_deref())
                ));
                if let Some(path) = saved {
                    render::note(&format!("会话已保存到 {}（权限 0600）", path.display()));
                }
                render::note("后续命令会自动复用该 QQ 登录态。");
                return Ok(());
            }
            Err(error) => {
                if let Some(path) = &qr_path {
                    cleanup_qr(path);
                }
                return Err(anyhow!("QQ 登录失败: {error}"));
            }
        }

        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

async fn cmd_login_qq_wechat() -> Result<()> {
    use music_adapter::qq::live::{
        QqLoginClient, WechatLoginState, LOGIN_TIMEOUT, QR_REQUEST_TIMEOUT,
    };
    use std::time::{Duration, Instant};

    let client =
        QqLoginClient::from_env().map_err(|error| anyhow!("QQ 登录初始化失败: {error}"))?;
    render::header("QQ 音乐微信扫码登录");
    render::note("用微信扫描二维码授权；登录成功后保存 QQ 音乐票据与续期材料。");

    let session = tokio::time::timeout(QR_REQUEST_TIMEOUT, client.start_wechat())
        .await
        .map_err(|_| anyhow!("获取微信登录二维码超时，请检查网络后重试"))?
        .map_err(|error| anyhow!("获取微信登录二维码失败: {error}"))?;
    let qr_path = match crate::qr::terminal_lines_from_image(&session.image_bytes) {
        Some(lines) => {
            println!();
            for line in lines {
                println!("{line}");
            }
            println!();
            render::note("请用微信扫描上方的终端二维码。");
            None
        }
        None => {
            let path = write_login_qr_with_ext(&session.image_bytes, "jpg")?;
            render::note(&format!(
                "终端无法渲染微信二维码，已保存图片: {}",
                path.display()
            ));
            if !open_file(&path) {
                render::warn("无法自动打开图片，请手动打开上面的文件后扫码");
            }
            Some(path)
        }
    };

    let deadline = Instant::now() + LOGIN_TIMEOUT;
    let mut scanned = false;
    loop {
        if Instant::now() >= deadline {
            if let Some(path) = &qr_path {
                cleanup_qr(path);
            }
            return Err(anyhow!(
                "微信扫码登录超时，请重新运行 music login qq --method wechat-qr"
            ));
        }
        match client.poll_wechat(&session).await {
            Ok(WechatLoginState::Waiting) => {}
            Ok(WechatLoginState::Scanned) => {
                if !scanned {
                    render::note("已扫码，请在微信中确认");
                    scanned = true;
                }
            }
            Ok(WechatLoginState::Confirmed { code }) => {
                let (auth, nickname) = client
                    .exchange_wechat_code(&code)
                    .await
                    .map_err(|error| anyhow!("微信授权换取 QQ 音乐登录失败: {error}"))?;
                let saved = client
                    .save_session(&auth)
                    .map_err(|error| anyhow!("保存 QQ 会话失败: {error}"))?;
                if let Some(path) = &qr_path {
                    cleanup_qr(path);
                }
                println!();
                render::note(&format!(
                    "登录成功：{}（账号 {}）",
                    if nickname.trim().is_empty() {
                        "微信用户"
                    } else {
                        nickname.trim()
                    },
                    mask_uin(auth.uin().as_deref())
                ));
                if let Some(path) = saved {
                    render::note(&format!("会话已保存到 {}（权限 0600）", path.display()));
                }
                render::note("后续命令会自动复用该 QQ 登录态，并尝试用 refresh token 续期。");
                return Ok(());
            }
            Ok(WechatLoginState::Expired) => {
                if let Some(path) = &qr_path {
                    cleanup_qr(path);
                }
                return Err(anyhow!("微信二维码已过期，请重新执行"));
            }
            Ok(WechatLoginState::Refused) => {
                if let Some(path) = &qr_path {
                    cleanup_qr(path);
                }
                return Err(anyhow!("微信授权已被取消"));
            }
            Err(error) => {
                if let Some(path) = &qr_path {
                    cleanup_qr(path);
                }
                return Err(anyhow!("微信扫码轮询失败: {error}"));
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

pub(crate) fn write_login_qr(bytes: &[u8]) -> Result<std::path::PathBuf> {
    write_login_qr_with_ext(bytes, "png")
}

pub(crate) fn write_login_qr_with_ext(bytes: &[u8], extension: &str) -> Result<std::path::PathBuf> {
    use std::io::Write;

    let path = std::env::temp_dir().join(format!("music-player-qq-login.{extension}"));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&path)
        .map_err(|error| anyhow!("二维码临时文件创建失败: {error}"))?;
    file.write_all(bytes)
        .map_err(|error| anyhow!("二维码临时文件写入失败: {error}"))?;
    Ok(path)
}

pub(crate) fn open_file(path: &std::path::Path) -> bool {
    let command = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(command)
        .arg(path)
        .status()
        .is_ok_and(|status| status.success())
}

pub(crate) fn cleanup_qr(path: &std::path::Path) {
    let _ = std::fs::remove_file(path);
}

fn mask_uin(uin: Option<&str>) -> String {
    match uin {
        Some(uin) if uin.len() > 4 => format!("***{}", &uin[uin.len() - 4..]),
        Some(_) => "***".to_string(),
        None => "未知".to_string(),
    }
}

async fn cmd_login_kugou(reset_salt: bool) -> Result<()> {
    prepare_kugou_login_salt(reset_salt).await?;
    let platform = music_adapter::kugou::live::KugouQrLogin::from_env()
        .map_err(|error| anyhow!("酷狗登录初始化失败: {error}"))?;

    render::header("酷狗音乐扫码登录");
    render::note("登录只保存 token 与设备标识，不保存账号密码。");
    platform
        .login_with_qr(print_kugou_login_qr, render::note)
        .await
        .map_err(|error| anyhow!("酷狗扫码登录失败: {error}"))?;
    render::note("酷狗会话已保存；后续命令会自动复用，签名材料齐全时可使用社区网关。");
    Ok(())
}

async fn cmd_login_kugou_mobile(options: &LoginOptions) -> Result<()> {
    prepare_kugou_login_salt(false).await?;
    let phone = options
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|phone| !phone.is_empty())
        .ok_or_else(|| anyhow!("手机验证码登录需要 --phone <手机号>"))?;
    let login = music_adapter::kugou::live::KugouQrLogin::from_env()
        .map_err(|error| anyhow!("酷狗登录初始化失败: {error}"))?;

    if options.send_code {
        login
            .send_mobile_code(phone)
            .await
            .map_err(|error| anyhow!("发送酷狗验证码失败: {error}"))?;
        render::note("验证码已发送；带 --captcha <验证码> 重新执行即可登录。");
        if options.captcha.is_none() {
            return Ok(());
        }
    }

    let code = options
        .captcha
        .as_deref()
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .ok_or_else(|| anyhow!("请用 --captcha <验证码> 指定短信验证码"))?;
    let session = login
        .login_with_mobile_code(phone, code)
        .await
        .map_err(|error| anyhow!("酷狗手机验证码登录失败: {error}"))?;
    render::note(&format!(
        "酷狗登录成功：{}（userid {}）",
        session.nickname.as_deref().unwrap_or("酷狗用户"),
        session.userid.as_deref().unwrap_or("未知")
    ));
    render::note("会话已保存；后续命令会自动复用。");
    Ok(())
}

async fn cmd_login_kugou_wechat() -> Result<()> {
    use std::time::{Duration, Instant};

    prepare_kugou_login_salt(false).await?;
    let login = music_adapter::kugou::live::KugouQrLogin::from_env()
        .map_err(|error| anyhow!("酷狗登录初始化失败: {error}"))?;
    let session = login
        .wechat_qr_session()
        .await
        .map_err(|error| anyhow!("创建微信二维码失败: {error}"))?;
    render::header("酷狗音乐微信扫码登录");
    print_kugou_login_qr(&session.qr_url);

    let deadline = Instant::now() + Duration::from_secs(300);
    let mut scanned = false;
    loop {
        if Instant::now() >= deadline {
            return Err(anyhow!("微信扫码登录超时，请重新执行"));
        }
        match login
            .wechat_poll(&session.uuid)
            .await
            .map_err(|error| anyhow!("微信扫码轮询失败: {error}"))?
        {
            music_adapter::kugou::live::WechatPoll::Waiting => {}
            music_adapter::kugou::live::WechatPoll::Scanned => {
                if !scanned {
                    render::note("已扫码，请在微信中确认");
                    scanned = true;
                }
            }
            music_adapter::kugou::live::WechatPoll::Confirmed(code) => {
                let stored = login
                    .login_with_wechat_code(&code)
                    .await
                    .map_err(|error| anyhow!("微信授权换取酷狗登录失败: {error}"))?;
                render::note(&format!(
                    "酷狗登录成功：{}（userid {}）",
                    stored.nickname.as_deref().unwrap_or("酷狗用户"),
                    stored.userid.as_deref().unwrap_or("未知")
                ));
                return Ok(());
            }
            music_adapter::kugou::live::WechatPoll::Expired => {
                return Err(anyhow!("微信二维码已过期，请重新执行"));
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

async fn prepare_kugou_login_salt(reset: bool) -> Result<()> {
    use music_adapter::kugou::live::{
        auto_sync_kugou_salts, login_sign_salt, store_login_sign_salt_interactive, Need,
    };

    if !reset && login_sign_salt()?.is_some() {
        return Ok(());
    }

    if !reset {
        match auto_sync_kugou_salts(Need::Login).await {
            Ok(Some(report)) if !report.skipped => {
                render::note(&format!(
                    "签名材料已自动同步到 Keychain（来源: {}）",
                    report.source
                ));
                return Ok(());
            }
            Ok(_) => {}
            Err(error) => {
                render::warn(&format!("自动获取失败，改为手动输入: {error}"));
            }
        }
    }

    if reset {
        render::note("将重新写入酷狗登录签名材料；输入不回显，需要连续输入两次。");
    } else {
        render::note("首次使用需要提供酷狗登录签名材料；macOS 会存入 Keychain。");
        render::note("输入不回显，需要连续输入两次；以后扫码登录会自动读取。");
    }
    store_login_sign_salt_interactive()
        .map_err(|error| anyhow!("保存酷狗登录签名材料失败: {error}"))?;

    if std::env::var("KUGOU_LOGIN_SIGN_SALT")
        .or_else(|_| std::env::var("KUGOU_WEB_SIGN_SALT"))
        .is_ok_and(|value| !value.trim().is_empty())
    {
        render::note("环境变量 KUGOU_LOGIN_SIGN_SALT 仍然优先于 Keychain。");
    } else {
        render::note("签名材料已存入 macOS Keychain。");
    }
    Ok(())
}

fn print_login_qr(url: &str) {
    print_login_qr_with(
        url,
        "请用网易云音乐 App 扫码；终端显示不全时可直接打开上面的链接。",
    );
}

fn print_kugou_login_qr(url: &str) {
    print_login_qr_with(
        url,
        "请用酷狗音乐 App 扫码；终端显示不全时可直接打开上面的链接。",
    );
}

fn print_login_qr_with(url: &str, hint: &str) {
    println!();
    match crate::qr::terminal_lines(url) {
        Some(lines) => {
            for line in lines {
                println!("{line}");
            }
        }
        None => render::warn("二维码生成失败，请直接打开下面的链接"),
    }
    println!();
    println!("  {url}");
    println!();
    render::note(hint);
}
