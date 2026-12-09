# music-player

播放内核。**与平台无关** —— 拿到 `PlayUrl` 与 `Lyric` 之后，三家的音频和歌词
在这一层眼里没有区别。

状态：⚠️ 部分实现。`queue` / `lyric_sync` / `play` 已可用；`equalizer` 已实现
10 段均衡器，响度归一化、淡入淡出、变速与 gapless 仍在规划中。
公开 API 见 [docs/api/player.md](../../docs/api/player.md)。

## 职责

1. 加载 `PlayUrl`、解码、播放控制；
2. 管理播放队列；
3. 歌词时间轴同步；
4. 10 段均衡器与实时音效参数。

## 模块

| 文件 | 状态 | 职责 |
|---|---|---|
| `play.rs` | ✅ | 独立音频线程 + 独立解码线程；网络直链 HTTP Range 流式解码、本地文件直接解码、PCM 环形缓冲、play/pause/seek/volume、播放快照 |
| `queue.rs` | ✅ | 队列增删、下一首插队（FIFO）、手动重排、选中、循环模式、随机播放、会话恢复 |
| `lyric_sync.rs` | ✅ | 二分定位当前行、翻译/罗马音、行进度、逐字可见数、偏移校正 |
| `equalizer.rs` | ✅ | 10 段 RBJ peaking EQ、7 个预设、前级增益、实时参数；响度归一化/淡入淡出/变速/gapless 未实现 |

## 音频后端

- `rodio 0.19` + `symphonia 0.5`（开启 `opt-simd`）：覆盖 MP3、FLAC、
  AAC/MP4（QQ 的 128k/320k）、Vorbis、WAV；
- `reqwest blocking`：按 `PlayUrl.referer` / `user_agent` 直接读取直链；
  顺序播放不等待整首下载，跳转时用 HTTP Range 重新定位；
- 解码器拿到的 `MediaSource::byte_len` 是真实长度，因此 FLAC/MP4 的
  精确定位可用；服务端不支持 Range 时退化为丢弃前缀，仍保持定位语义；
- 音频不写磁盘，不跨曲目复用，单曲仍受 128 MB 上限保护；
- `AudioPlayer::load_file`：本地音乐直接打开文件解码，不读入整首内存，也不
  复制或转存。

## 解码流水线

```text
HTTP Range / 本地文件读取
        ↓  （独立 music-decode 线程）
symphonia 解码为 i16 PCM
        ↓  （ringbuf SPSC 环形缓冲，约 4 秒容量）
10 段 EQ（RingSource 内按 PCM 块处理）
        ↓
rodio Sink / 音频输出线程只消费 PCM
```

- 音频回调不做网络 I/O、不加锁、不分配内存；网络抖动不会阻塞输出线程；
- 首播先预解码 400ms 音频再启动输出，避免刚点播放就 underrun；
- 播放中环空时标记 underrun，暂停输出并等水位恢复到 800ms 再继续；
  连续 underrun 会把恢复水位逐步抬高到 2 秒，稳定 30 秒后回落；
- seek 不再调用 `Sink::try_seek`：丢弃旧环、由解码线程重新定位并预填充，
  收到新的 `Ready` 后再重建 `Sink`；暂停中 seek 保持暂停；
- 切歌或 seek 会设置取消标志，旧解码线程在下一次读取时退出。

## 均衡器

- 31 Hz ~ 16 kHz 共 10 段，使用 peaking biquad，每声道独立滤波器状态；
- 内置平直、流行、摇滚、古典、人声、低音、高音 7 个预设；
- 单段增益与前级增益均限制在 -12 dB ~ +12 dB，输出显式钳位到 `i16` 范围；
- `EqualizerHandle` 用原子快照发布参数，播放中调用
  `AudioPlayer::set_equalizer` 会在下一个 PCM 块生效；
- 处理位于 `RingSource` 从环形缓冲取出一块 PCM 之后、交给 rodio 之前，
  不参与网络 I/O，也不改变解码线程。

## 优雅降级

| 场景 | 行为 |
|---|---|
| 没有音频设备 | 降级本地时间轴，`warning` 说明原因 |
| 真实直链取流/解码失败 | `state = Error`，错误交给上层 UI 展示 |

降级时间轴不是“假装成功”的静默兜底：UI 必须显示降级标记与原因。

## 关键约束

- **直链短时效**：`PlayUrl.expires_in` 到期后必须请上层重新取流，不能复用；
- **失败重试**：播放 403 时通知上层刷新，而不是自己反复重试同一个 URL；
- **不发起平台请求**：本层只消费 `PlayUrl` 与 `Lyric`，不调用任何 adapter 方法；
- **不持久化音频**：下载仅用于本次解码。

## 依赖

`music-core`。外部：`rodio`、`symphonia`、`ringbuf`、`reqwest`、`rand`、`tracing`。
