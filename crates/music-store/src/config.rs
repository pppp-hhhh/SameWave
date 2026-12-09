//! 应用配置：平台惯例路径、默认值补齐、版本迁移与串行写入。
//!
//! 配置文件只保存偏好，不保存 Cookie、token 或任何播放直链。

use anyhow::{bail, Context, Result};
use fs2::FileExt;
use music_core::{PlatformId, Quality, Track};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};

pub const CURRENT_CONFIG_VERSION: u32 = 1;
const APP_DIR: &str = "music-player";
const CONFIG_FILE: &str = "config.json";

/// 主题。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Dark,
    Light,
}

/// 日志级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Error,
    Warn,
    #[default]
    Info,
    Debug,
    Trace,
}

/// 本地配置。
///
/// 所有字段都带默认值：旧文件缺少某个字段时只补该字段，不要求整份重写。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub config_version: u32,
    #[serde(with = "quality_serde")]
    pub default_quality: Quality,
    #[serde(with = "platform_order_serde")]
    pub platform_order: Vec<PlatformId>,
    pub theme: Theme,
    pub proxy: Option<String>,
    pub cache_limit_mb: u64,
    /// 缓存目录；`None` 表示使用配置目录下的默认位置。
    pub cache_dir: Option<String>,
    pub log_level: LogLevel,
    /// 上次退出时停留的页面（`music-desktop` 的 `Page` 名），启动时恢复。
    pub last_page: Option<String>,
    /// 上次退出时的窗口位置与尺寸（逻辑像素）。
    pub window: Option<WindowPlacement>,
    /// 上次的音量，启动时恢复。
    pub volume: Option<f32>,
    /// 上次的播放队列与当前曲目，启动时恢复（不自动播放）。
    pub queue: Option<QueueState>,
}

/// 窗口位置与尺寸。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowPlacement {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// 持久化的播放队列。
///
/// 只保存曲目元数据与队列位置，不保存任何播放直链：
/// 直链带短时效签名，重启后必须重新解析才能播放。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueueState {
    pub tracks: Vec<Track>,
    /// 当前曲目在 `tracks` 中的下标。
    pub current: Option<usize>,
    /// `off` / `all` / `one`。
    pub repeat: String,
    pub shuffle: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            config_version: CURRENT_CONFIG_VERSION,
            default_quality: Quality::High320,
            platform_order: default_platform_order(),
            theme: Theme::System,
            proxy: None,
            cache_limit_mb: 512,
            cache_dir: None,
            log_level: LogLevel::Info,
            last_page: None,
            window: None,
            volume: None,
            queue: None,
        }
    }
}

/// 三个网络平台的默认顺序。
pub fn default_platform_order() -> Vec<PlatformId> {
    PlatformId::all().to_vec()
}

/// 配置文件路径，遵循各平台的应用配置惯例。
pub fn default_config_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join(CONFIG_FILE))
}

/// 配置目录。凭据层也复用这个位置。
pub fn config_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        Some(
            home.join("Library")
                .join("Application Support")
                .join(APP_DIR),
        )
    }

    #[cfg(target_os = "windows")]
    {
        let app_data = std::env::var_os("APPDATA").map(PathBuf::from)?;
        Some(app_data.join(APP_DIR))
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(base.join(APP_DIR))
    }
}

