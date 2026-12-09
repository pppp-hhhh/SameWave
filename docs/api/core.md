# music-core

> 覆盖：统一领域模型（曲目、搜索、专辑/歌手/MV 详情、歌词、评论、电台、榜单、账户）与 `Platform` trait、错误、状态。
> 代码：`crates/music-core/`
>
> [← API 索引](../API.md) · 相关：[music-service](service.md) · [music-adapter](adapter.md) · [music-cli](cli.md)

---

## `music_core::model::platform`

### `PlatformId`

```rust
pub enum PlatformId { Netease, Kugou, QQ, Local }
```

| 方法 | 签名 | 说明 |
|---|---|---|
| `as_str` | `fn(self) -> &'static str` | 返回 `"netease"` / `"kugou"` / `"qq"` / `"local"` |
| `display_name` | `fn(self) -> &'static str` | 返回中文名 |
| `all` | `fn() -> [PlatformId; 3]` | 三个网络平台；不含 `Local`，避免适配器遍历本地来源 |
| `is_local` | `fn(self) -> bool` | 是否为本地文件来源 |

实现了 `Display` 与 `FromStr`，`FromStr` 接受 `netease|163|wy|网易云`、`kugou|kg|酷狗`、`qq|tx|qqmusic|qq音乐`、`local|file|本地|本地音乐`。

### `Quality`

```rust
pub enum Quality { Low128, High320, Flac, Flac24Bit, HiRes }
```

| 方法 | 签名 | 说明 |
|---|---|---|
| `as_str` | `fn(self) -> &'static str` | `"128k"` / `"320k"` / `"flac"` / `"flac24bit"` / `"hires"` |
| `parse` | `fn(&str) -> Option<Quality>` | 兼容别名（如 `lossless` → `Flac`） |
| `all` | `fn() -> [Quality; 5]` | 全部档位 |

派生 `PartialOrd` / `Ord`，按音质从低到高排序。

## `music_core::model::track`

### `Track`

```rust
pub struct Track {
    pub source: PlatformId,
    pub source_id: String,
    pub title: String,
    pub artists: Vec<Artist>,
    pub album: Option<String>,
    /// 平台内专辑 id；缺失时不能按名字猜专辑。
    pub album_id: Option<String>,
    pub duration_secs: u32,
    pub cover_url: Option<String>,
    pub credits: Credits,
}
```

| 方法 | 签名 | 说明 |
|---|---|---|
| `artist_names` | `fn(&self) -> String` | 歌手用 `/` 连接 |
| `key` | `fn(&self) -> String` | `"netease:186016"` 形式的稳定标识 |

### `Credits`

```rust
pub struct Credits {
    pub lyricists: Vec<String>,
    pub composers: Vec<String>,
    pub arrangers: Vec<String>,
}
```

词曲编信息。能拿到就填，拿不到保持空；`summary()` 返回
`"作词 方文山 / 作曲 周杰伦"` 形式的单行摘要。

### `Artist`

```rust
pub struct Artist {
    pub name: String,
    /// 平台内歌手 id；缺失时不能按名字猜歌手。
    pub artist_id: Option<String>,
}
impl Artist {
    pub fn new(name: impl Into<String>) -> Self;
    pub fn with_id(name: impl Into<String>, artist_id: Option<String>) -> Self;
}
```

`album_id` / `artist_id` 由三个平台在映射搜索结果时填入，用于桌面端播放条
载入真实专辑队列与打开歌手页；本地曲目保持 `None`。

### `Availability`

```rust
pub enum Availability {
    Playable,
    Preview { seconds: u32 },
    Unavailable { reason: String },
    NeedsAccount { hint: String },
}
```

| 方法 | 签名 | 说明 |
|---|---|---|
| `is_playable` | `fn(&self) -> bool` | 仅 `Playable` 为真 |
| `is_at_least_preview` | `fn(&self) -> bool` | `Playable` 或 `Preview` |
| `describe` | `fn(&self) -> String` | 人类可读描述 |

### `PlayUrl`

```rust
pub struct PlayUrl {
    pub url: String,
    pub quality: Quality,
    pub expires_in: Option<u64>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
}
```

## `music_core::model::search`

### `SearchCategory`

```rust
pub enum SearchCategory { Song, Album, Artist, Playlist, Mv, Lyric }
```

