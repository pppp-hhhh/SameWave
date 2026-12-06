//! QQ 登录 Cookie 罐与本地持久化。
//!
//! 只保存 `name=value`，不保存 `Domain` / `Path` / `Expires`；
//! 文件在 Unix 上以 `0600` 写入，目录以 `0700` 创建。
//! `Debug` 不打印任何 Cookie 值。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const COOKIE_FILE_VERSION: u8 = 1;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct CookieJar {
    cookies: BTreeMap<String, String>,
}

impl CookieJar {
    /// 合并 `Cookie: a=1; b=2` 形式的请求头。
    pub fn merge_header(&mut self, header: &str) {
        for pair in header.split(';') {
            let Some((name, value)) = pair.split_once('=') else {
                continue;
            };
            let name = name.trim();
            let value = value.trim().trim_matches('"');
            if !name.is_empty() && !value.is_empty() {
                self.cookies.insert(name.to_string(), value.to_string());
            }
        }
    }

    /// 合并单条 `Set-Cookie`，忽略 Domain/Path/Expires 等属性。
    pub fn merge_set_cookie(&mut self, header: &str) {
        let Some((pair, attributes)) = header.split_once(';') else {
            self.merge_header(header);
            return;
        };
        let Some((name, value)) = pair.split_once('=') else {
            return;
        };
        let name = name.trim();
        if name.is_empty() {
            return;
        }

        let value = value.trim().trim_matches('"');
        let expired = attributes
            .split(';')
            .map(str::trim)
            .any(|attr| attr.eq_ignore_ascii_case("max-age=0"));
        if expired {
            self.cookies.remove(name);
        } else if !value.is_empty() {
            // QQ 的授权跳转链会在后面补一条同名空值 Cookie。
            // 它是清除信号，不能覆盖前面已经下发的真实票据。
            self.cookies.insert(name.to_string(), value.to_string());
        }
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.cookies.get(name).map(String::as_str)
    }

    pub fn insert(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        if !name.trim().is_empty() && !value.trim().is_empty() {
            self.cookies.insert(name.trim().to_string(), value);
        }
    }

    pub fn header(&self) -> Option<String> {
        if self.cookies.is_empty() {
            return None;
        }
        Some(
            self.cookies
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>()
                .join("; "),
        )
    }

    /// 登录态最少需要 uin 与一项音乐票据。
    pub fn is_logged_in(&self) -> bool {
        let has_uin = ["uin", "p_uin", "qqmusic_uin", "pt2gguin"]
            .iter()
            .any(|name| self.get(name).is_some_and(|value| !value.is_empty()));
        let has_key = ["qm_keyst", "qqmusic_key", "musickey", "skey"]
            .iter()
            .any(|name| self.get(name).is_some_and(|value| !value.is_empty()));
        has_uin && has_key
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => {
                if bytes.is_empty() {
                    return Ok(Self::default());
                }
                let file: CookieFile = serde_json::from_slice(&bytes)
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
                Ok(Self {
                    cookies: file.cookies,
                })
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            let created = !dir.exists();
            fs::create_dir_all(dir)?;
            if created {
                set_private_dir_permissions(dir)?;
            }
        }

        let body = CookieFile {
            version: COOKIE_FILE_VERSION,
            cookies: self.cookies.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&body)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, bytes)?;
        set_private_file_permissions(&tmp)?;
        fs::rename(&tmp, path)?;
        set_private_file_permissions(path)?;
        Ok(())
    }
}

impl fmt::Debug for CookieJar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CookieJar")
            .field("count", &self.cookies.len())
            .field("logged_in", &self.is_logged_in())
            .finish()
    }
}

#[derive(Serialize, Deserialize)]
struct CookieFile {
    #[serde(default = "cookie_file_version")]
    version: u8,
    #[serde(default)]
    cookies: BTreeMap<String, String>,
}

fn cookie_file_version() -> u8 {
    COOKIE_FILE_VERSION
}

/// 默认会话文件：`~/.config/music-player/qq-web-cookie.json`。
pub fn default_cookie_file() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(
        PathBuf::from(home)
            .join(".config")
            .join("music-player")
            .join("qq-web-cookie.json"),
    )
}

#[cfg(unix)]
fn set_private_file_permissions(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn set_private_file_permissions(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn set_private_dir_permissions(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn set_private_dir_permissions(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_headers_and_redacts_debug() {
        let mut jar = CookieJar::default();
        jar.merge_header("uin=o123456; qm_keyst=secret");
        jar.merge_set_cookie("p_skey=also-secret; Path=/; HttpOnly");

        assert!(jar.is_logged_in());
        assert_eq!(jar.get("uin"), Some("o123456"));
        let text = format!("{jar:?}");
        assert!(!text.contains("secret"));
        assert!(!text.contains("123456"));
    }

    #[test]
    fn removes_expired_cookie() {
        let mut jar = CookieJar::default();
        jar.merge_header("qm_keyst=secret; uin=o1");
        jar.merge_set_cookie("qm_keyst=; Max-Age=0; Path=/");
        assert!(!jar.is_logged_in());
    }

    #[test]
    fn empty_set_cookie_does_not_clear_existing_value() {
        let mut jar = CookieJar::default();
        jar.merge_set_cookie("p_skey=valid; Path=/; HttpOnly");
        jar.merge_set_cookie("p_skey=; Path=/; HttpOnly");
        assert_eq!(jar.get("p_skey"), Some("valid"));
    }
}