/// 配置文件句柄。
///
/// 同一路径的读写会通过旁路 `.lock` 文件串行化；写入使用临时文件 + rename。
#[derive(Debug, Clone)]
pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// 默认配置路径；无法确定用户配置目录时返回错误。
    pub fn from_default_path() -> Result<Self> {
        let path = default_config_path().context("无法确定配置目录")?;
        Ok(Self::new(path))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 读取配置；文件不存在时返回 `None`。
    pub fn load(&self) -> Result<Option<AppConfig>> {
        self.with_lock(|| self.load_locked())
    }

    /// 读取配置；文件不存在时生成默认配置并写入。
    pub fn load_or_create(&self) -> Result<AppConfig> {
        self.with_lock(|| match self.load_locked()? {
            Some(config) => Ok(config),
            None => {
                let config = AppConfig::default();
                self.write_locked(&config)?;
                Ok(config)
            }
        })
    }

    /// 保存配置。版本号会被校验并写成当前版本。
    pub fn save(&self, config: &AppConfig) -> Result<()> {
        self.with_lock(|| self.write_locked(config))
    }

    /// 在文件锁内读取、修改并写回配置；文件不存在时从默认值开始。
    pub fn update<F>(&self, change: F) -> Result<AppConfig>
    where
        F: FnOnce(&mut AppConfig),
    {
        self.with_lock(|| {
            let mut config = self.load_locked()?.unwrap_or_default();
            change(&mut config);
            normalize(&mut config);
            self.write_locked(&config)?;
            Ok(config)
        })
    }

    fn load_locked(&self) -> Result<Option<AppConfig>> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("读取配置失败: {}", self.path.display()));
            }
        };
        let mut config: AppConfig = serde_json::from_slice(&bytes)
            .with_context(|| format!("解析配置失败: {}", self.path.display()))?;
        migrate(&mut config)?;
        normalize(&mut config);
        Ok(Some(config))
    }

    fn write_locked(&self, config: &AppConfig) -> Result<()> {
        let mut config = config.clone();
        migrate(&mut config)?;
        normalize(&mut config);
        config.config_version = CURRENT_CONFIG_VERSION;

        let Some(parent) = self.path.parent() else {
            bail!("配置路径缺少父目录: {}", self.path.display());
        };
        fs::create_dir_all(parent)
            .with_context(|| format!("创建配置目录失败: {}", parent.display()))?;

        let temp = self.path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(&config)?;
        fs::write(&temp, bytes).with_context(|| format!("写入配置失败: {}", temp.display()))?;
        set_private_permissions(&temp, 0o600)?;
        let _ = fs::remove_file(&self.path);
        fs::rename(&temp, &self.path)
            .with_context(|| format!("替换配置失败: {}", self.path.display()))?;
        Ok(())
    }

    fn with_lock<T>(&self, operation: impl FnOnce() -> Result<T>) -> Result<T> {
        let Some(parent) = self.path.parent() else {
            bail!("配置路径缺少父目录: {}", self.path.display());
        };
        // 锁文件先于写入创建父目录，因此目录权限必须在加锁前确定。
        let parent_existed = parent.exists();
        fs::create_dir_all(parent)
            .with_context(|| format!("创建配置目录失败: {}", parent.display()))?;
        if !parent_existed {
            set_private_permissions(parent, 0o700)?;
        }

        let lock_path = self.path.with_extension("lock");
        let lock_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .with_context(|| format!("打开配置锁失败: {}", lock_path.display()))?;
        set_private_permissions(&lock_path, 0o600)?;
        lock_file
            .lock_exclusive()
            .with_context(|| format!("锁定配置失败: {}", lock_path.display()))?;
        let result = operation();
        let unlock = lock_file
            .unlock()
            .with_context(|| format!("释放配置锁失败: {}", lock_path.display()));
        match (result, unlock) {
            (Err(error), _) => Err(error),
            (Ok(_), Err(error)) => Err(error),
            (Ok(value), Ok(())) => Ok(value),
        }
    }
}

fn migrate(config: &mut AppConfig) -> Result<()> {
    if config.config_version > CURRENT_CONFIG_VERSION {
        bail!(
            "配置版本 {} 高于当前支持版本 {CURRENT_CONFIG_VERSION}",
            config.config_version
        );
    }

    match config.config_version {
        0 => {
            // 首版之前没有稳定字段差异；逐字段默认值已经由 serde 补齐。
            config.config_version = 1;
        }
        1 => {}
        version => bail!("没有从配置版本 {version} 到当前版本的迁移规则"),
    }
    Ok(())
}

