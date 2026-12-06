# music-store

> 覆盖：配置、TUI 播放会话、账号凭据的安全存储。
> 代码：`crates/music-store/src/{config,persist,credential}.rs`
>
> [← API 索引](../API.md) · 相关：[music-core](core.md) · [music-player](player.md) · [music-cli](cli.md) · [music-service](service.md)

---

本地状态层。配置、播放会话与凭据数据使用临时文件 + rename 写入；加密密钥
首次以 `create_new` + `0600` 创建。Unix 下新建目录 `0700`、文件 `0600`。
配置文件、播放会话与凭据索引均不包含播放直链。

## `music_store::config`

### `AppConfig`

```rust
pub const CURRENT_CONFIG_VERSION: u32 = 1;

pub enum Theme { System, Dark, Light }
pub enum LogLevel { Error, Warn, Info, Debug, Trace }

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

`AppConfig::default()`：

| 字段 | 默认值 |
|---|---|
| `config_version` | `1` |
| `default_quality` | `Quality::High320`（JSON `"320k"`） |
| `platform_order` | `PlatformId::all()`（网易云/酷狗/QQ） |
| `theme` | `Theme::System` |
| `proxy` | `None` |
| `cache_limit_mb` | `512` |
| `log_level` | `LogLevel::Info` |

`AppConfig` 使用 `#[serde(default)]`，旧文件缺少字段时逐字段补默认值。
`default_quality` 与 `platform_order` 使用字符串序列化；未知音质或平台会报错。

### 路径

```rust
pub fn default_config_path() -> Option<PathBuf>;
pub fn config_dir() -> Option<PathBuf>;
pub fn default_platform_order() -> Vec<PlatformId>;
```

| 系统 | `config_dir()` |
|---|---|
| macOS | `~/Library/Application Support/music-player` |
| Windows | `%APPDATA%\music-player` |
| Linux | `$XDG_CONFIG_HOME/music-player`，未设置时 `~/.config/music-player` |

`default_config_path()` 为 `config_dir()/config.json`。凭据层复用同一个
`config_dir()`。

### `ConfigStore`

```rust
pub fn new(path: impl Into<PathBuf>) -> Self;
pub fn from_default_path() -> Result<Self>;
pub fn path(&self) -> &Path;
pub fn load(&self) -> Result<Option<AppConfig>>;
pub fn load_or_create(&self) -> Result<AppConfig>;
pub fn save(&self, config: &AppConfig) -> Result<()>;
pub fn update<F>(&self, change: F) -> Result<AppConfig>
where
    F: FnOnce(&mut AppConfig);
```

- `load` 在文件不存在时返回 `Ok(None)`；
- `load_or_create` 在文件不存在时写入默认配置；
- `update` 在同一把锁内读取、修改、规范化并写回；文件不存在时从默认值开始；
- `save` / `update` 会把 `config_version` 写成当前版本；
- `proxy` 会 trim，空串归一为 `None`；
- `platform_order` 会去掉 `Local`、重复项，并补齐三个网络平台。

版本迁移：`0 → 1`；高于 `CURRENT_CONFIG_VERSION` 的版本直接报错，不静默忽略。

并发与权限：

- 同一路径的读写通过 `config.lock`（`Path::with_extension("lock")`）串行化；
- 写入先落到 `config.json.tmp`，设置 `0600`，再 rename 到目标；
- 新建父目录时设置 `0700`；
- 配置文件只保存偏好，不保存 Cookie、token 或播放直链。

## `music_store::credential`

### 后端

```rust
pub enum CredentialBackend {
    Keychain,
    EncryptedFile,
    Plaintext,
}

pub enum CredentialBackendPreference {
    Auto,
    Keychain,
    EncryptedFile,
    Plaintext,
}

pub struct CredentialStoreOptions {
    pub root: Option<PathBuf>,
    pub backend: CredentialBackendPreference,
    pub allow_plaintext: bool,
}
```

`CredentialBackend::is_secure()` 对 `Plaintext` 返回 `false`。
`CredentialBackendPreference::default()` 为 `Auto`；
`CredentialStoreOptions::default()` 为默认根目录、`Auto`、`allow_plaintext = false`。

选择规则：

| 偏好 | 行为 |
|---|---|
| `Auto` | 钥匙串可用则用钥匙串；否则打开加密文件；加密文件不可用且 `allow_plaintext = true` 时降级明文，否则报错 |
| `Keychain` | 钥匙串不可用直接报错，不自动降级 |
| `EncryptedFile` | 强制加密文件，`warning()` 返回「密钥与密文同目录，权限均为 0600」 |
| `Plaintext` | 必须显式 `allow_plaintext = true`，`warning()` 始终返回明文告警 |

### 记录

```rust
pub struct StoredCredential {
    pub slot: AccountSlot,
    pub fields: BTreeMap<String, String>,
    pub updated_at_ms: u64,
    pub expired: bool,
}

impl StoredCredential {
    pub fn new(slot: AccountSlot, fields: BTreeMap<String, String>) -> Self;
    pub fn field(&self, name: &str) -> Option<&str>;
}
```

