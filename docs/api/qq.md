# QQ 音乐适配器

> 覆盖：`music_adapter::qq` 的参数构造，以及 `qq::live` 社区 Web 真实接入
> （搜索/歌曲·专辑·歌手详情/取流/歌词与歌词检索/评论/相似歌曲/歌单读写/红心/
> 榜单/歌单广场与推荐/每日推荐/私人 FM/电台/长音频播客/评论写操作/搜索建议/热搜/账户/状态/
> 手机 QQ 与微信扫码登录/票据续期）。
> 代码：`crates/music-adapter/src/qq/`
>
> [← API 索引](../API.md) · 相关：[adapter](adapter.md) · [网易云](netease.md) · [酷狗](kugou.md)

---

## `music_adapter::qq::live`

QQ 社区 Web 真实接入。CLI 默认构造 `QqLivePlatform`。没有 Cookie 时允许匿名
搜索、详情与探测；`purl` 为空会明确表现为需登录或不可用，不会伪造播放地址。

```rust
pub const LOGIN_MODULE: &str = "music.UserInfo.userInfoServer";
pub const LOGIN_METHOD: &str = "GetLoginUserInfo";

pub struct QqLiveConfig {
    pub endpoint: String,
    /// 旧版歌手简介 XML 接口；现代接口的简介字段经常为空。
    pub desc_endpoint: String,
    /// 旧版公开歌单详情，用于把公开 tid 解析为内部 dirId。
    pub public_playlist_endpoint: String,
    /// 旧版歌单收藏/取消收藏接口。
    pub subscribe_endpoint: String,
    /// 旧版 H5 评论写接口（发评论 / 删除评论共用）。
    pub comment_endpoint: String,
    /// 旧版 H5 评论点赞接口。
    pub comment_praise_endpoint: String,
    pub user_agent: String,
    pub auth: QqAuth,
    pub cookie_file: Option<PathBuf>,
    pub verify_playback: bool,
}
impl QqLiveConfig {
    pub fn from_env() -> Self;
    pub fn new(
        endpoint: impl Into<String>,
        auth: QqAuth,
        verify_playback: bool,
    ) -> Self;
    pub fn with_desc_endpoint(mut self, endpoint: impl Into<String>) -> Self;
    pub fn with_public_playlist_endpoint(mut self, endpoint: impl Into<String>) -> Self;
    pub fn with_subscribe_endpoint(mut self, endpoint: impl Into<String>) -> Self;
    pub fn with_comment_endpoints(
        mut self,
        endpoint: impl Into<String>,
        praise_endpoint: impl Into<String>,
    ) -> Self;
}

pub struct QqLivePlatform { .. }
impl QqLivePlatform {
    pub fn new(config: QqLiveConfig) -> Result<Self, PlatformError>;
    pub fn from_env() -> Result<Self, PlatformError>;
    pub fn auth_summary(&self) -> &'static str;
    pub async fn refresh_auth(&self) -> Result<(), PlatformError>;
    pub async fn account(&self) -> Result<Account, PlatformError>;
    pub async fn my_playlists(
        &self,
        limit: Option<usize>,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError>;
    pub async fn playlist_detail(
        &self,
        playlist_id: &str,
    ) -> Result<PlaylistDetail, PlatformError>;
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
    pub async fn search_playlists(
        &self,
        keyword: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError>;
    pub async fn playlist_square(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError>;
    pub async fn daily_recommendations(&self, limit: usize) -> Result<Vec<Track>, PlatformError>;
    pub async fn personal_fm(&self, limit: usize) -> Result<Vec<Track>, PlatformError>;
    pub async fn radios(&self, limit: usize) -> Result<Vec<Radio>, PlatformError>;
    pub async fn radio_tracks(
        &self,
        radio_id: &str,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError>;
    pub async fn podcasts(&self, limit: usize) -> Result<Vec<Radio>, PlatformError>;
    pub async fn podcast_tracks(
        &self,
        podcast_id: &str,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError>;
    pub async fn post_comment(
        &self,
        track: &Track,
        content: &str,
    ) -> Result<String, PlatformError>;
    pub async fn delete_comment(&self, comment_id: &str) -> Result<(), PlatformError>;
    pub async fn set_comment_liked(
        &self,
        comment_id: &str,
        liked: bool,
    ) -> Result<(), PlatformError>;
    pub async fn search_suggestions(
        &self,
        keyword: &str,
        limit: usize,
    ) -> Result<Vec<String>, PlatformError>;
    pub async fn hot_searches(&self, limit: usize) -> Result<Vec<String>, PlatformError>;
    pub async fn album_detail(&self, album_id: &str) -> Result<AlbumDetail, PlatformError>;
    pub async fn artist_detail(&self, artist_id: &str) -> Result<ArtistDetail, PlatformError>;
}

pub struct QqLoginClient { .. }
impl QqLoginClient {
    pub fn new(config: QqLoginConfig) -> Result<Self, PlatformError>;
    pub fn from_env() -> Result<Self, PlatformError>;
    pub async fn start(&self) -> Result<QqLoginSession, PlatformError>;
    pub async fn start_wechat(&self) -> Result<WechatLoginSession, PlatformError>;
    pub async fn poll(
        &self,
        session: &mut QqLoginSession,
    ) -> Result<LoginState, PlatformError>;
    pub async fn poll_wechat(
        &self,
        session: &WechatLoginSession,
    ) -> Result<WechatLoginState, PlatformError>;
    pub async fn exchange_wechat_code(
        &self,
        code: &str,
    ) -> Result<(QqAuth, String), PlatformError>;
    pub fn save_session(&self, auth: &QqAuth) -> Result<Option<PathBuf>, PlatformError>;
    pub fn import_cookie(&self, cookie: &str) -> Result<QqAuth, PlatformError>;
    pub fn clear_session(&self) -> Result<Option<PathBuf>, PlatformError>;
}

pub enum LoginState {
    Waiting,
    Scanned,
    Expired,
    Confirmed { auth: QqAuth, nickname: String },
}

pub enum WechatLoginState {
    Waiting,
    Scanned,
    Confirmed { code: String },
    Expired,
    Refused,
}
```

