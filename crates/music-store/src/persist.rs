//! 本地数据持久化。
//!
//! 当前实现 TUI 播放会话快照：队列、当前曲目、播放进度与播放设置。
//! 只保存曲目元数据，不保存播放直链或账号凭据；直链每次播放前重新获取。

use anyhow::{bail, Context, Result};
use music_core::Track;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const SESSION_VERSION: u32 = 1;
const APP_DIR: &str = "music-player";
const SESSION_FILE: &str = "tui-session.json";

/// 持久化的循环模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

/// TUI 播放会话快照。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaybackSession {
    #[serde(default = "session_version")]
    pub version: u32,
    #[serde(default)]
    pub queue: Vec<Track>,
    #[serde(default)]
    pub current: Option<usize>,
    #[serde(default)]
    pub selected: Option<usize>,
    /// 上次播放位置（秒）。
    #[serde(default)]
    pub position_secs: u64,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default)]
    pub repeat: RepeatMode,
    #[serde(default)]
    pub shuffle: bool,
}

impl Default for PlaybackSession {
    fn default() -> Self {
        Self {
            version: SESSION_VERSION,
            queue: Vec::new(),
            current: None,
            selected: None,
            position_secs: 0,
            volume: default_volume(),
            repeat: RepeatMode::Off,
            shuffle: false,
        }
    }
}

/// 默认会话文件：`~/.config/music-player/tui-session.json`。
///
/// 与现有平台 Cookie 文件保持同一目录约定；文件本身不含凭据。
pub fn default_session_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)?;
    Some(home.join(".config").join(APP_DIR).join(SESSION_FILE))
}

/// 读取会话；文件不存在时返回 `None`。
pub fn load_from(path: &Path) -> Result<Option<PlaybackSession>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| format!("读取播放会话失败: {}", path.display()));
        }
    };
    let session: PlaybackSession = serde_json::from_slice(&bytes)
        .with_context(|| format!("解析播放会话失败: {}", path.display()))?;
    if session.version > SESSION_VERSION {
        bail!(
            "播放会话版本 {} 高于当前支持版本 {SESSION_VERSION}",
            session.version
        );
    }
    Ok(Some(session))
}

/// 原子写入会话，并限制目录/文件权限。
pub fn save_to(path: &Path, session: &PlaybackSession) -> Result<()> {
    let Some(parent) = path.parent() else {
        bail!("播放会话路径缺少父目录: {}", path.display());
    };
    let parent_existed = parent.exists();
    fs::create_dir_all(parent)
        .with_context(|| format!("创建会话目录失败: {}", parent.display()))?;
    if !parent_existed {
        set_private_permissions(parent, 0o700)?;
    }

    let temp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(session)?;
    fs::write(&temp, bytes).with_context(|| format!("写入播放会话失败: {}", temp.display()))?;
    set_private_permissions(&temp, 0o600)?;
    let _ = fs::remove_file(path);
    fs::rename(&temp, path).with_context(|| format!("替换播放会话失败: {}", path.display()))?;
    Ok(())
}

/// 删除会话文件；不存在时视为成功。
pub fn clear(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("删除播放会话失败: {}", path.display())),
    }
}

fn session_version() -> u32 {
    SESSION_VERSION
}

fn default_volume() -> f32 {
    0.7
}

#[cfg(unix)]
fn set_private_permissions(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .with_context(|| format!("设置文件权限失败: {}", path.display()))
}

#[cfg(not(unix))]
fn set_private_permissions(_path: &Path, _mode: u32) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_core::{Artist, PlatformId};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(name: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间应有效")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "music-store-{name}-{}-{nonce}.json",
            std::process::id()
        ))
    }

    fn track(id: &str) -> Track {
        Track {
            source: PlatformId::Netease,
            source_id: id.into(),
            title: format!("测试歌曲{id}"),
            artists: vec![Artist::new("测试歌手")],
            album: Some("测试专辑".into()),
            album_id: Some("album-1".into()),
            duration_secs: 180,
            cover_url: None,
            credits: Default::default(),
        }
    }

    #[test]
    fn playback_session_round_trips() {
        let path = temp_path("roundtrip");
        let session = PlaybackSession {
            queue: vec![track("1"), track("2")],
            current: Some(1),
            selected: Some(0),
            position_secs: 42,
            volume: 0.55,
            repeat: RepeatMode::All,
            shuffle: true,
            ..PlaybackSession::default()
        };

        save_to(&path, &session).expect("会话应能保存");
        let loaded = load_from(&path)
            .expect("会话应能读取")
            .expect("会话文件应存在");
        assert_eq!(loaded, session);
        clear(&path).expect("会话应能删除");
    }

    #[test]
    fn missing_session_is_none() {
        let path = temp_path("missing");
        assert!(load_from(&path).expect("缺失不应报错").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn session_file_is_private() {
        use std::os::unix::fs::PermissionsExt;

        let path = temp_path("permissions");
        save_to(&path, &PlaybackSession::default()).expect("会话应能保存");
        let mode = fs::metadata(&path)
            .expect("读取文件元数据")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        clear(&path).expect("会话应能删除");
    }
}
