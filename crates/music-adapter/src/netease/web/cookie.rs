//! 网易云网页版 Cookie 会话。
//!
//! 只保存 `name=value`，不保存 `Set-Cookie` 的属性；文件在 Unix 上以
//! `0600` 写入。`Debug` 不打印任何 Cookie 值。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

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
            let value = value.trim();
            if !name.is_empty() {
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

        let expired = attributes
            .split(';')
            .map(str::trim)
            .any(|attr| attr.eq_ignore_ascii_case("max-age=0"));
        if expired {
            self.cookies.remove(name);
        } else {
            self.cookies
                .insert(name.to_string(), value.trim().to_string());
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

    pub fn get(&self, name: &str) -> Option<&str> {
        self.cookies.get(name).map(String::as_str)
    }

    /// 网页版真正代表登录态的是非空 `MUSIC_U`。
    pub fn is_logged_in(&self) -> bool {
        self.get("MUSIC_U")
            .is_some_and(|value| !value.trim().is_empty())
    }

    pub fn len(&self) -> usize {
        self.cookies.len()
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
    fn merges_cookie_headers_and_redacts_debug() {
        let mut jar = CookieJar::default();
        jar.merge_header("MUSIC_U=secret; __csrf=token");
        jar.merge_set_cookie("NMTID=abc123; Path=/; HttpOnly");
        assert!(jar.is_logged_in());
        assert_eq!(jar.get("NMTID"), Some("abc123"));
        assert!(!format!("{jar:?}").contains("secret"));
        assert!(!format!("{jar:?}").contains("abc123"));
    }

    #[test]
    fn removes_expired_cookie() {
        let mut jar = CookieJar::default();
        jar.merge_header("MUSIC_U=secret");
        jar.merge_set_cookie("MUSIC_U=; Max-Age=0; Path=/");
        assert!(!jar.is_logged_in());
    }
}
