# music-service

> 覆盖：并发聚合搜索、同一首歌匹配、换源解析、歌单迁移、账号会话巡检。
> 代码：`crates/music-service/src/{aggregate,matcher,switch,migrate,session}.rs`
>
> [← API 索引](../API.md) · 相关：[music-core](core.md) · [music-adapter](adapter.md) · [music-cli](cli.md)

---

与平台无关的聚合调度层。CLI 的 `play` / `media` 与 TUI 搜索、目录、播放已经
使用 `aggregate` 与 `switch`；`migrate` 已接入 CLI `samewave migrate`，默认
dry-run，`--execute` 才写入；`session` 仍作为库 API 提供。

## `music_service::aggregate`

### `PlatformSearchResult`

```rust
pub struct PlatformSearchResult {
    pub platform: PlatformId,
    pub result: Result<Vec<SearchHit>, PlatformError>,
}

impl PlatformSearchResult {
    pub fn hits(&self) -> Option<&[SearchHit]>;
    pub fn error(&self) -> Option<&PlatformError>;
}
```

### `search_all`

```rust
pub async fn search_all(
    platforms: &PlatformMap,
    order: &[PlatformId],
    query: &SearchQuery,
) -> Vec<PlatformSearchResult>;
```

- 按 `order` 给出的顺序并发调用各平台 `Platform::search`；
- 同一平台在 `order` 中重复出现时只查询一次；
- 注册表里没有的平台直接跳过，不伪造结果；
- 每个平台内部去重：曲目按 `Track::key()`，专辑/歌手/歌单/MV/歌词按各自
  `source + id`；
- 单个平台失败只写入该平台的 `Err`，其他平台结果照常返回。

返回的 `Vec` 顺序与 `order` 中的去重顺序一致，调用方可直接按顺序渲染。

## `music_service::matcher`

跨平台「同一首歌」匹配。国内平台普遍不暴露 ISRC，因此使用标题 + 歌手 + 时长的
模糊匹配；匹配规则与 `music-adapter` 的搜索文本工具相互独立。

```rust
pub const DURATION_TOLERANCE_SECS: u32 = 5;

pub struct MatchScore(pub u32);
impl MatchScore {
    pub const THRESHOLD: u32 = 40;
    pub fn is_accept(self) -> bool;
}

pub fn normalize(input: &str) -> String;
pub fn artist_tokens(raw: &str) -> Vec<String>;
pub fn compare(target: &Track, candidate: &Track) -> Option<MatchScore>;
pub fn best_match(target: &Track, candidates: &[Track]) -> Option<(Track, MatchScore)>;
pub fn search_query(target: &Track) -> String;
pub fn describe_switch(from: PlatformId, to: PlatformId, score: MatchScore) -> String;
```

| 函数 | 说明 |
|---|---|
| `normalize` | 去掉空白与常见标点、转小写 |
| `artist_tokens` | 按 `/ & 、 , ; \|` 等分隔符拆分歌手，排序去重 |
| `compare` | 比较两首歌；`None` 表示明确不是同一首 |
| `best_match` | 在候选中找最高分的跨平台匹配 |
| `search_query` | 构造「标题 + 主歌手」搜索词 |
| `describe_switch` | 生成换源提示文案 |

两道硬门槛：时长差超过 5 秒、标题完全不沾边、歌手完全不重叠时直接返回
`None`。达到 `MatchScore::THRESHOLD` 才算可接受的匹配。

## `music_service::switch`

### 记录类型

```rust
pub struct ProbeRecord {
    pub track: Track,
    pub score: Option<MatchScore>,
    pub result: Result<Availability, String>,
}

impl ProbeRecord {
    pub fn availability(&self) -> Option<&Availability>;
    pub fn error(&self) -> Option<&str>;
}

pub struct PlaybackResolution {
    pub target: Track,
    pub target_availability: Availability,
    pub track: Track,
    pub play_url: PlayUrl,
    pub availability: Availability,
    pub switched_from: Option<PlatformId>,
    pub score: Option<MatchScore>,
    pub probes: Vec<ProbeRecord>,
}

impl PlaybackResolution {
    pub fn is_preview(&self) -> bool;
    pub fn switch_note(&self) -> Option<String>;
}
```

### `SwitchError`

```rust
pub enum SwitchError {
    MissingPlatform { platform: PlatformId },
    NoPlayableSource { title: String },
    PlayUrl { platform: PlatformId, error: PlatformError },
}
```

### `resolve_playable`

```rust
pub async fn resolve_playable(
    platforms: &PlatformMap,
    target: &Track,
    candidates: &[Track],
    quality: Quality,
) -> Result<PlaybackResolution, SwitchError>;
```

流程：

1. 先 `probe` 目标曲目并记录；
2. 筛选其他平台的候选：`matcher::compare` 达到阈值、按 `source_id` 去重、
   按匹配分降序（同分按曲目主键升序），最多取前 8 个；
3. 从请求音质开始逐档向下尝试；每个档位内目标曲目排第一，其余候选按匹配分排序；
4. 每个候选只 `probe` 一次；`Playable` 时按当前档位调用 `Platform::play_url`；
5. 平台返回的 `PlayUrl.quality` 低于当前档位时记作兜底候选，继续尝试同档位
   的其他平台；所有平台都降级后才进入下一档；
6. 任一平台实际返回当前档位或更高档位时立即选中；
7. 全程没有完整源时，按目标优先、候选匹配分顺序尝试 `Preview` 试听；
8. `Unavailable` / `Unauthorized` 会继续尝试更低档位，其他取流错误会跳过该平台。

