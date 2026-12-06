//! 从本机浏览器 Cookie 数据库导入网易云 / QQ 登录态。
//!
//! 浏览器探测只检查已知的 Cookie 数据库和 profile 目录，不启动浏览器、不读取
//! Cookie 值。真正导入时才通过 `cookie-scoop` 读取并解密目标站点 Cookie；
//! Cookie 头只在内存中传给 `session::import_session`，不会打印或写日志。

use anyhow::{anyhow, Result};
use cookie_scoop::{
    get_cookies, to_cookie_header, BrowserName, ChromiumBrowser, CookieHeaderOptions,
    CookieHeaderSort, CookieMode, GetCookiesOptions,
};
use music_core::PlatformId;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// 支持导入的浏览器。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BrowserKind {
    Chrome,
    Chromium,
    Brave,
    Arc,
    Dia,
    Edge,
    Firefox,
    Safari,
}

impl BrowserKind {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "chrome" | "google-chrome" | "google chrome" => Some(Self::Chrome),
            "chromium" => Some(Self::Chromium),
            "brave" | "brave-browser" | "brave browser" => Some(Self::Brave),
            "arc" => Some(Self::Arc),
            "dia" => Some(Self::Dia),
            "edge" | "microsoft-edge" | "microsoft edge" => Some(Self::Edge),
            "firefox" => Some(Self::Firefox),
            "safari" => Some(Self::Safari),
            _ => None,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Chrome => "Chrome",
            Self::Chromium => "Chromium",
            Self::Brave => "Brave",
            Self::Arc => "Arc",
            Self::Dia => "Dia",
            Self::Edge => "Edge",
            Self::Firefox => "Firefox",
            Self::Safari => "Safari",
        }
    }
}

/// 一个可直接读取的浏览器 profile。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BrowserCookieSource {
    pub kind: BrowserKind,
    pub profile_id: Option<String>,
    pub profile_label: Option<String>,
    /// Cookie 数据库绝对路径；`cookie-scoop` 接受显式路径作为 profile 选择器。
    selector: String,
}

impl BrowserCookieSource {
    pub(crate) fn display_name(&self) -> String {
        match self.profile_label.as_deref() {
            Some(profile) if !profile.trim().is_empty() => {
                format!("{} · {}", self.kind.label(), profile)
            }
            _ => self.kind.label().to_string(),
        }
    }

    pub(crate) fn matches_profile(&self, profile: &str) -> bool {
        let profile = profile.trim();
        self.profile_id
            .as_deref()
            .is_some_and(|value| value.eq_ignore_ascii_case(profile))
            || self.profile_label.as_deref().is_some_and(|value| {
                value.eq_ignore_ascii_case(profile)
                    || value
                        .split(" · ")
                        .any(|part| part.eq_ignore_ascii_case(profile))
            })
    }
}

/// 自动识别本机可读取的浏览器 Cookie 存储。
pub(crate) fn detect_sources() -> Vec<BrowserCookieSource> {
    let Some(home) = home_dir() else {
        return Vec::new();
    };
    let mut sources = Vec::new();
    let mut seen = HashSet::new();

    for kind in [
        BrowserKind::Chrome,
        BrowserKind::Chromium,
        BrowserKind::Brave,
        BrowserKind::Arc,
        BrowserKind::Dia,
        BrowserKind::Edge,
    ] {
        for source in scan_chromium_profiles(kind, &chromium_roots(kind, &home)) {
            push_unique(&mut sources, &mut seen, source);
        }
    }

    for source in scan_firefox_profiles(&firefox_roots(&home)) {
        push_unique(&mut sources, &mut seen, source);
    }

    for path in safari_cookie_files(&home) {
        if path.is_file() {
            push_unique(
                &mut sources,
                &mut seen,
                BrowserCookieSource {
                    kind: BrowserKind::Safari,
                    profile_id: None,
                    profile_label: None,
                    selector: path.to_string_lossy().into_owned(),
                },
            );
        }
    }

    sources
}