`QqAuth` 位于 `music_adapter::qq::auth`。凭据由 `QQ_COOKIE` 或分字段环境变量读入，
扫码登录后也可从 `~/.config/music-player/qq-web-cookie.json` 读取；`Debug` 与
`auth_summary()` 均不输出 Cookie、票据或 UIN。

`import_cookie()` 只做本地字段校验（需要 `uin` 与 `qm_keyst`/`skey`）；网络登录态由
调用方用返回的 `QqAuth` 构造 `QqLivePlatform` 后调用 `status()` 确认。CLI 只有在
`status()` 返回 `LoggedIn` 时才写会话文件，失败不会覆盖旧会话。

CLI 的 `web-cookie` 登录方式使用 `qq::auth` 中的浏览器导入元数据：

```rust
pub const BROWSER_COOKIE_URL: &str = "https://y.qq.com";
pub const BROWSER_COOKIE_ORIGINS: &[&str];
pub const BROWSER_COOKIE_REQUIRED_ANY: &[&[&str]];
```

`BROWSER_COOKIE_ORIGINS` 覆盖 `y.qq.com` 及 QQ 音乐相关站点；
`BROWSER_COOKIE_REQUIRED_ANY` 要求至少一组 UIN 字段和一组票据字段同时存在。
浏览器探测与读取由 CLI 层完成，适配器不直接访问浏览器数据。