fn normalize(config: &mut AppConfig) {
    config.proxy = config
        .proxy
        .take()
        .map(|proxy| proxy.trim().to_string())
        .filter(|proxy| !proxy.is_empty());

    let mut order = Vec::new();
    for id in std::mem::take(&mut config.platform_order) {
        if !id.is_local() && !order.contains(&id) {
            order.push(id);
        }
    }
    for id in PlatformId::all() {
        if !order.contains(&id) {
            order.push(id);
        }
    }
    config.platform_order = order;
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

mod quality_serde {
    use super::Quality;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S>(quality: &Quality, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(quality.as_str())
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Quality, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Quality::parse(&value).ok_or_else(|| serde::de::Error::custom(format!("未知音质: {value}")))
    }
}

mod platform_order_serde {
    use super::PlatformId;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S>(platforms: &[PlatformId], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let values: Vec<&str> = platforms.iter().map(|id| id.as_str()).collect();
        values.serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Vec<PlatformId>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let values = Vec::<String>::deserialize(deserializer)?;
        values
            .into_iter()
            .map(|value| {
                value
                    .parse::<PlatformId>()
                    .map_err(serde::de::Error::custom)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间应有效")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "music-store-config-{tag}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("临时目录应可创建");
        path
    }

    #[test]
    fn missing_config_is_created_with_defaults() {
        let dir = temp_dir("create");
        let store = ConfigStore::new(dir.join("config.json"));
        let config = store.load_or_create().expect("应生成默认配置");
        assert_eq!(config, AppConfig::default());
        assert!(store.path().exists());
        assert_eq!(store.load().expect("应可读取"), Some(config));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_fields_are_filled_without_replacing_known_values() {
        let dir = temp_dir("partial");
        let store = ConfigStore::new(dir.join("config.json"));
        fs::write(
            store.path(),
            br#"{
                "default_quality": "flac",
                "platform_order": ["qq", "kugou"]
            }"#,
        )
        .expect("应写入部分配置");

        let config = store.load_or_create().expect("应补齐缺失字段");
        assert_eq!(config.default_quality, Quality::Flac);
        assert_eq!(
            config.platform_order,
            vec![PlatformId::QQ, PlatformId::Kugou, PlatformId::Netease]
        );
        assert_eq!(config.theme, Theme::System);
        assert_eq!(config.cache_limit_mb, 512);
        assert_eq!(config.log_level, LogLevel::Info);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn update_runs_under_one_lock_and_round_trips() {
        let dir = temp_dir("update");
        let store = ConfigStore::new(dir.join("config.json"));
        let updated = store
            .update(|config| {
                config.theme = Theme::Dark;
                config.proxy = Some("  http://127.0.0.1:7890  ".into());
                config.platform_order = vec![PlatformId::Kugou, PlatformId::Kugou];
            })
            .expect("更新应成功");

        assert_eq!(updated.theme, Theme::Dark);
        assert_eq!(updated.proxy.as_deref(), Some("http://127.0.0.1:7890"));
        assert_eq!(updated.platform_order[0], PlatformId::Kugou);
        assert_eq!(updated.platform_order.len(), 3);
        assert_eq!(store.load().expect("应可读取"), Some(updated));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn newer_config_version_is_rejected() {
        let dir = temp_dir("newer");
        let store = ConfigStore::new(dir.join("config.json"));
        fs::write(
            store.path(),
            format!(
                r#"{{"config_version": {}, "default_quality": "320k"}}"#,
                CURRENT_CONFIG_VERSION + 1
            ),
        )
        .expect("应写入配置");
        let error = store.load().expect_err("更高版本应报错");
        assert!(error.to_string().contains("高于当前支持版本"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn version_zero_migrates_to_current() {
        let dir = temp_dir("migrate");
        let store = ConfigStore::new(dir.join("config.json"));
        fs::write(
            store.path(),
            br#"{"config_version": 0, "default_quality": "hires"}"#,
        )
        .expect("应写入旧配置");
        let config = store.load_or_create().expect("旧版本应迁移");
        assert_eq!(config.config_version, CURRENT_CONFIG_VERSION);
        assert_eq!(config.default_quality, Quality::HiRes);
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn config_file_is_private() {
        use std::os::unix::fs::PermissionsExt;

        let dir = temp_dir("permissions");
        let store = ConfigStore::new(dir.join("config.json"));
        store.save(&AppConfig::default()).expect("保存应成功");
        let mode = fs::metadata(store.path())
            .expect("读取元数据")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn new_config_dir_is_private() {
        use std::os::unix::fs::PermissionsExt;

        let dir = temp_dir("dir-permissions");
        let config_dir = dir.join("nested");
        let store = ConfigStore::new(config_dir.join("config.json"));
        store.load_or_create().expect("应生成默认配置");
        let mode = fs::metadata(&config_dir)
            .expect("读取目录元数据")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o700);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn lock_file_is_created_next_to_config() {
        let dir = temp_dir("lock");
        let store = ConfigStore::new(dir.join("config.json"));
        store.load().expect("读取不应失败");
        assert!(dir.join("config.lock").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn queue_state_round_trips_through_config_file() {
        let dir = temp_dir("queue");
        let store = ConfigStore::new(dir.join("config.json"));
        let track = Track {
            source: PlatformId::Netease,
            source_id: "42".into(),
            title: "晴天".into(),
            artists: vec![music_core::Artist::new("周杰伦")],
            album: None,
            album_id: None,
            duration_secs: 269,
            cover_url: None,
            credits: Default::default(),
        };
        let queue = QueueState {
            tracks: vec![track],
            current: Some(0),
            repeat: "all".into(),
            shuffle: true,
        };
        store
            .update(|config| {
                config.last_page = Some("now-playing".into());
                config.queue = Some(queue.clone());
            })
            .expect("应保存队列状态");

        let loaded = store.load().expect("应能读取").expect("配置应存在");
        assert_eq!(loaded.last_page.as_deref(), Some("now-playing"));
        assert_eq!(loaded.queue, Some(queue));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn cache_dir_round_trips_and_defaults_to_none() {
        let dir = temp_dir("cache-dir");
        let store = ConfigStore::new(dir.join("config.json"));
        let config = store.load_or_create().expect("应生成默认配置");
        assert_eq!(config.cache_dir, None);

        store
            .update(|config| config.cache_dir = Some("/tmp/samewave-cache".into()))
            .expect("应保存缓存目录");
        let loaded = store.load().expect("应能读取").expect("配置应存在");
        assert_eq!(loaded.cache_dir.as_deref(), Some("/tmp/samewave-cache"));
        let _ = fs::remove_dir_all(dir);
    }
}