pub(crate) fn filter_sources<'a>(
    sources: &'a [BrowserCookieSource],
    kind: Option<BrowserKind>,
    profile: Option<&str>,
) -> Vec<&'a BrowserCookieSource> {
    sources
        .iter()
        .filter(|source| kind.map_or(true, |kind| source.kind == kind))
        .filter(|source| profile.map_or(true, |profile| source.matches_profile(profile)))
        .collect()
}

/// 读取指定浏览器 profile 中目标站点的 Cookie，返回内存 Cookie 头。
pub(crate) async fn read_cookie_header(
    platform: PlatformId,
    source: &BrowserCookieSource,
) -> Result<String> {
    let site = site_for(platform)
        .ok_or_else(|| anyhow!("{} 不支持浏览器 Cookie 导入", platform.display_name()))?;
    let mut options = GetCookiesOptions::new(site.url)
        .origins(
            site.origins
                .iter()
                .map(|value| (*value).to_string())
                .collect(),
        )
        .include_expired(false)
        .timeout_ms(5_000)
        .mode(CookieMode::First);

    options = match source.kind {
        BrowserKind::Chrome => options
            .browsers(vec![BrowserName::Chrome])
            .chromium_browser(ChromiumBrowser::Chrome)
            .chrome_profile(source.selector.clone()),
        BrowserKind::Chromium => options
            .browsers(vec![BrowserName::Chrome])
            .chromium_browser(ChromiumBrowser::Chromium)
            .chrome_profile(source.selector.clone()),
        BrowserKind::Brave => options
            .browsers(vec![BrowserName::Chrome])
            .chromium_browser(ChromiumBrowser::Brave)
            .chrome_profile(source.selector.clone()),
        BrowserKind::Arc => options
            .browsers(vec![BrowserName::Chrome])
            .chromium_browser(ChromiumBrowser::Arc)
            .chrome_profile(source.selector.clone()),
        BrowserKind::Dia => options
            .browsers(vec![BrowserName::Chrome])
            .chromium_browser(ChromiumBrowser::Dia)
            .chrome_profile(source.selector.clone()),
        BrowserKind::Edge => options
            .browsers(vec![BrowserName::Edge])
            .edge_profile(source.selector.clone()),
        BrowserKind::Firefox => options
            .browsers(vec![BrowserName::Firefox])
            .firefox_profile(source.selector.clone()),
        BrowserKind::Safari => options
            .browsers(vec![BrowserName::Safari])
            .safari_cookies_file(source.selector.clone()),
    };

    let result = get_cookies(options).await;
    if result.cookies.is_empty() {
        return Err(anyhow!(
            "没有从{}读取到 {} Cookie。{}",
            source.display_name(),
            platform.display_name(),
            warning_hint(&result.warnings)
        ));
    }

    validate_required_cookies(
        platform,
        result.cookies.iter().map(|cookie| cookie.name.as_str()),
    )?;

    let header = to_cookie_header(
        &result.cookies,
        &CookieHeaderOptions {
            dedupe_by_name: true,
            sort: CookieHeaderSort::Name,
        },
    );
    if header.trim().is_empty() {
        return Err(anyhow!("浏览器 Cookie 为空"));
    }
    Ok(header)
}

fn validate_required_cookies<'a>(
    platform: PlatformId,
    names: impl Iterator<Item = &'a str>,
) -> Result<()> {
    let site = site_for(platform)
        .ok_or_else(|| anyhow!("{} 不支持浏览器 Cookie 导入", platform.display_name()))?;
    let names: HashSet<String> = names
        .map(|name| name.trim().to_ascii_lowercase())
        .filter(|name| !name.is_empty())
        .collect();
    let missing = site.required_any.iter().any(|group| {
        !group
            .iter()
            .any(|name| names.contains(&name.to_ascii_lowercase()))
    });
    if missing {
        return Err(anyhow!(
            "浏览器里没有完整的{}登录 Cookie；请先在浏览器登录 {} 后重试",
            platform.display_name(),
            site.url
        ));
    }
    Ok(())
}

struct Site {
    url: &'static str,
    origins: &'static [&'static str],
    required_any: &'static [&'static [&'static str]],
}