| 方法 | 模块 / 端点 | 说明 |
|---|---|---|
| `status` | `LOGIN_MODULE` / `LOGIN_METHOD` | 无 Cookie 返回 `LoggedOut`；接口返回 `401` 时映射为 `Expired`；登录后另查 `vip_login_base` 填会员状态 |
| `search` | `music.adaptor.SearchAdaptor` / `do_search_v2` | 综合搜索，按 section 支持 song/artist/album/playlist/mv |
| `search`（lyric） | `music.search.SearchCgiService` / `DoSearchForQQMusicDesktop` | 歌词检索走 `search_type=7`，返回 `LyricHit` 与命中片段 |
| `song_detail` | `music.pf_song_detail_svr` / `get_song_detail_yqq` | 补全封面、`media_mid`、数字 `song_id` 与 `song_type` |
| `mv_detail` | `video.VideoDataServer` / `get_video_info_batch` | 以 `vid` 为主键；映射标题、歌手、封面、时长、简介、播放量、发布日期与取流接口返回的可用清晰度 |
| `mv_play_url` | `gosrf.Stream.MvUrlProxy` / `GetMvUrls` | 固定 `request_typet=10001/addrtype=3/format=264`，业务块 `getMvUrl`；优先 `freeflow_url` 完整 mp4，`url[]` 仅在带文件路径时回退 |
| `probe` | `music.pf_song_detail_svr` + `vkey.GetVkeyServer` | 空 `purl` 未登录时返回 `NeedsAccount`，已登录时返回 `Unavailable` |
| `play_url` | `vkey.GetVkeyServer` | 默认做 Range 校验；`403` 时刷新一次 vkey，仍失败则返回 `Unavailable` |
| `lyric` | `music.musichallSong.PlayLyricInfo` / `GetPlayLyricInfo` | 固定 `crypt=0` 取 LRC，解析翻译与罗马音；不实现 QRC |
| `comments` | `music.globalComment.CommentRead` | `GetHotCommentList` / `GetNewCommentList`，数字 `song_id` 作 `BizId`，只读 |
| `similar_songs` | `music.recommend.TrackRelationServer` / `GetSimilarSongs` | 数字 `song_id` 作种子，解析 `vecSong` / `vecSongNew` |
| `account` | `GetLoginUserInfo` + `vip_login_base` + `GetPlaylistByUin` + `GetFollowSingerList` | 聚合昵称、头像、VIP、歌单数、“我喜欢”数、关注歌手数 |
| `my_playlists` | `music.musicasset.PlaylistBaseRead` / `GetPlaylistByUin` | 当前账号歌单；“我喜欢”对外 ID 固定为 `201` |
| `playlist_detail` | `music.srfDissInfo.DissInfo` / `CgiGetDiss` | 自动翻页；普通歌单用 `tid`，“我喜欢”用 `disstid=0&dirid=201` |
| `playlist_tracks` | `music.srfDissInfo.DissInfo` / `CgiGetDiss` | 按 `song_begin/song_num` 分页，`limit=None` 取全量 |
| `search_playlists` | `music.adaptor.SearchAdaptor` / `do_search_v2` | 综合搜索的 `item_songlist`；只支持预览范围内切片 |
| `playlist_square` | `music.playlist.PlaylistSquare` / `GetRecommendFeed` | 歌单广场推荐流，`From/Size` 映射 `offset/limit`；没有分类与排序参数 |
| `recommended_playlists` | `music.playlist.PlaylistSquare` / `GetRecommendFeed` | 与歌单广场共用推荐流 |
| `daily_recommendations` | `music.recommend.RecommendFeed` / `get_recommend_feed` + `CgiGetDiss` | 账号级每日推荐，定位 `subtype=510` 卡片后读取曲目；未登录返回 `Unauthorized` |
| `personal_fm` | `music.radioProxy.MbTrackRadioSvr` / `get_radio_track` | 账号级私人 FM；未登录返回 `Unauthorized` |
| `radios` | `pf.radiosvr` / `GetRadiolist` | 展平分组后的音乐电台列表，不含长音频/播客 |
| `radio_tracks` | `pf.radiosvr` / `GetRadiosonglist` | 按数字音乐电台 ID 取曲目；长音频 ID 不复用 |
| `podcasts` | `music.longRadio.recommend` / `getRadioList` | 长音频/播客列表，`pos=6`，匿名可用；映射 `miscellany.anchor/recommend` |
| `podcast_tracks` | `AlbumInfoServer/GetAlbumDetail` + `AlbumSongList/GetAlbumSongList` | 长音频 ID 直接作为专辑 ID；节目按 `limit` 截断 |
| `search_suggestions` | `music.smartboxCgi.SmartBoxCgi` / `GetSmartBoxResult` | 输入联想，去重后截断到 `limit` |
| `hot_searches` | `music.musicsearch.HotkeyService` / `GetHotkeyForQQMusicMobile` | 热搜词，只读取 `query` 字段 |
| `album_detail` | `music.musichallAlbum.AlbumInfoServer` / `GetAlbumDetail` + `AlbumSongList` / `GetAlbumSongList` | `albumMid` 为主键，纯数字输入改用 `albumId`；曲目按 `begin/num` 分页 |
| `artist_detail` | `music.musichallSinger.SingerInfoInter` / `GetSingerDetail` + `GetSingerSongList` + `AlbumListServer` / `GetAlbumList` | 歌手资料、简介/别名、热门歌曲与热门专辑；简介由 `QQ_DESC_ENDPOINT` 旧版 XML 补充 |
| `toplist` | `music.musicToplist.Toplist` / `GetAll` + `GetDetail` | 官方榜单列表与详情；对外 ID 为 `top:<topId>` |
| `create_playlist` / `rename_playlist` / `set_playlist_desc` / `set_playlist_tags` / `remove_playlist` | `PlaylistBaseWrite` / `AddPlaylist`、`EditPlaylist`、`DelPlaylist` | 需登录；公开 `tid` 先解析内部 `dirId`，编辑使用 `mask=95` |
| `add_playlist_tracks` / `del_playlist_tracks` | `PlaylistDetailWrite` / `AddSonglist`、`DelSonglist` | 需登录；`songmid` 先转数字 `songId + songType`；`80092` 幂等 |
| `set_playlist_subscribed` | 旧版 `fcg_qm_order_diss.fcg` | `optype=1` 收藏、`2` 取消收藏 |
| `liked_song_ids` / `liked_songs` / `set_track_liked` | `SongFavRead/IsSongFanByMid` + `dirId=201` | 红心写入后重新读取 `m_fan`，状态未变化报 `BadResponse` |
| `refresh_auth` | `QQConnectLogin.LoginServer/QQLogin`、`music.login.LoginServer/Login` | 手动续期；普通请求遇到登录失效码时也会单飞刷新一次并重试 |
| `post_comment` | `fcg_global_comment_h5.fcg` / `cmd=1` | 数字 `song_id` 作 `topid`；必须登录，正文最多 300 字，返回 `newcommentid` |
| `delete_comment` | `fcg_global_comment_h5.fcg` / `cmd=3` | 删除自己的评论；必须登录 |
| `set_comment_liked` | `fcg_global_comment_praise_h5.fcg` / `cmd=1|2` | 点赞或取消赞；必须登录 |