| 方法 | 签名 | 说明 |
|---|---|---|
| `as_str` | `fn(self) -> &'static str` | `"song"` 等 |
| `display_name` | `fn(self) -> &'static str` | 中文名 |
| `parse` | `fn(&str) -> Option<Self>` | 兼容 `singer` / `special` / `视频` 等别名 |
| `all` | `fn() -> [SearchCategory; 6]` | 全部分类 |

### `SearchQuery`

```rust
pub struct SearchQuery {
    pub keyword: String,
    pub category: SearchCategory,
    pub limit: usize,
}
impl SearchQuery {
    pub fn new(keyword: impl Into<String>, category: SearchCategory, limit: usize) -> Self;
}
```

### `SearchHit`

```rust
pub enum SearchHit {
    Track(Track),
    Album(Album),
    Artist(ArtistItem),
    Playlist(Playlist),
    Mv(MvItem),
    Lyric(LyricHit),
}
```

| 方法 | 签名 | 说明 |
|---|---|---|
| `source` | `fn(&self) -> PlatformId` | 结果所属平台 |
| `category` | `fn(&self) -> SearchCategory` | 结果类型 |
| `display_line` | `fn(&self) -> String` | 单行展示文本 |

## `music_core::model::entity`

```rust
pub struct Album      { source, album_id, title, artists, cover_url, song_count: Option<u32> }
pub struct ArtistItem { source, artist_id, name, cover_url }
pub struct Playlist   { source, playlist_id, title, creator: Option<String>, cover_url, track_count: Option<u32> }
pub struct PlaylistDetail {
    playlist: Playlist, description: Option<String>, tags: Vec<String>,
    subscribed: bool, is_private: bool, creator_id: Option<String>,
    play_count: Option<u64>, track_ids: Vec<String>, tracks: Vec<Track>,
}
pub struct MvItem     { source, mv_id, title, artists, cover_url, duration_secs }
pub struct LyricHit   { source, song_id, title, artists, snippet: Option<String> }
```

（字段完整类型见源码；`source` 均为 `PlatformId`。）

`PlaylistDetail::tracks` 只是详情接口附带的预览；完整顺序以 `track_ids`
为准。需要通过 `PlaylistDetail` 的调用方应把这两个字段分开使用。
`LyricHit::snippet` 是平台返回的歌词命中片段，未返回时为空；
`SearchHit::display_line()` 会在有片段时追加截断后的展示文本。

## `music_core::model::mv`

```rust
pub struct MvDetail {
    pub mv: MvItem,
    pub description: Option<String>,
    pub publish_date: Option<String>,
    pub play_count: Option<u64>,
    pub subscribed_count: Option<u64>,
    pub share_count: Option<u64>,
    pub comment_count: Option<u64>,
    pub qualities: Vec<MvQuality>,
}

pub struct MvQuality {
    pub br: u32,          // 240 / 480 / 720 / 1080，表示视频清晰度
    pub size: Option<u64>, // 文件大小（字节）
}

pub struct MvPlayUrl {
    pub url: String,
    pub br: u32,
    pub size: Option<u64>,
    pub expires_in: Option<u64>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
}
```

`MvDetail` 在搜索命中的 `MvItem` 上补充简介、发行日期、互动数据与可选清晰度。
`MvPlayUrl` 与音频 `PlayUrl` 分开：MV 的 `br` 是视频清晰度而不是音乐音质档位。
直链短时效，不能持久化。

## `music_core::model::album`

```rust
pub struct AlbumDetail {
    pub album: Album,
    pub aliases: Vec<String>,
    pub description: Option<String>,
    pub publish_time_ms: Option<u64>,
    pub company: Option<String>,
    pub tracks: Vec<Track>,
}
```

专辑详情把搜索命中的精简 `Album` 与完整曲目放在一起；`tracks` 按专辑内顺序排列。

## `music_core::model::artist`

```rust
pub struct ArtistDetail {
    pub artist: ArtistItem,
    pub aliases: Vec<String>,
    pub description: Option<String>,
    pub followed: bool,
    pub music_count: Option<u32>,
    pub album_count: Option<u32>,
    pub mv_count: Option<u32>,
    pub hot_songs: Vec<Track>,
    pub hot_songs_more: bool,
    pub albums: Vec<Album>,
    pub albums_more: bool,
}
```

`hot_songs` 通常最多 50 首；`hot_songs_more` / `albums_more` 表示上游还有下一页，
不能把这两个列表当成歌手的全部作品。

## `music_core::model::lyric`

