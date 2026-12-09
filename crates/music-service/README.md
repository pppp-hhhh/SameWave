# music-service

聚合调度。把多个平台组合起来用，是 CLI、TUI 与将来 GUI 共用的业务层。

状态：✅ `aggregate` / `matcher` / `switch` / `migrate` / `session` 均已实现，
22 个单元测试。
公开 API 见 [docs/api/service.md](../../docs/api/service.md)。

## 模块

| 模块 | 职责 | 接入状态 |
|---|---|---|
| `aggregate.rs` | 按平台顺序并发搜索，单平台失败隔离，平台内去重 | CLI `play` / `media` 与 TUI 搜索/目录使用 |
| `matcher.rs` | 曲目归一化、歌手拆分、同一首歌打分与换源文案 | `switch` / `migrate` 与 CLI 主结果选择使用 |
| `switch.rs` | 探测目标、匹配候选、完整源优先、试听兜底、取流 | CLI `play` 与 TUI 播放使用 |
| `migrate.rs` | 读取源歌单全量曲目，逐首匹配，新建目标歌单并分批加歌 | API 已可用；CLI 尚无迁移命令 |
| `session.rs` | 并发巡检登录态，区分已登录/过期/匿名/检查失败 | API 已可用；CLI 仍走适配器会话模块 |

## aggregate

```rust
pub async fn search_all(
    platforms: &PlatformMap,
    order: &[PlatformId],
    query: &SearchQuery,
) -> Vec<PlatformSearchResult>;
```

- 结果按 `order` 返回；重复平台只查一次，未注册平台跳过；
- 每个平台内部按实体主键去重（曲目用 `source + source_id`）；
- 单平台错误保留在 `PlatformSearchResult::error()`，不会拖垮其他平台。

## matcher

```rust
pub fn normalize(input: &str) -> String;
pub fn artist_tokens(raw: &str) -> Vec<String>;
pub fn compare(target: &Track, candidate: &Track) -> Option<MatchScore>;
pub fn best_match(target: &Track, candidates: &[Track]) -> Option<(Track, MatchScore)>;
pub fn search_query(target: &Track) -> String;
pub fn describe_switch(from: PlatformId, to: PlatformId, score: MatchScore) -> String;
```

- 标题去空格与常见标点后比较，歌手串拆分排序，解决歌手顺序差异；
- 时长差超过 `DURATION_TOLERANCE_SECS`（5 秒）直接拒绝；
- 标题不沾边或歌手完全不重叠直接拒绝；
- `MatchScore::THRESHOLD` 为 40，达到阈值才算可接受的匹配；
- `best_match` 跳过同平台候选，因为换源的语义是去其他平台找。

## switch

```rust
pub async fn resolve_playable(
    platforms: &PlatformMap,
    target: &Track,
    candidates: &[Track],
    quality: Quality,
) -> Result<PlaybackResolution, SwitchError>;
```

- 先探测目标；目标完整可播时直接取流；
- 从请求音质开始逐档向下尝试；同一档位内目标优先，其余候选取匹配分最高的
  8 个、按分数降序；
- 平台静默降级时先记为兜底，继续寻找同档位的其他源；全部失败才降档；
- 全程没有完整源时按目标优先顺序尝试 `Preview` 作为试听兜底；
- `Unavailable` / `Unauthorized` 继续尝试更低档位，其他错误跳过该平台；
- `PlaybackResolution` 带 `probes`、`switched_from`、`score`，UI 可自行渲染过程；
- 本模块只返回数据，不打印终端输出。

## migrate

```rust
pub async fn migrate_playlist(
    platforms: &PlatformMap,
    source_platform: PlatformId,
    source_playlist_id: &str,
    options: &MigrationOptions,
) -> Result<MigrationReport, MigrationError>;
```

- `MigrationOptions::new` 默认 `dry_run = true`；
- dry-run 只搜索匹配并生成报告，不调用任何写接口；
- 正式执行时**只新建目标歌单**，不向已有歌单追加；
- 加歌按 `write_batch_size` 分批；中途失败保留已成功批次并在 `warnings` 中说明；
- 单首搜索失败记为 `SearchFailed`，不中断整张歌单。

## session

```rust
pub async fn inspect(platforms: &PlatformMap, order: &[PlatformId]) -> SessionSnapshot;
pub async fn inspect_one(
    platforms: &PlatformMap,
    platform: PlatformId,
) -> Result<PlatformStatus, String>;
```

- 并发检查，保持平台顺序，重复项只查一次；
- `PlatformStatus::LoggedOut` 为匿名，`Expired` 为过期，`Err` 为检查失败；
- `PlatformSession::summary()` 逐平台输出「已登录 / 匿名 / 过期 / 检查失败」；
- 本模块不读写凭据；凭据落盘由适配器或 `music-store` 负责。

## 依赖

`music-core`、`music-adapter`。
