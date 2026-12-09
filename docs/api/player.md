# music-player

> 覆盖：播放队列、歌词时间轴、10 段均衡器、音频播放线程与播放快照。
> 代码：`crates/music-player/`
>
> [← API 索引](../API.md) · 相关：[music-core](core.md) · [music-cli](cli.md)

---

播放内核与平台无关：只消费 `music_core::Track`、`PlayUrl` 与 `Lyric`，
不调用任何 adapter 方法。

## `music_player::equalizer`

### 常量

```rust
pub const BAND_COUNT: usize;
pub const BAND_FREQUENCIES_HZ: [f32; BAND_COUNT];
pub const MIN_GAIN_DB: f32;
pub const MAX_GAIN_DB: f32;
pub const MIN_PREAMP_DB: f32;
pub const MAX_PREAMP_DB: f32;
```

频段为 31 / 62 / 125 / 250 / 500 Hz 与 1 / 2 / 4 / 8 / 16 kHz。
单段增益与前级增益的公开范围均为 -12 dB ~ +12 dB。

### `EqualizerPreset`

```rust
pub enum EqualizerPreset {
    Flat, Pop, Rock, Classical, Vocal, Bass, Treble,
}
impl EqualizerPreset {
    pub const ALL: [Self; 7];
    pub fn label(self) -> &'static str;
    pub fn gains_db(self) -> [f32; BAND_COUNT];
}
```

### `EqualizerSettings`

```rust
pub struct EqualizerSettings { .. }
impl EqualizerSettings {
    pub const fn disabled() -> Self;
    pub fn preset(preset: EqualizerPreset) -> Self;
    pub fn with_enabled(self, enabled: bool) -> Self;
    pub fn with_preamp_db(self, preamp_db: f32) -> Self;
    pub fn with_gain_db(self, band: usize, gain_db: f32) -> Self;
    pub fn with_gains_db(self, gains_db: [f32; BAND_COUNT]) -> Self;
    pub fn is_enabled(self) -> bool;
    pub fn preamp_db(self) -> f32;
    pub fn gains_db(self) -> [f32; BAND_COUNT];
    pub fn gain_db(self, band: usize) -> Option<f32>;
}
```

默认值关闭均衡器。构造器会把增益钳位到公开范围；`NaN` 按 0 dB 处理，
越界的频段索引在 `with_gain_db` 中被忽略。

### `EqualizerHandle`

```rust
pub struct EqualizerHandle { .. }
impl EqualizerHandle {
    pub fn new(settings: EqualizerSettings) -> Self;
    pub fn set(&self, settings: EqualizerSettings);
    pub fn settings(&self) -> EqualizerSettings;
}
```

可克隆、跨线程共享。参数通过原子版本快照发布，音频回调不获取系统互斥锁；
播放中更新会在下一个 PCM 块生效。

### `EqualizerProcessor`

```rust
pub struct EqualizerProcessor { .. }
impl EqualizerProcessor {
    pub fn new(channels: usize, sample_rate: u32) -> Self;
    pub fn process(&mut self, samples: &mut [i16], settings: &EqualizerSettings);
    pub fn reset(&mut self);
}
```

有状态的多声道处理器。`process` 接受交错 `i16` PCM，可在任意块边界调用；
声道轮转跨块保留，输出始终钳位到 `i16` 范围。滤波器使用 RBJ cookbook
peaking EQ，每个声道独立维护 biquad 状态。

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
    pub fn revision(&self) -> u64;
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
    pub fn move_item(&mut self, from: usize, to: usize) -> bool;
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

- `push` 在空队列时自动选中第一首；`insert_next` 把曲目插到当前“下一首播放”
  队列的末尾，连续调用保持先点先播。
- `revision` 在队列内容或当前项变化时递增，供界面缓存共享快照，避免每次重绘深拷贝。
- `move_item` 手动重排队列并同步当前索引；成功后返回 `true`。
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
    pub fn set_equalizer(&self, settings: EqualizerSettings);
    pub fn equalizer(&self) -> EqualizerSettings;
    pub fn snapshot(&self) -> PlaybackSnapshot;
}
```

`OutputStream` / `Sink` 不是 `Send`，因此音频设备在独立线程中创建，
UI 线程只通过命令通道控制并读取快照。解码运行在独立的 `music-decode`
线程，产物写入 `ringbuf` 的 SPSC PCM 环形缓冲；rodio 的输出线程只从环里
消费 `i16` 样本，不做网络 I/O。

`RingSource` 在取出每个 PCM 块后先应用 10 段均衡器，再交给 rodio。
`set_equalizer` 只发布原子参数，不停止 Sink、不重建解码线程；默认参数为
关闭状态，因此未开启音效时不改变原始 PCM。

### 播放策略

- 真实直链：按 `PlayUrl` 的 `referer` / `user_agent` 做 HTTP Range 流式读取，
  取到第一批音频数据后立即交给 symphonia 解码，不再等待整首下载。**不写磁盘**，
  也不跨曲目复用，单曲仍受 128 MB 上限保护。
- 缓冲：PCM 环容量约 4 秒音频；首播预解码 400ms 后启动输出。播放中环空时
  标记 underrun 并暂停输出，水位恢复到 800ms 后继续；连续 underrun 会把恢复
  水位逐级抬高到 2 秒，稳定 30 秒后回落。
- 跳转：丢弃旧 PCM 环，由解码线程调用 symphonia 的精确 seek 并重新预填充；
  收到新的 `Ready` 后重建 `Sink`。暂停中 seek 保持暂停。`HttpRangeReader`
  把实际字节长度报告给 symphonia，服务端不支持 Range 时退化为重新请求并丢弃前缀。
- 解码取消：切歌或停止会设置取消标志，旧解码线程在下一次读取时退出，
  不会继续占用旧连接。
- 本地文件：`load_file` 直接打开本地文件并报告真实字节长度，同样支持跳转，
  不读入整首内存，也不复制或转存音频；文件缺失/超限/解码失败时 `state = Error`。
- 无音频设备：同样降级为本地时间轴，并在 `warning` 中说明原因。
- 播放结束：解码线程标记 `producer_done`，环形缓冲耗尽且 `Sink` 为空后
  `state = Finished`，由上层决定下一首或重播。
- 进度：由播放器按墙钟维护并写入 `PlaybackSnapshot`，不依赖 `Sink::get_pos()`；
  预缓冲与 rebuffer 期间进度冻结。