```rust
pub enum LyricKind { Line, Syllable }

pub struct Syllable {
    pub offset_ms: u64,     // 相对本行起始
    pub duration_ms: u32,
    pub text: String,
}

pub struct LyricLine {
    pub time_ms: u64,
    pub duration_ms: Option<u32>,
    pub text: String,
    pub syllables: Vec<Syllable>,   // 行级歌词为空
}

pub struct Lyric {
    pub kind: LyricKind,
    pub lines: Vec<LyricLine>,
    pub translated: Vec<LyricLine>,
    pub romanized: Vec<LyricLine>,
}

impl Lyric {
    pub fn empty() -> Self;
    pub fn is_empty(&self) -> bool;
}
```

## `music_core::model::{comment, radio, rank, account}`

```rust
pub struct Comment {
    source, comment_id, target_id, user_name, avatar_url,
    content, liked_count: u32, time_ms: u64,
    reply_to: Option<String>, attached: Option<Artist>,
}

pub enum CommentSort { Hot, New }

pub struct Radio        { source, radio_id, name, host: Option<String>, cover_url, program_count: Option<u32>, description }
pub struct RadioProgram { source, program_id, radio_id, title, duration_secs, cover_url, main_track: Option<Artist>, time_ms }
pub struct RankingBoard { source, board_id, name, cover_url, description, update_frequency: Option<String>, tracks: Vec<Track> }
pub struct Account      { source, user_id, nickname, avatar_url, vip: VipStatus, playlist_count, liked_count, followed_artist_count }

pub enum VipStatus { None, Vip, Unknown }
impl VipStatus { pub fn can_access_high_quality(&self) -> bool }
```

## `music_core::model::login`

登录入口与账号槽位只描述元数据，不携带密码、验证码、Cookie 或 token。

```rust
pub enum LoginMethodKind {
    QrCodePage,
    QrCodeImage,
    ImportedCookie,
    MobilePassword,
    MobileCaptcha,
    EmailPassword,
    ExternalOAuth,
}

pub enum LoginMethodStatus { Available, Planned, Unavailable }

pub struct LoginMethod {
    pub id: &'static str,
    pub platform: PlatformId,
    pub kind: LoginMethodKind,
    pub label: &'static str,
    pub status: LoginMethodStatus,
    pub note: &'static str,
}

pub struct AccountSlot {
    pub slot_id: String,
    pub platform: PlatformId,
    pub method_id: String,
    pub label: String,
    pub active: bool,
}
```

| 方法 | 签名 | 说明 |
|---|---|---|
| `LoginMethodKind::label` | `fn(self) -> &'static str` | 交互形态的中文名 |
| `LoginMethodStatus::label` | `fn(self) -> &'static str` | `可用` / `规划中` / `不可用` |
| `LoginMethodStatus::is_available` | `fn(self) -> bool` | 仅 `Available` 为真 |
| `LoginMethod::is_available` | `fn(self) -> bool` | 该入口是否能执行 |
| `AccountSlot::default_for` | `fn(PlatformId, impl Into<String>) -> Self` | 现有单账号文件的 `default` 槽位 |

- `LoginMethod::id` 是稳定标识，用于 CLI `--method` 和持久化槽位；`label`
  只用于展示。
- `Available` 必须有真实执行器；`Planned` 只表示接口已预留，上层不得启动
  假流程，`Unavailable` 表示平台或当前环境不支持。
- `AccountSlot` 为多账号存储预留 `platform + method_id + slot_id` 隔离键。
  当前凭据仍按平台单会话保存，`slot_id = "default"` 对应现有文件；真正多账号
  需要等 `music-store` 的凭据层接入。

## `music_core::platform`

### `Platform` trait

