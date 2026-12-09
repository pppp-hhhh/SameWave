# 网易云音乐适配器

> 覆盖：`music_adapter::netease` 的参数构造与 `netease::web` 网页版真实接入。
> 代码：`crates/music-adapter/src/netease/`
>
> [← API 索引](../API.md) · 相关：[adapter](adapter.md) · [酷狗](kugou.md) · [QQ](qq.md)

---

## `music_adapter::netease::web`

网页版真实接入，CLI 默认使用它。只需要用户自己的网页 Cookie，
不需要 appId、私钥或 accessToken。

```rust
pub struct NeteaseWebConfig {
    pub base_url: String,           // 默认 https://music.163.com
    pub login_base_url: String,     // 默认 https://music.163.com/login
    pub login_api_base_url: String, // 默认 https://interface.music.163.com
    pub login_user_agent: String,   // 默认 NeteaseMusicDesktop/3.0.18
    pub user_agent: String,
    pub cookie_file: Option<PathBuf>,
    pub initial_cookie: Option<String>,
}

impl NeteaseWebConfig {
    pub fn from_env() -> Self;
    pub fn new(base_url: impl Into<String>, cookie_file: Option<PathBuf>) -> Self;
    pub fn with_initial_cookie(self, cookie: impl Into<String>) -> Self;
    pub fn with_login_api_base_url(self, base_url: impl Into<String>) -> Self;
    pub fn with_login_user_agent(self, user_agent: impl Into<String>) -> Self;
}

pub struct NeteaseWebPlatform { .. }
impl NeteaseWebPlatform {
    pub fn new(config: NeteaseWebConfig) -> Result<Self, PlatformError>;
    pub fn from_env() -> Result<Self, PlatformError>;
    pub fn from_cookie(cookie: impl Into<String>) -> Result<Self, PlatformError>;
    pub fn auth_summary(&self) -> &'static str;
    pub fn cookie_count(&self) -> usize;
    pub fn save_session(&self) -> Result<(), PlatformError>;
    pub fn clear_session(&self) -> Result<Option<PathBuf>, PlatformError>;
    pub async fn account(&self) -> Result<Account, PlatformError>;
    pub async fn liked_song_ids(&self) -> Result<Vec<String>, PlatformError>;
    pub async fn liked_songs(
        &self,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError>;
    pub async fn set_track_liked(
        &self,
        track_id: &str,
        liked: bool,
    ) -> Result<(), PlatformError>;
    pub async fn daily_recommendations(&self, limit: usize) -> Result<Vec<Track>, PlatformError>;
    pub async fn song(&self, song_id: &str) -> Result<Track, PlatformError>;
    pub async fn album_detail(&self, album_id: &str) -> Result<AlbumDetail, PlatformError>;
    pub async fn artist_detail(&self, artist_id: &str) -> Result<ArtistDetail, PlatformError>;
    pub async fn mv_detail(&self, mv_id: &str) -> Result<MvDetail, PlatformError>;
    pub async fn mv_play_url(&self, mv_id: &str, br: u32) -> Result<MvPlayUrl, PlatformError>;
    pub async fn lyric(&self, song_id: &str) -> Result<Lyric, PlatformError>;
    pub async fn playlist_detail(&self, playlist_id: &str) -> Result<PlaylistDetail, PlatformError>;
    pub async fn playlist_tracks(
        &self,
        playlist_id: &str,
        offset: usize,
        limit: Option<usize>,
    ) -> Result<Vec<Track>, PlatformError>;
    pub async fn playlist_detail_with_tracks(
        &self,
        playlist_id: &str,
    ) -> Result<(PlaylistDetail, Vec<Track>), PlatformError>;
    pub async fn my_playlists(
        &self,
        limit: Option<usize>,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError>;
    pub async fn playlist_square(
        &self,
        cat: &str,
        order: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError>;
    pub async fn search_playlists(
        &self,
        keyword: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError>;
    pub async fn search_suggestions(
        &self,
        keyword: &str,
        limit: usize,
    ) -> Result<Vec<String>, PlatformError>;
    pub async fn toplist(&self) -> Result<Vec<Playlist>, PlatformError>;
    pub async fn create_playlist(&self, name: &str, private: bool) -> Result<Playlist, PlatformError>;
    pub async fn rename_playlist(&self, playlist_id: &str, name: &str) -> Result<(), PlatformError>;
    pub async fn set_playlist_desc(&self, playlist_id: &str, desc: &str) -> Result<(), PlatformError>;
    pub async fn set_playlist_tags(
        &self,
        playlist_id: &str,
        tags: &[String],
    ) -> Result<(), PlatformError>;
    pub async fn add_playlist_tracks(
        &self,
        playlist_id: &str,
        track_ids: &[String],
    ) -> Result<(), PlatformError>;
    pub async fn del_playlist_tracks(
        &self,
        playlist_id: &str,
        track_ids: &[String],
    ) -> Result<(), PlatformError>;
    pub async fn remove_playlist(&self, playlist_id: &str) -> Result<(), PlatformError>;
    pub async fn set_playlist_subscribed(
        &self,
        playlist_id: &str,
        subscribed: bool,
    ) -> Result<(), PlatformError>;
    pub async fn login_with_qr<F, G>(
        &self,
        on_qr: F,
        on_status: G,
    ) -> Result<(), PlatformError>
    where
        F: FnMut(&str),
        G: FnMut(&str);
    pub async fn login_with_cellphone_password(
        &self,
        phone: &str,
        country_code: &str,
        password: &str,
    ) -> Result<PlatformStatus, PlatformError>;
    pub async fn login_with_cellphone_captcha(
        &self,
        phone: &str,
        country_code: &str,
        captcha: &str,
    ) -> Result<PlatformStatus, PlatformError>;
    pub async fn login_with_email_password(
        &self,
        email: &str,
        password: &str,
    ) -> Result<PlatformStatus, PlatformError>;
    pub async fn send_login_captcha(
        &self,
        phone: &str,
        country_code: &str,
    ) -> Result<(), PlatformError>;
}
```

