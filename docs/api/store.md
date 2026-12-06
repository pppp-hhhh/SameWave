# music-store

> 覆盖：TUI 播放会话快照的读写与权限控制。
> 代码：`crates/music-store/src/persist.rs`
>
> [← API 索引](../API.md) · 相关：[music-core](core.md) · [music-player](player.md) · [music-cli](cli.md)

---

本地状态层。当前只有 `persist` 可用；`config` 与 `credential` 仍是骨架，
不在本文档的公开 API 范围内。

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

## 多账号槽位预留

`music_core::AccountSlot` 已定义 `platform + method_id + slot_id` 的逻辑隔离
键，现有会话文件对应每个平台的 `slot_id = "default"`。`credential` 仍是骨架，
当前不会读写槽位，也不会同时保存同一平台的多个账号；接入多账号前，登录执行器
继续复用平台单会话。凭据字段只允许留在 `music-store` 的凭据实现中，不写入
`persist` 的播放快照。