```rust
#[async_trait]
pub trait Platform: Send + Sync {
    fn id(&self) -> PlatformId;
    fn category_support(&self) -> Vec<PlatformCategorySupport>;
    fn capabilities(&self) -> PlatformCapabilities;
    fn login_methods(&self) -> Vec<LoginMethod>;
    async fn status(&self) -> Result<PlatformStatus, PlatformError>;
    async fn account(&self) -> Result<Account, PlatformError>;
    async fn search(&self, query: &SearchQuery) -> Result<Vec<SearchHit>, PlatformError>;
    async fn song_detail(&self, track: &Track) -> Result<Track, PlatformError>;
    async fn album_detail(&self, album_id: &str) -> Result<AlbumDetail, PlatformError>;
    async fn artist_detail(&self, artist_id: &str) -> Result<ArtistDetail, PlatformError>;
    async fn mv_detail(&self, mv_id: &str) -> Result<MvDetail, PlatformError>;
    async fn mv_play_url(&self, mv_id: &str, br: u32) -> Result<MvPlayUrl, PlatformError>;
    async fn probe(&self, track: &Track) -> Result<Availability, PlatformError>;
    async fn play_url(&self, track: &Track, quality: Quality) -> Result<PlayUrl, PlatformError>;
    async fn lyric(&self, track: &Track) -> Result<Lyric, PlatformError>;
    async fn comments(
        &self,
        track: &Track,
        sort: CommentSort,
        limit: usize,
    ) -> Result<Vec<Comment>, PlatformError>;
    async fn similar_songs(
        &self,
        track: &Track,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError>;
    async fn search_playlists(
        &self,
        keyword: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError>;
    async fn playlist_detail(&self, playlist_id: &str) -> Result<PlaylistDetail, PlatformError>;
    async fn playlist_tracks(
        &self,
        playlist_id: &str,
        offset: usize,
        limit: Option<usize>,
    ) -> Result<Vec<Track>, PlatformError>;
    async fn playlist_detail_with_tracks(
        &self,
        playlist_id: &str,
    ) -> Result<(PlaylistDetail, Vec<Track>), PlatformError>;
    async fn my_playlists(
        &self,
        limit: Option<usize>,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError>;
    async fn playlist_square(
        &self,
        cat: &str,
        order: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError>;
    async fn toplist(&self) -> Result<Vec<Playlist>, PlatformError>;
    async fn liked_song_ids(&self) -> Result<Vec<String>, PlatformError>;
    async fn liked_songs(
        &self,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError>;
    async fn set_track_liked(
        &self,
        track_id: &str,
        liked: bool,
    ) -> Result<(), PlatformError>;
    async fn listening_history(&self, limit: usize) -> Result<Vec<Track>, PlatformError>;
    async fn cloud_tracks(&self, limit: usize) -> Result<Vec<Track>, PlatformError>;
    async fn followed_artists(
        &self,
        page: usize,
    ) -> Result<(Vec<ArtistItem>, bool), PlatformError>;
    async fn daily_recommendations(&self, limit: usize) -> Result<Vec<Track>, PlatformError>;
    async fn personal_fm(&self, limit: usize) -> Result<Vec<Track>, PlatformError>;
    async fn recommended_playlists(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError>;
    async fn radios(&self, limit: usize) -> Result<Vec<Radio>, PlatformError>;
    async fn radio_tracks(
        &self,
        radio_id: &str,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError>;
    async fn podcasts(&self, limit: usize) -> Result<Vec<Radio>, PlatformError>;
    async fn podcast_tracks(
        &self,
        podcast_id: &str,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError>;
    async fn search_suggestions(
        &self,
        keyword: &str,
        limit: usize,
    ) -> Result<Vec<String>, PlatformError>;
    async fn hot_searches(&self, limit: usize) -> Result<Vec<String>, PlatformError>;
}
```