上述歌单读方法同时实现了 `Platform` trait，CLI 与 TUI 共用同一入口。
`capabilities()` 在 `PlatformCapabilities::read_only_playlists()` 基础上打开
`playlist_square`、`toplist`、`playlist_write`、`liked_songs`、`liked_write`、
`album_detail`、`artist_detail`、`mv_detail` 与 `daily_recommendations`，
因此 TUI 支持歌单搜索、“我的歌单”、歌单广场、官方榜单、每日推荐、专辑详情、
歌手详情、MV 详情与播放、歌单管理与红心。

MV 只保留 `code=0` 且能解析出直链的档位；请求档位缺失时回退到不高于请求值的
最高档，再回退最高可用档。全部档位无链接时，匿名返回 `Unauthorized`，登录态
返回 `Unavailable`。歌单写操作与红心已接入，但真实写操作必须使用用户自己的登录态；
测试只跑 wiremock，不修改真实账号。

直链返回 `Referer: https://y.qq.com/` 和桌面 UA；320k 可能静默降级为 128k，
音质以返回文件名或 `purl` 前缀为准。

配置来源：

| 环境变量 | 说明 |
|---|---|
| `QQ_COOKIE` | 完整浏览器 Cookie，推荐 |
| `QQ_UIN` | UIN，与分字段票据组合 |
| `QQ_QM_KEYST` / `QQ_QQMUSIC_KEY` | 音乐票据 |
| `QQ_SKEY` | 用于计算 `g_tk` |
| `QQ_GUID` | 设备标识 |
| `QQ_COOKIE_FILE` | 覆盖扫码登录的会话文件路径 |
| `QQ_ENDPOINT` | 覆盖网关地址，主要供离线 fixture |
| `QQ_DESC_ENDPOINT` | 覆盖歌手简介 XML 地址，主要供离线 fixture |
| `QQ_PUBLIC_PLAYLIST_ENDPOINT` | 覆盖旧版公开歌单详情地址 |
| `QQ_SUBSCRIBE_ENDPOINT` | 覆盖旧版歌单收藏/取消收藏地址 |
| `QQ_COMMENT_ENDPOINT` | 覆盖旧版 H5 评论发表/删除地址 |
| `QQ_COMMENT_PRAISE_ENDPOINT` | 覆盖旧版 H5 评论点赞地址 |
| `QQ_SKIP_VERIFY=1` | 跳过 Range 播放校验 |