`AccountSlot` 来自 `music_core`，逻辑键为
`platform + method_id + slot_id`。一个槽位对应一个账号。

`StoredCredential` 没有派生 `Debug`；手写实现只打印 `slot`、字段名集合、
`updated_at_ms` 与 `expired`，不打印任何字段值。

### `CredentialStore`

```rust
pub fn open() -> Result<Self>;
pub fn open_with_options(options: CredentialStoreOptions) -> Result<Self>;
pub fn backend(&self) -> CredentialBackend;
pub fn warning(&self) -> Option<&'static str>;
pub fn root(&self) -> &Path;

pub fn save(&self, credential: &StoredCredential) -> Result<()>;
pub fn load(&self, slot: &AccountSlot) -> Result<Option<StoredCredential>>;
pub fn list(&self, platform: PlatformId) -> Result<Vec<AccountSlot>>;
pub fn list_all(&self) -> Result<Vec<AccountSlot>>;
pub fn mark_expired(&self, slot: &AccountSlot, expired: bool) -> Result<()>;
pub fn remove(&self, slot: &AccountSlot) -> Result<()>;
pub fn clear_platform(&self, platform: PlatformId) -> Result<usize>;
pub fn clear_all(&self) -> Result<usize>;
```

- `open()` 使用默认根目录 `config_dir()/credentials/`；
- 所有读写通过 `credentials.lock` 串行化；
- `load` 在槽位不存在时返回 `Ok(None)`；
- `mark_expired` 只更新标记，不删除凭据；
- `remove` 对不存在的槽位视为成功；
- `clear_platform` / `clear_all` 返回删除的槽位数；
- 索引文件只保存 `AccountSlot` 元数据，不含字段值。

### 文件布局

```
credentials/
├── credentials-index.json       # 槽位元数据
├── credentials.lock             # 读写锁
├── credentials.enc              # AES-256-GCM 密文
├── credentials.key              # 32 字节密钥
└── credentials-plaintext.json   # 仅显式明文后端
```

- 加密文件格式：1 字节版本 + 12 字节 nonce + AES-256-GCM 密文；
- 密钥首次使用时随机生成，Unix 下以 `0600` 创建；
- 钥匙串后端使用 service `samewave`，每个槽位一个条目；
- Unix 下凭据根目录 `0700`、文件 `0600`。

### 字段白名单

```rust
pub fn known_fields(platform: PlatformId) -> &'static [&'static str];
```

调用方只能保存白名单字段，不能把整条原始 `Cookie` 串写入 `fields`：

| 平台 | 必填 | 白名单位置 |
|---|---|---|
| 网易云 | `MUSIC_U` | `NETEASE_FIELDS` |
| 酷狗 | `token` | `KUGOU_FIELDS` |
| QQ | `uin` + 任一音乐票据 | `QQ_FIELDS` |

校验规则：

- 平台不能是 `Local`；
- `slot_id` / `method_id` 不能为空；
- `fields` 不能为空，所有字段名必须在白名单内，值不能为空；
- 字段名 + 值总长度不超过 32 KiB；
- 原始 `Cookie` 不在白名单内，会被拒绝。

### 接入状态

适配器目前仍在各自的 Cookie/token 文件中读写登录态；`CredentialStore` 已可用，
但尚未接管这些文件。迁移时应先导入旧会话，再切换读写路径，避免用户重新登录。

## `music_store::persist`

### `RepeatMode`

```rust
pub enum RepeatMode { Off, All, One }
```

与 `music_player::queue::RepeatMode` 的语义一一对应；`Default` 为 `Off`。

### `PlaybackSession`

```rust
pub struct PlaybackSession {
    pub version: u32,
    pub queue: Vec<Track>,
    pub current: Option<usize>,
    pub selected: Option<usize>,
    pub position_secs: u64,
    pub volume: f32,
    pub repeat: RepeatMode,
    pub shuffle: bool,
}
impl Default for PlaybackSession { .. }
```

- `current` 是当前曲目下标，`selected` 是播放队列中的选中行；
- `position_secs` 是上次播放位置（秒）；
- `version` 默认 `1`，读取到更高版本会报错而不是静默忽略；
- 只序列化 `Track` 元数据与播放设置，不含播放直链、Cookie 或账号凭据。

### 读写函数

```rust
pub fn default_session_path() -> Option<PathBuf>;
pub fn load_from(path: &Path) -> anyhow::Result<Option<PlaybackSession>>;
pub fn save_to(path: &Path, session: &PlaybackSession) -> anyhow::Result<()>;
pub fn clear(path: &Path) -> anyhow::Result<()>;
```

- `default_session_path` 返回 `~/.config/music-player/tui-session.json`；
- `load_from` 在文件不存在时返回 `Ok(None)`，JSON 损坏或版本过新时返回错误；
- `save_to` 先写同目录临时文件再 rename，Unix 下文件权限 `0600`，新建父目录
  `0700`；
- `clear` 删除文件，文件不存在时视为成功。

调用方（TUI）负责决定何时保存：启动恢复、运行中每 5 秒、退出时，以及空队列时
清理旧会话。