| 方法 | 参数 | 返回 | 语义 |
|---|---|---|---|
| `id` | — | `PlatformId` | 平台标识 |
| `category_support` | — | `Vec<PlatformCategorySupport>` | 支持的分类及其参数映射 |
| `capabilities` | — | `PlatformCapabilities` | 可选能力表，默认全部关闭；界面在进入功能前预检 |
| `login_methods` | — | `Vec<LoginMethod>` | 该平台声明的登录入口；默认空列表，只返回元数据 |
| `status` | — | `Result<PlatformStatus, _>` | 登录状态 |
| `account` | — | `Result<Account, _>` | 当前账号资料、会员与统计；未登录返回 `Unauthorized` |
| `search` | `&SearchQuery` | `Result<Vec<SearchHit>, _>` | 按分类搜索 |
| `song_detail` | `&Track` | `Result<Track, _>` | 补全单曲详情；未接入的平台默认返回 `NotImplemented` |
| `album_detail` | `&str` | `Result<AlbumDetail, _>` | 专辑详情与曲目；默认 `NotImplemented` |
| `artist_detail` | `&str` | `Result<ArtistDetail, _>` | 歌手详情、热门歌曲与专辑；默认 `NotImplemented` |
| `mv_detail` | `&str` | `Result<MvDetail, _>` | MV 详情与可用清晰度；默认 `NotImplemented` |
| `mv_play_url` | `&str`, `u32` | `Result<MvPlayUrl, _>` | 按 240/480/720/1080 取 MV 短时效直链；默认 `NotImplemented` |
| `probe` | `&Track` | `Result<Availability, _>` | 探测能否播放 |
| `play_url` | `&Track`, `Quality` | `Result<PlayUrl, _>` | 取直链（短时效） |
| `lyric` | `&Track` | `Result<Lyric, _>` | 取歌词；未接入的平台默认返回 `NotImplemented` |
| `comments` | `&Track`, `CommentSort`, `usize` | `Result<Vec<Comment>, _>` | 取热门/最新评论；默认 `NotImplemented` |
| `similar_songs` | `&Track`, `usize` | `Result<Vec<Track>, _>` | 取相似歌曲；默认 `NotImplemented` |
| `search_playlists` | `&str`, `usize`, `usize` | `Result<Vec<Playlist>, _>` | 搜索歌单；默认 `NotImplemented` |
| `playlist_detail` | `&str` | `Result<PlaylistDetail, _>` | 歌单详情；`tracks` 只能是详情预览 |
| `playlist_tracks` | `&str`, `usize`, `Option<usize>` | `Result<Vec<Track>, _>` | 按原顺序取歌单曲目；`limit=None` 取全量 |
| `playlist_detail_with_tracks` | `&str` | `Result<(PlaylistDetail, Vec<Track>), _>` | 详情与全量曲目一次返回，供 TUI 打开歌单 |
| `my_playlists` | `Option<usize>`, `usize` | `Result<Vec<Playlist>, _>` | 当前账号歌单；`limit=None` 自动翻页 |
| `playlist_square` | `&str`, `&str`, `usize`, `usize` | `Result<Vec<Playlist>, _>` | 歌单广场；`cat/order` 的平台语义由实现决定 |
| `toplist` | — | `Result<Vec<Playlist>, _>` | 官方榜单列表；默认 `NotImplemented` |
| `liked_song_ids` | — | `Result<Vec<String>, _>` | “我喜欢的音乐”完整歌曲 id，供 TUI 红心状态使用 |
| `liked_songs` | `usize`, `usize` | `Result<Vec<Track>, _>` | 按收藏顺序分页读取喜欢列表 |
| `set_track_liked` | `&str`, `bool` | `Result<(), _>` | 设置/取消单曲红心；需要登录与 CSRF |
| `listening_history` | `usize` | `Result<Vec<Track>, _>` | 账号听歌历史；未接入的平台明确返回 `NotImplemented` |
| `cloud_tracks` | `usize` | `Result<Vec<Track>, _>` | 账号云盘曲目；未接入的平台明确返回 `NotImplemented` |
| `followed_artists` | `usize` | `Result<(Vec<ArtistItem>, bool), _>` | 关注歌手分页；第二个值表示是否还有下一页 |
| `daily_recommendations` | `usize` | `Result<Vec<Track>, _>` | 账号级每日推荐；未登录返回 `Unauthorized` |
| `personal_fm` | `usize` | `Result<Vec<Track>, _>` | 私人 FM；未登录返回 `Unauthorized` |
| `recommended_playlists` | `usize`, `usize` | `Result<Vec<Playlist>, _>` | 首页推荐歌单；`offset` 作用于推荐流游标 |
| `radios` | `usize` | `Result<Vec<Radio>, _>` | 电台列表 |
| `radio_tracks` | `&str`, `usize` | `Result<Vec<Track>, _>` | 音乐电台曲目 |
| `podcasts` | `usize` | `Result<Vec<Radio>, _>` | 长音频/播客列表；默认 `NotImplemented` |
| `podcast_tracks` | `&str`, `usize` | `Result<Vec<Track>, _>` | 长音频节目；默认 `NotImplemented` |
| `search_suggestions` | `&str`, `usize` | `Result<Vec<String>, _>` | 输入联想 |
| `hot_searches` | `usize` | `Result<Vec<String>, _>` | 热搜词 |