`Platform` 能力：

`from_cookie()` 用显式 Cookie 构造临时平台，不会合并旧 Cookie 文件；
`status()` 确认 `LoggedIn` 后再调用 `save_session()`，失败的导入不会覆盖
已有会话。`clear_session()` 只删除本地文件。

`capabilities()` 打开歌单搜索/我的歌单/广场/榜单/写操作、专辑详情、歌手详情、
MV 详情、每日推荐、喜欢列表与红心写操作；听歌历史、云盘与关注歌手保持关闭，
桌面端会显示能力边界而不是发假请求。

| 方法 | 网页接口 | 说明 |
|---|---|---|
| `status` | `GET /api/nuser/account/get` | `account=null` 为未登录；有旧 Cookie 但账号为空返回 `Expired` |
| `account` | `GET /api/nuser/account/get` + `GET /api/v1/user/detail/<uid>` + `GET /api/song/like/get` + `GET /api/artist/sublist` | 组合昵称、头像、会员、歌单数、喜欢数与关注歌手数；统计子请求失败时对应字段为 `None`，身份失败才报 `Unauthorized` |
| `liked_song_ids` | `GET /api/user/playlist` + `GET /api/v6/playlist/detail` | 优先读取 `specialType=5` 的“我喜欢的音乐”歌单 `trackIds`，顺序与网页播放器一致；找不到时回退 `GET /api/song/like/get?uid=<uid>` |
| `liked_songs` | 同上 + `GET /api/v3/song/detail` | 按喜欢歌单顺序分页，按 id 每批 200 首补全曲目 |
| `set_track_liked` | `POST /api/song/like` | 表单 `trackId`、`userid`、`like=true/false`、`csrf_token`；幂等 |
| `daily_recommendations` | `GET /api/v1/discovery/recommend/songs` | 取 `data.dailySongs`；账号级能力，未登录不请求上游 |
| `search` | `POST /api/cloudsearch/pc` | 六类搜索；数字 id |
| `search_suggestions` | `POST /api/search/suggest/web` | 匿名可用；表单 `s`；按歌曲/歌手/专辑/歌单展开为字符串并截断 |
| `song_detail` | `GET /api/v3/song/detail` | 按数字 id 补全标题、歌手、专辑、封面与时长 |
| `album_detail` | `GET /api/v1/album/<专辑 id>` | 返回专辑元数据、简介、发行信息与按顺序排列的曲目 |
| `artist_detail` | `GET /api/v1/artist/<歌手 id>` + `GET /api/artist/albums/<歌手 id>` | 返回歌手资料、最多 50 首热门歌曲与热门专辑 |
| `mv_detail` | `GET /api/v1/mv/detail?id=<MV id>` | 参数名是 `id`，不是社区文档常见的 `mvid`；返回简介、互动数据与 `brs` 清晰度列表 |
| `mv_play_url` | `GET /api/song/enhance/play/mv/url?id=<MV id>&r=<240/480/720/1080>` | 返回短时效 mp4 直链；同时检查顶层 `code` 与 `data.code`，空 URL 明确报 `Unavailable` |
| `probe` | `GET /api/song/enhance/player/url/v1` | 空 URL 映射为 `NeedsAccount` / `Unavailable` |
| `play_url` | 同上 | 直链短时效，`expi` 通常 1200 秒，不持久化 |
| `lyric` | `GET /api/song/lyric` | 行级 LRC + 翻译/罗马音；无歌词返回空 `Lyric` |
| `comments` | `GET /api/v1/resource/comments/R_SO_4_<歌曲 id>` | 同一响应含 `hotComments` 与 `comments`；热门列表不受 `limit` 约束，客户端截断 |
| `similar_songs` | `GET /api/v1/discovery/simiSong` | 参数名是 `songid`（不是 `id`）；上游可能多返回，客户端按 `limit` 截断 |
| `playlist_detail` | `GET /api/v6/playlist/detail` | `n=10&s=8` 只取元数据与预览；`trackIds` 完整 |
| `playlist_tracks` | `GET /api/v3/song/detail` | 按 `trackIds` 顺序分批取曲目，每批 200 个；网页版 `c` 参数实测 231 首可用、232 首返回 `code=400` |
| `my_playlists` | `GET /api/user/playlist` | 先取账户 uid；`limit=None` 自动翻页 |
| `search_playlists` | `POST /api/cloudsearch/pc` | `type=1000`，支持关键词与 offset |
| `playlist_square` | `GET /api/playlist/list` | `cat`、`order=hot`、`limit`、`offset`、`total=true`；网页上游 `order=new` 当前返回空 |
| `toplist` | `GET /api/toplist` | 榜单本身也是歌单，详情继续走 `playlist_detail` |
| `create_playlist` / `rename_playlist` / `set_playlist_desc` / `set_playlist_tags` | `/api/playlist/create`、`/update/name`、`/desc/update`、`/tags/update` | 写操作必须登录并携带 `csrf_token`；标签用 `;` 分隔 |
| `add_playlist_tracks` / `del_playlist_tracks` | `POST /api/playlist/manipulate/tracks` | `op=add/del`、`pid`、`trackIds=JSON`、`imme=true` |
| `remove_playlist` | `POST /api/playlist/remove` | 参数 `ids=JSON`；不是 `/playlist/delete` |
| `set_playlist_subscribed` | `POST /api/playlist/subscribe` / `unsubscribe` | 参数 `id` + `csrf_token` |
| `login_with_qr` | `interface.music.163.com` 的 `/api/login/qrcode/unikey` + `/client/login` | 表单 POST，`type=3`，二维码内容 `music.163.com/login?codekey=...` |
| `login_with_cellphone_password` | `POST /api/w/login/cellphone` | `type=1`、`phone`、`countrycode`、`password=<MD5>`、`remember=true` |
| `login_with_cellphone_captcha` | `POST /api/w/login/cellphone` | 同一端点，改传 `captcha`，不传 `password` |
| `login_with_email_password` | `POST /api/w/login` | `type=0`、`username`、`password=<MD5>`、`rememberLogin=true`；仅网易邮箱 |
| `send_login_captcha` | `POST /api/sms/captcha/sent` | `ctcode`、`cellphone`、`secrete=music_middleuser_pclogin` |