fn site_for(platform: PlatformId) -> Option<Site> {
    match platform {
        PlatformId::Netease => Some(Site {
            url: music_adapter::netease::auth::BROWSER_COOKIE_URL,
            origins: music_adapter::netease::auth::BROWSER_COOKIE_ORIGINS,
            required_any: music_adapter::netease::auth::BROWSER_COOKIE_REQUIRED_ANY,
        }),
        PlatformId::QQ => Some(Site {
            url: music_adapter::qq::auth::BROWSER_COOKIE_URL,
            origins: music_adapter::qq::auth::BROWSER_COOKIE_ORIGINS,
            required_any: music_adapter::qq::auth::BROWSER_COOKIE_REQUIRED_ANY,
        }),
        PlatformId::Kugou | PlatformId::Local => None,
    }
}

fn warning_hint(warnings: &[String]) -> &'static str {
    let lower = warnings.join(" ").to_ascii_lowercase();
    if lower.contains("full disk") {
        "Safari 需要为终端开启“完全磁盘访问权限”。"
    } else if lower.contains("keychain") || lower.contains("safe storage") {
        "无法从系统钥匙串解密 Cookie，请允许终端访问钥匙串后重试。"
    } else if lower.contains("not found") {
        "浏览器没有找到对应站点的 Cookie 数据库。"
    } else if warnings.is_empty() {
        "请确认浏览器已登录该网站，并允许终端读取浏览器数据。"
    } else {
        "浏览器 Cookie 读取失败；请确认已登录该网站，并允许终端访问浏览器数据。"
    }
}

fn push_unique(
    sources: &mut Vec<BrowserCookieSource>,
    seen: &mut HashSet<String>,
    source: BrowserCookieSource,
) {
    if seen.insert(source.selector.clone()) {
        sources.push(source);
    }
}

fn scan_chromium_profiles(kind: BrowserKind, roots: &[PathBuf]) -> Vec<BrowserCookieSource> {
    let mut sources = Vec::new();
    let mut seen = HashSet::new();
    for root in roots {
        let aliases = chromium_profile_aliases(root);
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        let mut profiles: Vec<_> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let dir = entry.path();
                dir.is_dir()
                    .then(|| chromium_cookie_database(&dir).map(|db| (dir, db)))
                    .flatten()
            })
            .collect();
        profiles.sort_by(|(left, _), (right, _)| {
            chromium_profile_sort_key(left).cmp(&chromium_profile_sort_key(right))
        });
        for (dir, database) in profiles {
            let profile_id = dir
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            let profile_label = profile_id.as_deref().map(|id| {
                aliases
                    .get(id)
                    .filter(|name| !name.trim().is_empty() && *name != id)
                    .map(|name| format!("{id} · {name}"))
                    .unwrap_or_else(|| id.to_string())
            });
            push_unique(
                &mut sources,
                &mut seen,
                BrowserCookieSource {
                    kind,
                    profile_id,
                    profile_label,
                    selector: database.to_string_lossy().into_owned(),
                },
            );
        }
    }
    sources
}

fn chromium_cookie_database(profile: &Path) -> Option<PathBuf> {
    let names = if cfg!(target_os = "windows") {
        ["Network/Cookies", "Cookies"]
    } else {
        ["Cookies", "Network/Cookies"]
    };
    names
        .into_iter()
        .map(|name| profile.join(name))
        .find(|path| path.is_file())
}

fn chromium_profile_sort_key(path: &Path) -> (u8, String) {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    ((name != "Default") as u8, name.to_ascii_lowercase())
}

