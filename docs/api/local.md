# music-local

> 覆盖：本地目录扫描、音频标签、增量索引、本地库查询与播放列表导入导出。
> 代码：`crates/music-local/`
>
> [← API 索引](../API.md) · 相关：[music-core](core.md) · [music-player](player.md) · [music-cli](cli.md)

---

本地音乐与三平台聚合是并列支线：只依赖 `music-core`，不依赖 `music-adapter`，
不发起任何网络请求。本地曲目统一表示成 `PlatformId::Local` 的 `Track`，
`source_id` 是绝对路径字符串，因此可直接进入播放队列。

## `music_local::tag`

```rust
pub struct AudioMetadata {
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_secs: u32,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub genre: Option<String>,
}

pub struct CoverArt {
    pub mime: Option<String>,
    pub data: Vec<u8>,
}

pub fn read(path: &Path) -> anyhow::Result<AudioMetadata>;
pub fn read_cover(path: &Path) -> anyhow::Result<Option<CoverArt>>;
pub fn from_file_name(path: &Path) -> AudioMetadata;
pub fn duration(metadata: &AudioMetadata) -> std::time::Duration;
```

- `read` 使用 `lofty` 统一解析 ID3v1/ID3v2、FLAC Vorbis Comment、MP4 atom 与 OGG；
  标签缺失或损坏时回退到文件名「歌手 - 歌名」，不阻塞目录扫描；
- `read_cover` 按需读取第一张内嵌封面，扫描索引时不复制图片；
- `from_file_name` 只做文件名推断，适合标签完全不可读时兜底。

## `music_local::scan`

```rust
pub const AUDIO_EXTENSIONS: &[&str];

pub struct ScanOptions {
    pub follow_links: bool,
    pub include_hidden: bool,
}
impl Default for ScanOptions { .. }

pub struct FileStamp {
    pub file_size: u64,
    pub modified_ms: u64,
}

pub fn is_audio_file(path: &Path) -> bool;
pub fn file_stamp(path: &Path) -> anyhow::Result<FileStamp>;
pub fn collect_audio_files(root: &Path, options: ScanOptions) -> anyhow::Result<Vec<PathBuf>>;
pub fn collect_from_roots(roots: &[PathBuf], options: ScanOptions) -> anyhow::Result<Vec<PathBuf>>;
```

默认不跟随符号链接、跳过隐藏项以及 `node_modules` / `target` / VCS 目录。
根路径可以是目录或单个音频文件。

## `music_local::library`

```rust
pub struct LocalTrack {
    pub track: Track,
    pub path: PathBuf,
    pub file_stamp: FileStamp,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub genre: Option<String>,
}
impl LocalTrack {
    pub fn new(path: PathBuf, file_stamp: FileStamp, metadata: AudioMetadata) -> Self;
    pub fn key(&self) -> String;
    pub fn title(&self) -> &str;
    pub fn artist_names(&self) -> String;
    pub fn display_artist(&self) -> String;
    pub fn album(&self) -> Option<&str>;
    pub fn duration_secs(&self) -> u32;
}

pub struct ScanReport { pub scanned, added, updated, unchanged, removed, errors }
pub struct ScanError { pub path: PathBuf, pub message: String }

pub struct LocalLibrary { .. }
impl LocalLibrary {
    pub fn new() -> Self;
    pub fn load(path: &Path) -> anyhow::Result<Self>;
    pub fn load_default() -> anyhow::Result<Self>;
    pub fn index_path(&self) -> Option<&Path>;
    pub fn set_index_path(&mut self, path: Option<PathBuf>);
    pub fn roots(&self) -> &[PathBuf];
    pub fn tracks(&self) -> &[LocalTrack];
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
    pub fn save(&self) -> anyhow::Result<()>;
    pub fn save_to(&self, path: &Path) -> anyhow::Result<()>;
    pub fn scan(&mut self, roots: &[PathBuf]) -> anyhow::Result<ScanReport>;
    pub fn search(&self, keyword: &str, limit: usize) -> Vec<&LocalTrack>;
    pub fn find_by_path(&self, path: &Path) -> Option<&LocalTrack>;
    pub fn by_album(&self, album: &str) -> Vec<&LocalTrack>;
    pub fn by_artist(&self, artist: &str) -> Vec<&LocalTrack>;
    pub fn grouped_by_album(&self) -> BTreeMap<String, Vec<&LocalTrack>>;
    pub fn grouped_by_artist(&self) -> BTreeMap<String, Vec<&LocalTrack>>;
}

pub fn default_index_path() -> Option<PathBuf>;
```

