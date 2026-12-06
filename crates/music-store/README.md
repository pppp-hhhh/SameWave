# music-store

本地状态层：配置、持久化、凭据。整个应用的**地基**。

状态：✅ `config` / `persist` / `credential` 均已实现。
公开 API 见 [docs/api/store.md](../../docs/api/store.md)。

## 为什么需要它

播放器启动要读配置；登录后要存凭据；播放要记历史；退出要存队列。
没有这一层，所有状态只能硬编码或散落在各 crate 里。

## 模块

| 文件 | 状态 | 职责 |
|---|---|---|
| `config.rs` | ✅ | 配置文件读写、默认值补齐、`config_version` 迁移、文件锁 |
| `persist.rs` | ✅ | TUI 播放会话快照：队列、当前曲目、进度、音量、循环、随机 |
| `credential.rs` | ✅ | 三套账号凭据的安全存储（钥匙串 / 加密文件 / 显式明文） |

## 配置

```rust
pub struct AppConfig {
    pub config_version: u32,
    pub default_quality: Quality,
    pub platform_order: Vec<PlatformId>,
    pub theme: Theme,
    pub proxy: Option<String>,
    pub cache_limit_mb: u64,
    pub log_level: LogLevel,
}
```

默认值：`config_version = 1`、320k、网易云/酷狗/QQ、跟随系统主题、无代理、
缓存上限 512 MB、`info` 日志。

```rust
pub fn default_config_path() -> Option<PathBuf>;
pub fn config_dir() -> Option<PathBuf>;
pub fn default_platform_order() -> Vec<PlatformId>;
```

配置文件路径：

| 系统 | 路径 |
|---|---|
| macOS | `~/Library/Application Support/music-player/config.json` |
| Windows | `%APPDATA%\music-player\config.json` |
| Linux | `$XDG_CONFIG_HOME/music-player/config.json`，未设置时 `~/.config/music-player/config.json` |

`ConfigStore` 提供：

```rust
pub fn new(path: impl Into<PathBuf>) -> Self;
pub fn from_default_path() -> Result<Self>;
pub fn path(&self) -> &Path;
pub fn load(&self) -> Result<Option<AppConfig>>;
pub fn load_or_create(&self) -> Result<AppConfig>;
pub fn save(&self, config: &AppConfig) -> Result<()>;
pub fn update<F>(&self, change: F) -> Result<AppConfig>
where F: FnOnce(&mut AppConfig);
```

- 旧文件缺字段时逐字段补默认值，不要求整份重写；
- `config_version = 0` 迁移到 `1`；更高版本直接报错；
- 读改写通过旁路 `.lock` 文件串行化；
- 写入使用临时文件 + rename；Unix 下文件 `0600`，新建目录 `0700`；
- 配置文件只保存偏好，不保存 Cookie、token 或播放直链。

## 凭据

### 后端

```rust
pub enum CredentialBackend { Keychain, EncryptedFile, Plaintext }
pub enum CredentialBackendPreference { Auto, Keychain, EncryptedFile, Plaintext }
```

选择规则：

| 偏好 | 行为 |
|---|---|
| `Auto` | 系统钥匙串可用则用钥匙串；否则用 AES-256-GCM 加密文件 |
| `Keychain` | 钥匙串不可用时报错，不自动降级 |
| `EncryptedFile` | 强制加密文件，并返回「密钥与密文同目录」告警 |
| `Plaintext` | 必须同时设置 `allow_plaintext = true`，始终返回明文告警 |

### 记录与存储

```rust
pub struct StoredCredential {
    pub slot: AccountSlot,
    pub fields: BTreeMap<String, String>,
    pub updated_at_ms: u64,
    pub expired: bool,
}

pub struct CredentialStoreOptions {
    pub root: Option<PathBuf>,
    pub backend: CredentialBackendPreference,
    pub allow_plaintext: bool,
}

pub fn known_fields(platform: PlatformId) -> &'static [&'static str];
```

`CredentialStore` 提供 `open` / `open_with_options`、`save` / `load`、
`list` / `list_all`、`mark_expired`、`remove` / `clear_platform` / `clear_all`，
以及 `backend` / `warning` / `root` 查询。

默认根目录为配置目录下的 `credentials/`：

```
credentials/
├── credentials-index.json       # 槽位元数据，不含任何字段值
├── credentials.lock             # 串行化读写
├── credentials.enc              # AES-256-GCM 密文（加密文件后端）
├── credentials.key              # 32 字节密钥，与密文同目录
└── credentials-plaintext.json   # 仅显式授权时出现
```

钥匙串后端使用 service `samewave`，每个槽位一个条目。

### 安全约束

1. **一账号一条记录**，按 `AccountSlot` 隔离；
2. **只存必要字段**：每个平台有固定白名单，原始 `Cookie` 串会被拒绝；
3. **绝不进日志**：`StoredCredential` 的 `Debug` 只打印字段名，不打印值；
4. Unix 下根目录 `0700`、文件 `0600`；凭据数据使用临时文件 + rename，
   密钥首次以 `create_new` + `0600` 创建；
5. 明文凭据必须由调用方显式授权，不能静默降级。

必填字段：

| 平台 | 必填 |
|---|---|
| 网易云 | `MUSIC_U` |
| 酷狗 | `token` |
| QQ | `uin` + 任一音乐票据（`qm_keyst` / `qqmusic_key` / `musickey` / `skey`） |

### 接入状态

`music-store` 已提供独立凭据 API；现有适配器仍由各自的 Cookie/token 文件读写，
尚未切到 `CredentialStore`。切换需要单独迁移，避免破坏已登录会话。

## TUI 播放会话

默认路径：`~/.config/music-player/tui-session.json`。TUI 启动时读取并恢复为暂停态，
按 `Space` 时重新取流并 seek 到旧进度；运行中每 5 秒保存一次，退出时再保存。

```rust
pub use music_store::persist::{
    PlaybackSession, RepeatMode, clear, default_session_path, load_from, save_to,
};
```

会话字段：`version`、`queue`、`current`、`selected`、`position_secs`、`volume`、
`repeat`、`shuffle`。

- 只保存曲目元数据（`Track`）与播放位置；
- **不保存播放直链、Cookie 或账号凭据**；直链每次播放前重新获取；
- 临时文件 + rename；Unix 下文件权限 `0600`，新建父目录 `0700`；
- 队列为空时清除旧会话。

## 持久化的数据表（规划）

| 表 | 内容 |
|---|---|
| `play_history` | 曲目、来源、播放时间、播放时长 |
| `favorites` | 收藏的曲目与时间 |
| `queue` | ✅ TUI 播放队列快照（JSON，重启恢复） |
| `search_history` | 搜索历史 |
| `settings_kv` | 通用键值 |

存储选型建议 SQLite（支持查询与增量更新），简化版可用 JSON。

## 依赖

`music-core`；外部 `serde` / `serde_json`、`fs2`、`aes-gcm`、`keyring`。