fn chromium_profile_aliases(root: &Path) -> HashMap<String, String> {
    let Ok(raw) = std::fs::read_to_string(root.join("Local State")) else {
        return HashMap::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(&raw) else {
        return HashMap::new();
    };
    value
        .get("profile")
        .and_then(|profile| profile.get("info_cache"))
        .and_then(Value::as_object)
        .map(|profiles| {
            profiles
                .iter()
                .filter_map(|(id, details)| {
                    details
                        .get("name")
                        .and_then(Value::as_str)
                        .map(|name| (id.clone(), name.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn scan_firefox_profiles(roots: &[PathBuf]) -> Vec<BrowserCookieSource> {
    let mut sources = Vec::new();
    let mut seen = HashSet::new();
    for root in roots {
        let aliases = firefox_profile_aliases(root);
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        let mut profiles: Vec<_> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.join("cookies.sqlite").is_file())
            .collect();
        profiles.sort_by_key(|path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            (!name.contains("default-release"), name.to_ascii_lowercase())
        });
        for dir in profiles {
            let profile_id = dir
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            let profile_label = profile_id.as_deref().map(|id| {
                aliases
                    .get(id)
                    .filter(|name| !name.trim().is_empty() && *name != id)
                    .map(|name| format!("{id} · {name}"))
                    .unwrap_or_else(|| id.to_string())
            });
            push_unique(
                &mut sources,
                &mut seen,
                BrowserCookieSource {
                    kind: BrowserKind::Firefox,
                    profile_id,
                    profile_label,
                    selector: dir.join("cookies.sqlite").to_string_lossy().into_owned(),
                },
            );
        }
    }
    sources
}

fn firefox_profile_aliases(root: &Path) -> HashMap<String, String> {
    let parent = root.parent();
    let raw = std::fs::read_to_string(root.join("profiles.ini"))
        .ok()
        .or_else(|| {
            parent.and_then(|parent| std::fs::read_to_string(parent.join("profiles.ini")).ok())
        });
    let Some(raw) = raw else {
        return HashMap::new();
    };
    let mut aliases = HashMap::new();
    let mut name = None;
    let mut path = None;
    let mut flush = |name: &mut Option<String>, path: &mut Option<String>| {
        if let (Some(name_value), Some(path_value)) = (name.take(), path.take()) {
            let path = Path::new(&path_value)
                .file_name()
                .map(|value| value.to_string_lossy().into_owned())
                .unwrap_or(path_value);
            aliases.insert(path, name_value);
        }
    };

    for line in raw.lines().map(str::trim) {
        if line.starts_with('[') {
            flush(&mut name, &mut path);
            continue;
        }
        if let Some(value) = line.strip_prefix("Name=") {
            name = Some(value.trim().to_string());
        } else if let Some(value) = line.strip_prefix("Path=") {
            path = Some(value.trim().to_string());
        }
    }
    flush(&mut name, &mut path);
    aliases
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn chromium_roots(kind: BrowserKind, home: &Path) -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        let support = home.join("Library/Application Support");
        return match kind {
            BrowserKind::Chrome => vec![support.join("Google/Chrome")],
            BrowserKind::Chromium => vec![support.join("Chromium")],
            BrowserKind::Brave => vec![support.join("BraveSoftware/Brave-Browser")],
            BrowserKind::Arc => vec![support.join("Arc/User Data")],
            BrowserKind::Dia => vec![support.join("Dia/User Data")],
            BrowserKind::Edge => vec![support.join("Microsoft Edge")],
            _ => Vec::new(),
        };
    }
    if cfg!(target_os = "linux") {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(".config"));
        return match kind {
            BrowserKind::Chrome => vec![
                config.join("google-chrome"),
                home.join(".var/app/com.google.Chrome/config/google-chrome"),
            ],
            BrowserKind::Chromium => vec![
                config.join("chromium"),
                home.join("snap/chromium/common/chromium"),
                home.join(".var/app/org.chromium.Chromium/config/chromium"),
            ],
            BrowserKind::Brave => vec![
                config.join("BraveSoftware/Brave-Browser"),
                home.join("snap/brave/common/BraveSoftware/Brave-Browser"),
                home.join(".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser"),
            ],
            BrowserKind::Edge => vec![config.join("microsoft-edge")],
            BrowserKind::Arc | BrowserKind::Dia | BrowserKind::Firefox | BrowserKind::Safari => {
                Vec::new()
            }
        };
    }
    if cfg!(target_os = "windows") {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        return match (kind, local) {
            (BrowserKind::Chrome, Some(local)) => vec![local.join("Google/Chrome/User Data")],
            (BrowserKind::Edge, Some(local)) => vec![local.join("Microsoft/Edge/User Data")],
            _ => Vec::new(),
        };
    }
    Vec::new()
}

fn firefox_roots(home: &Path) -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        return vec![home.join("Library/Application Support/Firefox/Profiles")];
    }
    if cfg!(target_os = "linux") {
        return vec![home.join(".mozilla/firefox")];
    }
    if cfg!(target_os = "windows") {
        return std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .map(|dir| vec![dir.join("Mozilla/Firefox/Profiles")])
            .unwrap_or_default();
    }
    Vec::new()
}

fn safari_cookie_files(home: &Path) -> Vec<PathBuf> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    vec![
        home.join("Library/Cookies/Cookies.binarycookies"),
        home.join("Library/Containers/com.apple.Safari/Data/Library/Cookies/Cookies.binarycookies"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_dir(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "samewave-browser-cookie-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&path).expect("创建测试目录");
        path
    }

    #[test]
    fn parses_browser_aliases() {
        assert_eq!(
            BrowserKind::parse("Google Chrome"),
            Some(BrowserKind::Chrome)
        );
        assert_eq!(
            BrowserKind::parse("microsoft-edge"),
            Some(BrowserKind::Edge)
        );
        assert_eq!(BrowserKind::parse("firefox"), Some(BrowserKind::Firefox));
        assert_eq!(BrowserKind::parse("unknown"), None);
    }

    #[test]
    fn detects_chromium_profiles_and_display_names() {
        let root = scratch_dir("chromium");
        for profile in ["Default", "Profile 1"] {
            let dir = root.join(profile).join("Network");
            std::fs::create_dir_all(&dir).expect("创建 profile");
            std::fs::write(dir.join("Cookies"), b"").expect("创建 Cookie DB");
        }
        std::fs::write(
            root.join("Local State"),
            r#"{"profile":{"info_cache":{"Default":{"name":"个人"},"Profile 1":{"name":"工作"}}}}"#,
        )
        .expect("写入 Local State");

        let sources = scan_chromium_profiles(BrowserKind::Chrome, &[root.clone()]);
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].profile_id.as_deref(), Some("Default"));
        assert_eq!(sources[0].profile_label.as_deref(), Some("Default · 个人"));
        assert!(sources[0].display_name().contains("Chrome"));
        assert!(sources[0].selector.ends_with("Default/Network/Cookies"));
        assert_eq!(sources[1].profile_id.as_deref(), Some("Profile 1"));

        let filtered = filter_sources(&sources, Some(BrowserKind::Chrome), Some("工作"));
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].profile_id.as_deref(), Some("Profile 1"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn detects_firefox_profiles() {
        let base = scratch_dir("firefox");
        let root = base.join("Profiles");
        let profile = root.join("abc.default-release");
        std::fs::create_dir_all(&profile).expect("创建 Firefox profile");
        std::fs::write(profile.join("cookies.sqlite"), b"").expect("创建 Cookie DB");
        std::fs::write(
            base.join("profiles.ini"),
            "[Profile0]\nName=默认\nIsRelative=1\nPath=Profiles/abc.default-release\n",
        )
        .expect("写入 profiles.ini");

        let sources = scan_firefox_profiles(&[root]);
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].kind, BrowserKind::Firefox);
        assert!(sources[0].display_name().contains("默认"));
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn detects_firefox_profiles_with_colocated_ini() {
        let root = scratch_dir("firefox-flat");
        let profile = root.join("abc.default-release");
        std::fs::create_dir_all(&profile).expect("创建 Firefox profile");
        std::fs::write(profile.join("cookies.sqlite"), b"").expect("创建 Cookie DB");
        std::fs::write(
            root.join("profiles.ini"),
            "[Profile0]\nName=默认\nIsRelative=1\nPath=abc.default-release\n",
        )
        .expect("写入 profiles.ini");

        let sources = scan_firefox_profiles(&[root.clone()]);
        assert_eq!(sources.len(), 1);
        assert!(sources[0].display_name().contains("默认"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn validates_platform_login_cookie_names() {
        assert!(validate_required_cookies(PlatformId::Netease, ["MUSIC_U"].into_iter()).is_ok());
        assert!(validate_required_cookies(PlatformId::Netease, ["__csrf"].into_iter()).is_err());
        assert!(validate_required_cookies(PlatformId::QQ, ["uin", "qm_keyst"].into_iter()).is_ok());
        assert!(validate_required_cookies(PlatformId::QQ, ["uin"].into_iter()).is_err());
    }
}