- `target_availability` 在探测本身失败时记为
  `Availability::Unavailable { reason: 错误文本 }`；
- `switched_from` 只在最终曲目与目标不是同一主键时设置；
- `probes` 按探测顺序记录目标与所有已尝试候选，`score` 对目标为 `None`；
- `is_preview()` 判断最终 `availability` 是否为 `Preview`；
- `switch_note()` 生成「从 A 换到 B（分数）」与试听兜底的可读提示；
- `play_url.quality` 始终是平台实际返回的档位，可能低于请求档位；
- 本模块不输出终端文本，CLI/TUI 自行决定展示方式。

## `music_service::migrate`

### `MigrationOptions`

```rust
pub struct MigrationOptions {
    pub target_platform: PlatformId,
    pub playlist_name: Option<String>,
    pub private: bool,
    pub dry_run: bool,
    pub search_limit: usize,
    pub write_batch_size: usize,
}

impl MigrationOptions {
    pub fn new(target_platform: PlatformId) -> Self;
}
```

`MigrationOptions::new` 默认：

| 字段 | 默认值 |
|---|---|
| `playlist_name` | `None`（正式执行时使用「源歌单名（迁移）」） |
| `private` | `false` |
| `dry_run` | `true` |
| `search_limit` | `5`（实际至少 3） |
| `write_batch_size` | `50` |

### 结论与报告

```rust
pub enum MigrationItemStatus {
    Matched,
    LowConfidence,
    Missing,
    SearchFailed,
}

pub struct MigrationItem {
    pub source: Track,
    pub candidate: Option<Track>,
    pub score: Option<MatchScore>,
    pub status: MigrationItemStatus,
    pub error: Option<String>,
}

impl MigrationItem {
    pub fn is_writable(&self) -> bool;
}

pub struct MigrationReport {
    pub source_playlist: Playlist,
    pub target_platform: PlatformId,
    pub dry_run: bool,
    pub items: Vec<MigrationItem>,
    pub target_playlist: Option<Playlist>,
    pub added_tracks: usize,
    pub warnings: Vec<String>,
}

impl MigrationReport {
    pub fn matched(&self) -> usize;
    pub fn low_confidence(&self) -> usize;
    pub fn missing(&self) -> usize;
    pub fn failed(&self) -> usize;
}
```

- `Matched`：匹配分达到阈值，正式执行时可写入；
- `LowConfidence`：找到相似曲目但分数不足，只供人工确认；
- `Missing`：目标平台没有相似曲目；
- `SearchFailed`：目标平台搜索请求失败，`error` 记录错误文本。

### `MigrationError` 与 `migrate_playlist`

```rust
pub enum MigrationError {
    MissingPlatform { platform: PlatformId },
    Platform {
        platform: PlatformId,
        action: &'static str,
        error: PlatformError,
    },
    WriteUnsupported { platform: PlatformId },
}

pub async fn migrate_playlist(
    platforms: &PlatformMap,
    source_platform: PlatformId,
    source_playlist_id: &str,
    options: &MigrationOptions,
) -> Result<MigrationReport, MigrationError>;
```

行为：

- 通过 `Platform::playlist_detail_with_tracks` 读取源歌单全量曲目；
- 逐首在目标平台搜索，取匹配分最高的曲目；
- 单首搜索失败记为 `SearchFailed`，不中断整张歌单；
- `dry_run = true` 时只生成报告，不创建歌单、不加歌；
- 正式执行前校验目标平台 `capabilities().playlist_write`，不支持则返回
  `WriteUnsupported`；
- 只新建目标歌单，不向已有歌单追加；
- 加歌按 `write_batch_size` 分批；中途失败时保留已成功批次，把失败写入
  `warnings` 并结束写入；
- 没有达到阈值的曲目时，不创建空歌单，`target_playlist` 保持 `None`。

## `music_service::session`

```rust
pub struct PlatformSession {
    pub platform: PlatformId,
    pub status: Result<PlatformStatus, String>,
}

impl PlatformSession {
    pub fn is_logged_in(&self) -> bool;
    pub fn is_expired(&self) -> bool;
    pub fn is_anonymous(&self) -> bool;
    pub fn summary(&self) -> String;
}

pub struct SessionSnapshot {
    pub sessions: Vec<PlatformSession>,
}

impl SessionSnapshot {
    pub fn logged_in(&self) -> Vec<&PlatformSession>;
    pub fn expired(&self) -> Vec<&PlatformSession>;
    pub fn has_degraded(&self) -> bool;
}
```

```rust
pub async fn inspect(
    platforms: &PlatformMap,
    order: &[PlatformId],
) -> SessionSnapshot;

pub async fn inspect_one(
    platforms: &PlatformMap,
    platform: PlatformId,
) -> Result<PlatformStatus, String>;
```

- `inspect` 并发检查、保持顺序、重复平台只查一次；
- `LoggedIn { account, vip }` 为已登录，`LoggedOut` 为匿名，`Expired` 为过期；
- `Platform::status` 返回的 `Err` 记为检查失败，`summary()` 明确写出
  「检查失败，已降级到匿名」；
- `is_anonymous()` 对匿名、过期、检查失败都返回 `true`，表示不能使用登录能力；
- `has_degraded()` 只要存在非已登录平台就返回 `true`；
- `inspect_one` 未注册平台返回错误文本，不伪造 `LoggedOut`；
- 本模块不读写凭据，只读取适配器已加载的登录态。