网页版使用数字 id。Cookie 默认保存在
`~/.config/music-player/netease-web-cookie.json`（Unix `0600`），
`Debug` 不打印 Cookie 值。歌单写操作要求 Cookie 同时包含 `MUSIC_U` 与
`__csrf`；缺失时直接返回错误。

CLI 的 `web-cookie` 登录方式使用 `netease::auth` 中的浏览器导入元数据：

```rust
pub const BROWSER_COOKIE_URL: &str = "https://music.163.com";
pub const BROWSER_COOKIE_ORIGINS: &[&str];
pub const BROWSER_COOKIE_REQUIRED_ANY: &[&[&str]]; // 至少满足一组，当前为 MUSIC_U
```

`BROWSER_COOKIE_URL` 用于提示用户登录的站点；`BROWSER_COOKIE_ORIGINS` 指定从浏览器
Cookie 数据库筛选的站点来源；`BROWSER_COOKIE_REQUIRED_ANY` 是本地完整性校验。
浏览器探测与读取由 CLI 层完成，适配器不直接访问浏览器数据。

手机号/邮箱登录前若 Cookie 中没有 `NMTID`，会先请求
`GET /api/nuser/account/get` 获取基础 Cookie；密码只在内存中计算 MD5。
登录返回 `-460` 时映射为 `RiskControl`，不重试、不绕过；`502` 表示账号或密码
错误。失败响应里的 JSON Cookie 不会合并，只有登录成功并复核状态后才保存。