- 默认索引：`~/.config/music-player/local-library.json`，可用 `MUSIC_LOCAL_INDEX`
  环境变量覆盖；
- `scan` 只重新解析新增或 `(大小, 修改时间)` 变化的文件；删除的文件会从索引移除；
- `search` 对标题、歌手、专辑、路径做大小写不敏感匹配，空格分词后要求全部命中；
- `save_to` 使用临时文件 + rename，Unix 下文件权限 `0600`、新建父目录 `0700`；
- 索引只保存元数据、路径与文件戳，不保存音频内容、播放直链或账号凭据。

## `music_local::import_export`

```rust
pub enum PlaylistFormat { M3u, M3u8, PlainText }
impl PlaylistFormat { pub fn label(self) -> &'static str }

pub struct PlaylistEntry {
    pub path: Option<PathBuf>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub duration_secs: Option<u32>,
}

pub struct ImportedPlaylist {
    pub format: PlaylistFormat,
    pub entries: Vec<PlaylistEntry>,
    pub warnings: Vec<String>,
}

pub struct ResolvedImport<'a> {
    pub tracks: Vec<&'a LocalTrack>,
    pub missing: Vec<PlaylistEntry>,
}

pub struct ExportReport { pub written: usize, pub skipped: usize }

pub fn import(path: &Path) -> anyhow::Result<ImportedPlaylist>;
pub fn parse_m3u(text: &str, base_dir: &Path) -> ImportedPlaylist;
pub fn parse_plain_text(text: &str, base_dir: &Path) -> ImportedPlaylist;
pub fn resolve<'a>(playlist: &ImportedPlaylist, library: &'a LocalLibrary) -> ResolvedImport<'a>;
pub fn export(path: &Path, tracks: &[Track]) -> anyhow::Result<ExportReport>;
pub fn export_m3u(path: &Path, tracks: &[Track]) -> anyhow::Result<ExportReport>;
pub fn export_plain_text(path: &Path, tracks: &[Track]) -> anyhow::Result<ExportReport>;
```

- 导入 M3U/M3U8 时相对路径按播放列表文件所在目录解析；网络 URL 会跳过并记录 warning；
- 纯文本优先把存在或绝对路径的行当文件路径，其余按「歌手 - 歌名」匹配本地库；
- 导出只写路径引用，不复制音频；非本地曲目计入 `skipped`；
- 扩展名 `.m3u` / `.m3u8` 写 M3U/M3U8，其他扩展名按纯文本导出。

## 本地播放链路

```
LocalLibrary::scan(roots)
  └─> scan::collect_from_roots
        └─> tag::read (lofty)
              └─> LocalTrack { Track(source=Local, source_id=abs_path), path, stamp }

samewave local play <target>
  ├─ target 是文件 -> tag::read + LocalTrack::new
  └─ target 是关键词 -> LocalLibrary::search
        └─> AudioPlayer::load_file(track.key(), path, duration)
              └─> 音频线程读盘 -> rodio 解码

TUI: samewave（无参数）-> F 打开本地库
  └─> LocalLibrary::load(default_index_path)
        ├─> o 选择目录 -> 后台 LocalLibrary::scan + save
        │     └─> 完成后刷新列表，保留当前过滤条件
        └─> / 过滤标题 / 歌手 / 专辑 / 路径
              └─> Enter -> AudioPlayer::load_file（不探测、不换源、不联网）
```

无音频设备时播放器走显式降级时间轴，CLI 会打印 warning；不会伪造播放成功。
本地曲目进入普通播放队列后，`n` / `b`、循环、随机与会话恢复同样适用；恢复后
按 `Space` 会直接重新读盘并回到上次位置。TUI 的目录选择只负责选择根目录，
实际递归扫描与增量索引仍由 `music-local` 的 `LocalLibrary::scan` 完成；CLI 的
`samewave local scan` 继续保留，便于脚本化调用。
