//! macOS Keychain 读写（通过系统 `security` 命令）。
//!
//! 三项签名材料分别保存，读取结果直接进入内存，不打印、不落盘。
//! 手动写入时由 `security` 在终端隐藏输入；自动同步写入时值只在短生命周期
//! 子进程的参数中出现，不写日志或仓库文件。

use super::config::ConfigError;
use std::env;

/// Keychain 中的一项签名材料。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// 扫码登录签名材料。
    Login,
    /// 社区网关请求签名材料。
    Sign,
    /// 取流 key 签名材料。
    UrlKey,
}

impl Item {
    /// Keychain 服务名。
    pub const fn service(self) -> &'static str {
        match self {
            Self::Login => "music-player.kugou-login-sign-salt",
            Self::Sign => "music-player.kugou-sign-salt",
            Self::UrlKey => "music-player.kugou-url-key-salt",
        }
    }
}

fn account() -> String {
    env::var("USER")
        .or_else(|_| env::var("LOGNAME"))
        .unwrap_or_else(|_| "music-player".to_string())
}

/// 从 Keychain 读取一项签名材料；没有对应条目时返回 `None`。
#[cfg(target_os = "macos")]
pub fn load(item: Item) -> Result<Option<String>, ConfigError> {
    use std::process::Command;

    let output = Command::new("security")
        .args([
            "find-generic-password",
            "-s",
            item.service(),
            "-a",
            &account(),
            "-w",
        ])
        .output()
        .map_err(|error| ConfigError::Keychain(format!("无法执行 security: {error}")))?;

    if output.status.success() {
        let raw = String::from_utf8(output.stdout)
            .map_err(|_| ConfigError::Keychain("Keychain 条目不是 UTF-8 文本".into()))?;
        return Ok(normalize_salt(&raw));
    }

    // `security` 用 44 表示条目不存在。
    if output.status.code() == Some(44) {
        return Ok(None);
    }

    Err(ConfigError::Keychain(format!(
        "security 读取失败（退出码 {}）",
        output
            .status
            .code()
            .map_or_else(|| "未知".to_string(), |code| code.to_string())
    )))
}

#[cfg(not(target_os = "macos"))]
pub fn load(_item: Item) -> Result<Option<String>, ConfigError> {
    Ok(None)
}

/// 让 `security` 在终端中隐藏输入并写入 Keychain。
///
/// `-w` 放在最后一个参数时，`security` 会提示输入两次密码，输入内容
/// 不进入 argv，也不会出现在进程列表里。
#[cfg(target_os = "macos")]
pub fn store_interactive(item: Item) -> Result<(), ConfigError> {
    use std::process::Command;

    let status = Command::new("security")
        .args([
            "add-generic-password",
            "-U",
            "-a",
            &account(),
            "-s",
            item.service(),
            "-w",
        ])
        .status()
        .map_err(|error| ConfigError::Keychain(format!("无法执行 security: {error}")))?;

    ensure_success(status)
}

#[cfg(not(target_os = "macos"))]
pub fn store_interactive(_item: Item) -> Result<(), ConfigError> {
    Err(ConfigError::KeychainUnsupported)
}

/// 非交互写入一项签名材料。
///
/// `security` 没有稳定的从 stdin 非交互写入接口，这里把值作为 `-w` 参数
/// 传给子进程。它只存在于短生命周期子进程的 argv 中，不写日志或磁盘。
#[cfg(target_os = "macos")]
pub fn store_value(item: Item, value: &str) -> Result<(), ConfigError> {
    use std::process::{Command, Stdio};

    let status = Command::new("security")
        .args([
            "add-generic-password",
            "-U",
            "-a",
            &account(),
            "-s",
            item.service(),
            "-w",
            value,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| ConfigError::Keychain(format!("无法执行 security: {error}")))?;

    ensure_success(status)
}

#[cfg(not(target_os = "macos"))]
pub fn store_value(_item: Item, _value: &str) -> Result<(), ConfigError> {
    Err(ConfigError::KeychainUnsupported)
}

#[cfg(target_os = "macos")]
fn ensure_success(status: std::process::ExitStatus) -> Result<(), ConfigError> {
    if status.success() {
        return Ok(());
    }
    Err(ConfigError::Keychain(format!(
        "security 写入失败（退出码 {}）",
        status
            .code()
            .map_or_else(|| "未知".to_string(), |code| code.to_string())
    )))
}

fn normalize_salt(raw: &str) -> Option<String> {
    let salt = raw.trim_end_matches(['\r', '\n']);
    (!salt.is_empty()).then(|| salt.to_string())
}

#[cfg(test)]
mod tests {
    use super::{normalize_salt, Item};

    #[test]
    fn strips_only_line_endings() {
        assert_eq!(
            normalize_salt("salt-with-spaces \n").as_deref(),
            Some("salt-with-spaces ")
        );
        assert_eq!(normalize_salt("salt\r\n").as_deref(), Some("salt"));
    }

    #[test]
    fn empty_output_is_none() {
        assert_eq!(normalize_salt("\n"), None);
        assert_eq!(normalize_salt(""), None);
    }

    #[test]
    fn services_are_distinct() {
        let items = [Item::Login, Item::Sign, Item::UrlKey];
        let services: Vec<&str> = items.iter().map(|item| item.service()).collect();
        for (index, service) in services.iter().enumerate() {
            assert!(!service.is_empty());
            assert!(!services[..index].contains(service));
        }
        assert_eq!(Item::Login.service(), "music-player.kugou-login-sign-salt");
    }
}