环境变量：`NETEASE_WEB_BASE_URL`、`NETEASE_WEB_LOGIN_BASE_URL`、
`NETEASE_WEB_LOGIN_API_BASE_URL`、`NETEASE_WEB_LOGIN_USER_AGENT`、
`NETEASE_WEB_USER_AGENT`、`NETEASE_WEB_COOKIE`、`NETEASE_WEB_COOKIE_FILE`。

## `music_adapter::netease` 参数构造

顶层功能文件只提供端点常量与参数构造函数，真实请求在 `web/` 中完成。

```rust
pub const ID: PlatformId = PlatformId::Netease;

// search.rs
pub const CATEGORIES: &[(SearchCategory, &str, &str)];
pub const ENDPOINT: &str = "/cloudsearch";
pub fn type_param(category: SearchCategory) -> Option<&'static str>;
pub fn build_params(q: &SearchQuery) -> Vec<(String, String)>;

// load.rs
pub const ENDPOINT_URL: &str = "/song/url/v1";
pub const ENDPOINT_CHECK: &str = "/check/music";
pub fn level_param(q: Quality) -> &'static str;
pub fn build_url_params(track: &Track, q: Quality) -> Vec<(String, String)>;

// detail.rs / playlist.rs / user.rs / auth.rs / lyric.rs
// recommend.rs / comment.rs / rank.rs / suggest.rs / radio.rs
pub fn build_*_params(..) -> Vec<(String, String)>;
```

`level_param` 映射：`Low128→standard`、`High320→exhigh`、`Flac→lossless`、
`Flac24Bit→hires`、`HiRes→jymaster`。

这些构造函数用于分类展示、参数核对与单元测试，不代表社区封装的逆向签名
已接入。真实请求实现只保留在网页版 `web/`。