## `music_adapter::qq`

```rust
pub const ID: PlatformId = PlatformId::QQ;

// search.rs
pub const CATEGORIES: &[(SearchCategory, &str, &str)];
pub const ENDPOINT: &str = "https://u.y.qq.com/cgi-bin/musicu.fcg";
pub const MODULE: &str = "music.search.SearchCgiService";
pub const METHOD: &str = "DoSearchForQQMusicDesktop";
pub fn type_param(category: SearchCategory) -> Option<&'static str>;
pub fn build_params(q: &SearchQuery) -> Vec<(String, String)>;

// load.rs
pub const ENDPOINT: &str = "/cgi-bin/musicu.fcg";
pub const MODULE: &str = "vkey.GetVkeyServer";
pub const METHOD: &str = "CgiGetVkey";
pub fn file_type(q: Quality) -> Option<&'static str>;
pub fn build_filename(songmid: &str, q: Quality) -> Option<String>;
pub fn build_filename_with_media(songmid: &str, media_mid: &str, q: Quality) -> Option<String>;
pub fn build_params(track: &Track, q: Quality) -> Option<Vec<(String, String)>>;
```

`CATEGORIES` 使用新族 `search_type=0/1/2/3/4/7`，用于能力展示与参数构造。
`build_params` 生成 `query/page_num/num_per_page/search_type` 参数；
`qq::live` 的真实搜索改用综合搜索 `SearchAdaptor/do_search_v2`，按响应
section 归类，不再把分类码混发进请求。歌词检索是唯一例外：走
`SearchCgiService + search_type=7`，结果映射为 `LyricHit`。

`file_type` 映射：`Low128→M500`、`High320→M800`、`Flac→F000`、
`Flac24Bit/HiRes→RS01`；QQ 没有独立的 24bit 档，也没有蝰蛇/DSD 资源，
这些档位返回 `None`，由换源层降级。
文件名有 `media_mid` 时为 `{fileType}{media_mid}{ext}`，否则为
`{fileType}{songmid}{songmid}{ext}`。
