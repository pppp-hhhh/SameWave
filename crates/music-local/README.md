# music-local

本地音乐库。播放自己的音频文件，不涉及任何平台接口 —— 这是**风险最低**的一条路。

状态：✅ 完整。公开 API 见 [docs/api/local.md](../../docs/api/local.md)。

## 为什么单独成一条支线

它不依赖 `music-adapter`，与三平台聚合是并列关系：

```
music-core
   ├── music-local      ← 本地文件
   └── music-adapter    ← 在线平台
```

## 模块

| 文件 | 职责 |
|---|---|
| `scan.rs` | 递归扫描、常见音频扩展名过滤、跳过隐藏/构建目录、文件戳 |
| `tag.rs` | `lofty` 标签解析（ID3 / Vorbis Comment / MP4 atom / OGG），内嵌封面按需读取 |
| `library.rs` | 本地库索引、增量更新、搜索、按专辑/歌手分组、JSON 持久化 |
| `import_export.rs` | M3U / M3U8 / 纯文本导入导出，导入时按路径或元数据匹配本地库 |

## 已支持

- 格式：MP3、FLAC、M4A/M4B、AAC、OGG/Opus、WAV、APE、WV、AIFF、ALAC、
  WMA、TAK、DSF/DFF；
- 标签：ID3v1/ID3v2、FLAC Vorbis Comment、MP4 atom、OGG Vorbis Comment；
- 回退：标签缺失或损坏时用文件名「歌手 - 歌名」推断；
- 增量：按 `(文件大小, 修改时间)` 跳过未变文件，只解析新增/变更文件；
- 搜索：标题、歌手、专辑、路径模糊匹配；
- 播放：本地曲目统一成 `PlatformId::Local` 的 `Track`，交给
  `music_player::AudioPlayer::load_file` 直接读盘解码；
- TUI：`F` 打开本地库，`/` 过滤，Enter 直接播放、`a` 入队；TUI 只读索引，
  目录扫描仍由 `music local scan` 完成；
- 播放列表：M3U/M3U8 与纯文本导入导出，只写引用，不复制音频。

## 索引文件

默认路径：`~/.config/music-player/local-library.json`，可用 `MUSIC_LOCAL_INDEX`
覆盖。索引只包含曲目元数据、绝对路径与文件戳，不保存音频内容、播放直链或
账号凭据。写入采用临时文件 + rename；Unix 下文件权限 `0600`、新建父目录 `0700`。

## 统一模型

本地曲目采用 `PlatformId::Local`：

```rust
use music_core::PlatformId;

Track {
    source: PlatformId::Local,
    source_id: "/Users/me/Music/周杰伦 - 晴天.flac".into(),
    // ...
}
```

`PlatformId::all()` 仍只返回三个网络平台，避免 adapter 注册表把本地来源当成
在线适配器遍历。

## 依赖

`music-core`。外部依赖：`lofty`（标签）、`walkdir`（递归扫描）、`serde` /
`serde_json`（索引持久化）、`anyhow`、`tracing`。