`song_detail`、`album_detail`、`artist_detail`、`mv_detail`、`mv_play_url`、
`lyric`、`comments`、`similar_songs`、歌单读取、听歌历史、云盘、关注歌手与
推荐/电台/建议方法都有默认实现，因此现有平台无需为了新增能力而补空函数。
当前网易云网页版实现了账号资料、喜欢列表、红心写操作、单曲、专辑、歌手、MV 详情
与 MV 取流、歌词、评论、相似歌曲、歌单读写、搜索建议与每日推荐；QQ 社区 Web 实现了账号资料、
单曲/专辑/歌手详情、歌词、评论读写、相似歌曲、歌单读写、红心、榜单、歌单广场与
推荐歌单、每日推荐、私人 FM、音乐电台、搜索建议、长音频播客、热搜、MV 详情与播放、
手机 QQ/微信登录与票据续期；酷狗实现了账号资料、歌单读写、专辑/歌手/MV 详情、
每日推荐、私人 FM、听歌历史、云盘与关注歌手等社区网关能力。
酷狗的喜欢列表与红心写操作尚未接入，不会被伪装成空结果。

### `PlatformCapabilities`

```rust
pub struct PlatformCapabilities {
    pub playlist_search: bool,
    pub my_playlists: bool,
    pub playlist_square: bool,
    pub toplist: bool,
    pub playlist_write: bool,
    pub album_detail: bool,
    pub artist_detail: bool,
    pub mv_detail: bool,
    pub daily_recommendations: bool,
    pub liked_songs: bool,
    pub liked_write: bool,
    pub listening_history: bool,
    pub cloud_tracks: bool,
    pub followed_artists: bool,
}

impl PlatformCapabilities {
    pub const fn read_only_playlists() -> Self;
}
```

默认实现全部为 `false`。`read_only_playlists()` 打开歌单搜索与“我的歌单”。
实际能力：网易云网页版除听歌历史、云盘与关注歌手外均为 `true`；酷狗使用完整歌单
能力并打开每日推荐、听歌历史、云盘与关注歌手，喜欢列表仍为 `false`；QQ 在
`read_only_playlists()` 基础上打开 `playlist_square`、`toplist`、`playlist_write`、
`liked_songs`、`liked_write`、`album_detail`、`artist_detail`、`mv_detail` 与
`daily_recommendations`。未声明的能力由桌面端与 TUI 在打开前提示，而不是执行后
依赖 `NotImplemented`。

`login_methods` 与 `capabilities` 一样由平台显式声明。CLI 的
`--list-methods` 和 TUI 的两级登录选择器都读这份表；按 `id` 路由到真实执行器，
`Planned` / `Unavailable` 只展示并拒绝执行。

### `PlatformError`

```rust
pub enum PlatformError {
    Network       { platform: PlatformId, message: String },
    Unauthorized  { platform: PlatformId },
    BadResponse   { platform: PlatformId, message: String },
    RiskControl   { platform: PlatformId, message: String },
    Config        { platform: PlatformId, message: String },
    Unavailable   { platform: PlatformId, reason: String },
    UnsupportedCategory { platform: PlatformId, category: SearchCategory },
    NotImplemented { platform: PlatformId, feature: &'static str },
}

impl PlatformError {
    pub fn network(platform: PlatformId, message: impl Display) -> Self;
    pub fn bad_response(platform: PlatformId, message: impl Display) -> Self;
    pub fn config(platform: PlatformId, message: impl Display) -> Self;
    pub fn unavailable(platform: PlatformId, reason: impl Display) -> Self;
}
```

`Config` 表示本地配置或签名材料有误，请求未通过平台校验；它不同于
`RiskControl`（风控/设备验证）和 `Unauthorized`（登录态问题）。

`Unavailable` 表示平台明确返回“当前端无版权 / 需要 VIP 或购买 / 无播放地址”等
业务不可播状态；它不是网络故障，也不是响应格式错误。调用方通常应先看
`probe()` 的 `Availability`，跳过探测直接取流时才更容易遇到它。

### `PlatformStatus`

```rust
pub enum PlatformStatus {
    LoggedOut,
    LoggedIn { account: String, vip: bool },
    Expired,
}
impl PlatformStatus {
    pub fn is_logged_in(&self) -> bool;
    pub fn describe(&self) -> String;   // LoggedOut 返回空串
}
```

### `PlatformCategorySupport`

```rust
pub struct PlatformCategorySupport {
    pub category: SearchCategory,
    pub platform_param: &'static str,   // 如 "1"（网易云）、"song"（酷狗）、"0"（QQ）
    pub note: &'static str,             // 接口路径或说明
}
impl PlatformCategorySupport {
    pub fn new(category: SearchCategory, platform_param: &'static str, note: &'static str) -> Self;
}
```

