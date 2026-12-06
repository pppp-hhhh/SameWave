# music-player

播放内核。**与平台无关** —— 拿到 `PlayUrl` 与 `Lyric` 之后，三家的音频和歌词
在这一层眼里没有区别。

状态：⚠️ 部分实现。`queue` / `lyric_sync` / `play` 已可用，`equalizer` 仍是骨架。
公开 API 见 [docs/api/player.md](../../docs/api/player.md)。

## 职责

1. 加载 `PlayUrl`、解码、播放控制；
2. 管理播放队列；
3. 歌词时间轴同步；
4. 音效与响度处理（尚未实现）。

## 模块

| 文件 | 状态 | 职责 |
|---|---|---|
| `play.rs` | ✅ | 独立音频线程；网络直链或本地文件读入内存、rodio 解码、play/pause/seek/volume、播放快照 |
| `queue.rs` | ✅ | 队列增删、选中、下一首/上一首、循环模式、随机播放、会话恢复 |
| `lyric_sync.rs` | ✅ | 二分定位当前行、翻译/罗马音、行进度、逐字可见数、偏移校正 |
| `equalizer.rs` | 🔲 骨架 | EQ、响度归一化、淡入淡出、变速、gapless |

## 音频后端

- `rodio 0.19` + `symphonia-all`：覆盖 MP3、FLAC、AAC/MP4（QQ 的 128k/320k）、Vorbis、WAV；
- `reqwest blocking`：按 `PlayUrl.referer` / `user_agent` 下载直链，单曲上限 128 MB；
- 下载内容只在内存中用于解码，不写磁盘，不跨曲目复用。
- `AudioPlayer::load_file`：本地音乐直接读入内存后解码，不把文件转存或复制。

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

`music-core`。外部：`rodio`、`symphonia`（由 rodio 引入）、`reqwest`、`rand`、`tracing`。
