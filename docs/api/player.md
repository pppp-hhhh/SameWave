# music-player

> 覆盖：播放队列、歌词时间轴、音频播放线程与播放快照。
> 代码：`crates/music-player/`
>
> [← API 索引](../API.md) · 相关：[music-core](core.md) · [music-cli](cli.md)

---

播放内核与平台无关：只消费 `music_core::Track`、`PlayUrl` 与 `Lyric`，
不调用任何 adapter 方法。`equalizer.rs` 仍是骨架，尚未导出可用 API。

## `music_player::queue`

### `RepeatMode`

```rust
pub enum RepeatMode { Off, All, One }
impl RepeatMode {
    pub fn label(self) -> &'static str;
    pub fn next(self) -> Self;
}
```

### `PlayQueue`

```rust
pub struct PlayQueue { .. }
impl PlayQueue {
    pub fn new() -> Self;
    pub fn items(&self) -> &[Track];
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
    pub fn current_index(&self) -> Option<usize>;
    pub fn current(&self) -> Option<&Track>;
    pub fn repeat(&self) -> RepeatMode;
    pub fn set_repeat(&mut self, repeat: RepeatMode);
    pub fn cycle_repeat(&mut self) -> RepeatMode;
    pub fn shuffle(&self) -> bool;
    pub fn set_shuffle(&mut self, shuffle: bool);
    pub fn toggle_shuffle(&mut self) -> bool;
    pub fn push(&mut self, track: Track) -> usize;
    pub fn insert_next(&mut self, track: Track) -> usize;
    pub fn remove(&mut self, index: usize) -> Option<Track>;
    pub fn clear(&mut self);
    pub fn replace_all(&mut self, tracks: Vec<Track>);
    pub fn restore(
        items: Vec<Track>,
        current: Option<usize>,
        repeat: RepeatMode,
        shuffle: bool,
    ) -> Self;
    pub fn select(&mut self, key: &str) -> Option<usize>;
    pub fn replace_current(&mut self, track: Track) -> bool;
    pub fn next_index(&self) -> Option<usize>;
    pub fn next(&mut self) -> Option<&Track>;
    pub fn prev_index(&self) -> Option<usize>;
    pub fn prev(&mut self) -> Option<&Track>;
}
```

- `push` 在空队列时自动选中第一首；`insert_next` 插到当前曲目之后。
- `restore` 从持久化会话恢复完整队列；越界的当前项会被丢弃。
- `replace_all` 用新曲目整体替换队列并选中第一首，保留循环与随机设置；
  空输入等价于清空。
- `select` 使用 `Track::key()`（`source:source_id`）。
- `replace_current` 用于换源后保持队列位置不变。
- 随机模式只影响 `next`，`prev` 仍按列表顺序回退。

## `music_player::lyric_sync`

### `LyricCursor`

```rust
pub struct LyricCursor { .. }
impl LyricCursor {
    pub fn new(lyric: Lyric) -> Self;
    pub fn lyric(&self) -> &Lyric;
    pub fn is_empty(&self) -> bool;
    pub fn offset_ms(&self) -> i64;
    pub fn set_offset_ms(&mut self, offset_ms: i64);
    pub fn nudge_offset_ms(&mut self, delta_ms: i64);
    pub fn line_index_at(&self, elapsed: Duration) -> Option<usize>;
    pub fn line_at(&self, elapsed: Duration) -> Option<&LyricLine>;
    pub fn translated_at(&self, elapsed: Duration) -> Option<&LyricLine>;
    pub fn romanized_at(&self, elapsed: Duration) -> Option<&LyricLine>;
    pub fn line_progress(&self, elapsed: Duration) -> f32;
    pub fn visible_syllables(&self, elapsed: Duration) -> usize;
}
```

行定位使用二分查找。偏移只作用于运行时，不写回 `Lyric`。
`line_progress` 返回当前行进度（0.0~1.0），`visible_syllables` 用于逐字高亮。

## `music_player::play`

### `PlaybackState`

```rust
pub enum PlaybackState { Idle, Loading, Playing, Paused, Finished, Error }
impl PlaybackState { pub fn label(self) -> &'static str }
```

### `PlaybackSnapshot`

```rust
pub struct PlaybackSnapshot {
    pub track_key: Option<String>,
    pub state: PlaybackState,
    pub position: Duration,
    pub duration: Duration,
    pub volume: f32,
    pub simulated: bool,
    pub warning: Option<String>,
    pub error: Option<String>,
}
```

### `AudioPlayer`

```rust
pub struct AudioPlayer { .. }
impl AudioPlayer {
    pub fn new() -> Self;
    pub fn load(&self, track_key: impl Into<String>, url: PlayUrl, duration: Duration);
    pub fn load_file(
        &self,
        track_key: impl Into<String>,
        path: impl Into<PathBuf>,
        duration: Duration,
    );
    pub fn play(&self);
    pub fn pause(&self);
    pub fn toggle(&self);
    pub fn stop(&self);
    pub fn seek(&self, position: Duration);
    pub fn set_volume(&self, volume: f32);
    pub fn snapshot(&self) -> PlaybackSnapshot;
}
```

`OutputStream` / `Sink` 不是 `Send`，因此音频设备与解码都在独立线程中创建，
UI 线程只通过命令通道控制并读取快照。

### 播放策略

- 真实直链：按 `PlayUrl` 的 `referer` / `user_agent` 下载到内存（上限 128 MB），
  交给 rodio + symphonia 解码。**不写磁盘**，也不跨曲目复用。
- 本地文件：`load_file` 在音频线程中读取本地路径到内存，同样交给 rodio 解码，
  不复制或转存音频；文件缺失/超限/解码失败时 `state = Error`。
- 无音频设备：同样降级为本地时间轴，并在 `warning` 中说明原因。
- 播放结束：`state = Finished`，由上层决定下一首或重播。
