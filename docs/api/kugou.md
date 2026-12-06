# 酷狗音乐适配器

> 覆盖：`music_adapter::kugou` 的分类映射，以及 `kugou::live` 的公开接口/社区网关
> 真实接入（搜索/探测/取流/歌词与 KRC/歌单读写/账号扩展/详情/MV/评论/榜单/
> 推荐/场景/电台/搜索建议/扫码与手机/微信登录）。
> 代码：`crates/music-adapter/src/kugou/`
>
> [← API 索引](../API.md) · 相关：[adapter](adapter.md) · [网易云](netease.md) · [QQ](qq.md)

---

## `music_adapter::kugou::live`

酷狗统一平台实现。CLI 默认注册；默认走公开移动端接口，签名材料齐全时自动
切到社区网关。两条路径都不会伪造播放结果。

```rust
pub struct LiveConfig { .. }
impl LiveConfig {
    pub fn from_env() -> Result<Self, ConfigError>;
    pub fn signed_gateway_ready(&self) -> bool;
}

pub struct DeviceConfig { .. }

pub enum Edition { Standard, Lite }
impl Edition {
    pub fn as_str(self) -> &'static str;
}

pub enum ConfigError {
    Missing(&'static str),
    Empty(&'static str),
    MissingLoginSalt,
    Keychain(String),
    KeychainUnsupported,
    SaltSync(String),
}

pub struct KugouLivePlatform { .. }
impl KugouLivePlatform {
    pub fn new(config: LiveConfig) -> Result<Self, PlatformError>;
    pub fn from_env() -> Result<Self, PlatformError>;
    pub async fn account(&self) -> Result<Account, PlatformError>;
    pub async fn default_search_keyword(&self) -> Result<Option<String>, PlatformError>;
    pub async fn scene_tracks(
        &self,
        scene_id: &str,
        module_id: Option<&str>,
        tag: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError>;
    pub async fn long_audio_playlists(&self, limit: usize) -> Result<Vec<Playlist>, PlatformError>;
    pub async fn user_profile(&self) -> Result<UserProfile, PlatformError>;
    pub async fn listening_history(&self, limit: usize) -> Result<Vec<Track>, PlatformError>;
    pub async fn cloud_tracks(&self, limit: usize) -> Result<Vec<Track>, PlatformError>;
    pub async fn followed_artists(
        &self,
        page: usize,
    ) -> Result<(Vec<ArtistItem>, bool), PlatformError>;
    pub async fn followers(&self, limit: usize) -> Result<Vec<KugouUser>, PlatformError>;
}

pub struct LoginConfig { .. }
impl LoginConfig {
    pub fn from_env() -> Result<Self, ConfigError>;
    pub fn from_env_with_salt(sign_salt: impl Into<String>) -> Result<Self, ConfigError>;
    pub fn new(base_url: impl Into<String>, sign_salt: impl Into<String>) -> Self;
    pub fn with_session_file(self, path: impl Into<PathBuf>) -> Self;
}

pub fn login_sign_salt() -> Result<Option<String>, ConfigError>;
pub fn gateway_sign_salt() -> Result<Option<String>, ConfigError>;
pub fn url_key_sign_salt() -> Result<Option<String>, ConfigError>;
pub fn store_login_sign_salt_interactive() -> Result<(), ConfigError>;

pub struct SaltStatus { pub login: bool, pub sign: bool, pub url_key: bool }
pub enum Need { Login, Gateway, All }
pub struct SaltBundle { .. }
pub struct SyncReport { pub source: String, pub stored: usize, pub skipped: bool }
pub const DEFAULT_SOURCE_URL: &str;

pub fn salt_status() -> Result<SaltStatus, ConfigError>;
pub async fn auto_sync_kugou_salts(need: Need)
    -> Result<Option<SyncReport>, ConfigError>;
pub async fn sync_kugou_salts(source: Option<&str>, force: bool)
    -> Result<SyncReport, ConfigError>;

pub struct StoredSession { .. }
pub fn load_session() -> Option<StoredSession>;
pub fn save_session(session: &StoredSession) -> std::io::Result<()>;
pub fn clear_session() -> std::io::Result<bool>;
pub fn import_session(input: &str) -> Result<StoredSession, PlatformError>;

pub struct KugouQrLogin { .. }
impl KugouQrLogin {
    pub fn new(config: LoginConfig) -> Result<Self, PlatformError>;
    pub fn from_env() -> Result<Self, PlatformError>;
    pub async fn login_with_qr<F, G>(
        &self,
        on_qr: F,
        on_status: G,
    ) -> Result<(), PlatformError>
    where
        F: FnMut(&str),
        G: FnMut(&str);
    pub async fn send_mobile_code(&self, mobile: &str) -> Result<(), PlatformError>;
    pub async fn login_with_mobile_code(
        &self,
        mobile: &str,
        code: &str,
    ) -> Result<StoredSession, PlatformError>;
    pub async fn refresh_session(&self) -> Result<StoredSession, PlatformError>;
    pub async fn wechat_qr_session(&self) -> Result<WechatQrSession, PlatformError>;
    pub async fn wechat_poll(&self, uuid: &str) -> Result<WechatPoll, PlatformError>;
    pub async fn login_with_wechat_code(
        &self,
        code: &str,
    ) -> Result<StoredSession, PlatformError>;
}

pub struct WechatQrSession {
    pub uuid: String,
    pub qr_url: String,
}

pub enum WechatPoll {
    Waiting,
    Scanned,
    Confirmed(String),
    Expired,
}

pub struct RegisterReport { .. }
impl RegisterReport {
    pub fn masked_dfid(&self) -> String;
}

pub async fn register_device() -> Result<RegisterReport, PlatformError>;
```

`LiveConfig` 从环境变量读取公开接口地址、网关地址、版本、设备与登录信息。
公开接口不要求签名材料；`KUGOU_SIGN_SALT` 与 `KUGOU_URL_KEY_SALT`（环境变量
或 macOS Keychain）同时就绪时 `signed_gateway_ready()` 才为真。代码不内置
真实盐值或设备指纹，凭据只存在内存中，`Debug` 会脱敏。
`LiveConfig::from_env()` 会合并 `~/.config/music-player/kugou-token.json`
中的扫码登录会话，环境变量优先；`KUGOU_TOKEN_FILE` 可覆盖路径。
`import_session()` 只校验 JSON 结构与非空 `token`，`save_session()` 写入
`0600` 文件，`clear_session()` 返回是否真的删除了文件。

扫码登录由 `KugouQrLogin` 提供，与网关配置分离：登录只需要设备标识与
登录签名材料，不需要网关的 `KUGOU_SIGN_SALT` / `KUGOU_URL_KEY_SALT`。
手机验证码登录走 `/v7/send_mobile_code` + `/v7/login_by_verifycode`；
`refresh_session()` 走 `/v5/login_by_token`，两者都需要 AES 材料。
微信扫码由 `wechat_qr_session()` 创建，`wechat_poll()` 返回等待 / 已扫码 /
已确认授权码 / 过期，`login_with_wechat_code()` 用授权码换酷狗会话并保存。
微信流程还要求外部注入 `KUGOU_WX_APPID` / `KUGOU_WX_SECRET`；缺失时返回
`Config` 错误，不会启动假流程。
签名材料按 `KUGOU_LOGIN_SIGN_SALT` → `KUGOU_WEB_SIGN_SALT` → macOS
Keychain 的顺序解析；`login_sign_salt()` 返回解析结果，
`store_login_sign_salt_interactive()` 在 macOS 上调用系统 `security`
隐藏输入并写入 Keychain。非 macOS 系统只支持环境变量。

网关与取流 key 材料分别由 `gateway_sign_salt()` / `url_key_sign_salt()`
解析，顺序同样是环境变量优先、Keychain 兜底。`auto_sync_kugou_salts()` 只在
登录缺材料或显式同步时调用；`sync_kugou_salts()` 是显式同步入口，
`salt_status()` 只返回是否已配置，不返回值。`KUGOU_SALT_AUTO=0` 可关闭
自动同步，`KUGOU_SALT_SOURCE_URL` 或 `sync_kugou_salts` 的 `source`
参数可覆盖来源。下载失败会回退到系统 `curl`，因此会复用常见代理配置。
签名网关的搜索、探测或取流失败时，平台会自动回退公开接口；SSA 设备验证
不会被绕过，只在公开接口可用时继续。

| 步骤 | 端点 | 说明 |
|---|---|---|
| 取 key | `GET https://login-user.kugou.com/v2/qrcode` | `appid`、`type=1`、`plat=4`、`srcappid`、`qrcode_txt` |
| 轮询 | `GET https://login-user.kugou.com/v2/get_userinfo_qrcode` | `plat=4`、`appid`、`srcappid`、`qrcode` |

二维码 key 用登录 `appid=1001` 生成，轮询必须使用 token 所属平台 appid
（标准版 `1005` / 概念版 `3116`）。用登录 appid 轮询会拿到无法访问云歌单的
token，表现为 `/v7/get_all_list` 返回 `20017`。

轮询 `data.status`：`0` 过期 → `Unauthorized`；`1` 等待；`2` 已扫码；
`4` 授权成功，读取 `token` / `userid`（以及可选的昵称、会员字段），
写入内存并保存到会话文件（Unix 0600）。登录 `error_code=20006` 映射为
`Config`，提示检查登录签名材料。

Keychain 属于当前 macOS 用户，不随仓库同步。新机器运行一次
`samewave login kugou` 或 `samewave kugou-salt sync` 即可补齐材料；普通搜索/播放
不会联网补材料，缺材料时使用公开接口。会话 token 与设备标识绑定，
不建议复制 `kugou-token.json`，每台机器各扫一次。
`samewave login kugou --reset-kugou-salt` 可覆盖 Keychain 中的旧值。

### 设备注册

扫码 token 只解决账号登录；社区取流接口还会校验设备。live 层提供
`register_device()`，调用官方设备注册接口
`POST https://userservice.kugou.com/risk/v3/r_register_dev`，请求体为
AES 加密的设备信息，`p` 参数为 RSA 加密的 `aes` / `uid` / `token`。
响应解密后读取 `data.dfid`，合并写回会话文件并保持 Unix 0600 权限。

CLI 入口：

```bash
samewave kugou-device status     # 只看登录态与 dfid/mid/uuid 是否存在
samewave kugou-device register   # 调用官方注册接口刷新 dfid
```

注册成功只表示 `dfid` 已刷新，不代表 SSA 已通过。当前实测：注册成功后
会员接口仍返回 VIP，但 `/v5/url` 对 VIP 曲目返回 `data=null`；社区参考实现
用同一 token 返回 `status=2` / `errcode=20028`「本次请求需要验证」。
这说明剩余阻塞是设备/SSA 二次验证，不是会员状态或权益字段解析。
代码不会生成模拟行为指纹，也不会使用 `edt` / `sid` 绕过验证；遇到 SSA 或
空取流结果时只做明确报错和公开接口回退。
2026-12 对照社区 v1.6.3：`/v6/priv_url` 返回加密音频，社区文档明确写当前
无法解码；Auth 链 `/v1/user_verify` → `/v1/authorization` →
`/tracker/v5/url` 用本项目 VIP token 实测，第一步 `/v1/user_verify` 返回
`35005 token invalid`，未取得用户级 `auth`。live 层不实现这两条路径，
`play_url` 仍只走 `/v5/url` 与公开接口。

| 方法 | 端点 / `x-router` | 说明 |
|---|---|---|
| `status` | 本地配置 | 无 token 返回 `LoggedOut`；有 token 返回 `LoggedIn`，不发起网络请求 |
| `search`（默认） | `https://mobileservice.kugou.com/api/v3/search/{song,album,singer,special,mv}`、`https://lyrics.kugou.com/search` | 匿名可用，六类搜索均映射到统一模型 |
| `probe`（默认） | `https://m.kugou.com/app/i/getSongInfo.php` | 非空 URL 为可播；付费/会员曲返回 `NeedsAccount`；短于曲目时长的 URL 返回 `Preview` |
| `play_url`（默认） | 同上 | 只接受非空 URL；按 `extName`/`bitRate` 回传实际音质；空 URL 明确报错 |
| `lyric` | `https://lyrics.kugou.com/search` + `/download` | 优先 KRC 逐字歌词（XOR + zlib 解码并解析音节），失败回退 base64 LRC |
| `search`（签名模式） | `/v2/search/song`、`/v1/search/{album,author,special,mv,lyric}`；`complexsearch.kugou.com` | 与旧社区网关一致 |
| `probe`（签名模式） | `/v2/get_res_privilege/lite`；`media.store.kugou.com` | 权益不足或 `status=0 + pay_type>0` 时尝试试听片段 |
| `play_url`（签名模式） | `/v5/url`；`trackercdn.kugou.com` | 首次取流为空时重试试听；SSA 返回 `RiskControl` |
| `search_playlists` | `/v1/search/special`（签名模式）或公开歌单搜索 | 返回统一 `Playlist` |
| `playlist_detail` | `/v3/get_list_info`；`pubsongs.kugou.com` | 公开歌单匿名可读；失败且已登录时回退“我的歌单” |
| `playlist_tracks` | `/pubsongs/v2/get_other_list_file_nofilt`，失败后 `/v4/get_list_all_file_v3` | 公开曲目优先，用户歌单走云歌单接口 |
| `my_playlists` | `/v7/get_all_list`；`cloudlist.service.kugou.com` | 需要 token；`20017` / `20018` → `Unauthorized` |
| `account` | `https://kugouvip.kugou.com/v1/get_union_vip` | 本地会话提供昵称/userid；会员刷新失败不阻断 |
| `detail` / `album_detail` / `artist_detail` | `/v1/audio/audio`、`/kmr/v2/albums`、`/kmr/v1/album_audio/lite`、`/kmr/v3/author`、`/kmr/v1/audio_group/author`、`/kmr/v1/author/albums` | 歌曲、专辑（含曲目）、歌手（含热门歌曲/专辑）；专辑/歌手曲目使用嵌套提取 |
| `mv_detail` | `/v1/video`、`/v2/interface/index`；`kmr.service.kugou.com`、`trackermv.kugou.com` | 240/480/720/1080/2160 清晰度与直链；`downurl` / `backupdownurl` 都兼容 |
| `comments` / `similar_tracks` | `/mcomment/v1/cmtlist`、`/v3/album_audio/related` | 评论目标用真实 `MixSongID`；相似歌曲过滤原曲 |
| `ranking_boards` | `/ocean/v6/rank/list`、`/ocean/v6/rank/info`、`/openapi/kmr/v2/rank/audio` | 榜单映射为 `rank:<id>` 歌单；曲目数读 `extra.resp.all_total`；曲目分页按原始行数判断末页 |
| `recommended_tracks` / `personal_fm` / `recommended_playlists` | `/everyday_song_recommend`、`/v1/rcmd_list`、歌单广场 | 每日推荐、私人 FM、推荐歌单；FM 曲目在 `data[].rcmdlist[]` |
| `suggestions` / `hot_searches` | `/v2/getSearchTip`、`/api/v3/search/hot_tab` | 建议字段 `RecordDatas[].HintInfo`；默认词读 `data.fallback` |
| `radio_list` / `radio_tracks` | `/v1/class_fm_song`、`/v1/app_song_list_offset` | FM 列表在 `data.class_list[].fmlist[]`，曲目在 `data[].songs[]` |
| 长音频扩展 | `/longaudio/v1/album/list`、`/longaudio/v2/album_audios` | 列表在 `data.data_list[]`；曲目请求带 `kg-tid: 78` |

错误映射：`152` / `20017` / `20018` → `Unauthorized`；`20006` 且错误文案含
`signature` / `签名` → `Config`（提示检查 `KUGOU_SIGN_SALT` / `KUGOU_DFID`）；
其余 `20006`、`20028` / `34139`、HTTP `403` / `429`、SSA 二次验证 →
`RiskControl`；`20030` / `39901`、空 URL → `Unavailable`。网关的
`error_msg` / `error` / `msg` 都会进入错误文案。live 请求失败不会伪造数据。

实际音质以响应为准：`ext=mp3` 按码率区分 128k/320k，`ext=flac` 回传 `Flac`；
响应无法区分 16bit/24bit 时不把请求的 `Flac24Bit` 谎报为 24bit。

### 歌单与账号

歌单能力通过 `Platform` trait 的统一方法暴露：

`capabilities()` 打开 `playlist_search`、`my_playlists`、`playlist_square`、
`toplist`、`playlist_write`、`album_detail`、`artist_detail`、`mv_detail`；
TUI 可进入对应页面。

```rust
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
async fn my_playlists(
    &self,
    limit: Option<usize>,
    offset: usize,
) -> Result<Vec<Playlist>, PlatformError>;
```

端点与字段事实：

| 能力 | 端点 | 方法 | 关键参数 |
|---|---|---|---|
| 公开歌单详情 | `/v3/get_list_info`，`x-router: pubsongs.kugou.com` | POST | `data[].global_collection_id`、`userid`、`token` |
| 公开歌单曲目 | `/pubsongs/v2/get_other_list_file_nofilt` | GET | `global_collection_id`、`begin_idx`、`pagesize`、`plat=1`、`type=1`、`mode=1` |
| 我的歌单 | `/v7/get_all_list`，`x-router: cloudlist.service.kugou.com` | POST | `userid`、`token`、`total_ver=979`、`type=2`、`page`、`pagesize` |
| 用户歌单曲目 | `/v4/get_list_all_file_v3`，`x-router: cloudlist.service.kugou.com` | POST | `listid`、`userid`、`token`、`page`、`pagesize`、`area_code=1`、`allplatform=1`、`show_cover=1` |
| 账号会员 | `https://kugouvip.kugou.com/v1/get_union_vip` | GET | `busi_type=concept` |

公开歌单详情/曲目匿名可读，但仍要求社区网关签名材料；网关签名材料缺失时
返回 `Config`。公开曲目的真实字段是
`name`（可能是“歌手 - 歌名”）、`timelen`（毫秒）、`singerinfo[].name`、
`albuminfo.name` 和 `cover`；映射层会拆掉与歌手匹配的前缀并换算为秒。

公开曲目列表可能混入 `shield=1` 且没有 `hash` 的下架占位行。这类行没有
可播放主键，映射层会跳过；分页按上游原始行数推进，不会因短页提前停止。
因此“详情标注曲目数”可能大于“实际加载曲目数”，但差异只来自确实跳过的
占位行。TUI 会显示 `M 首未加载（可能下架、无音源或上游分页未返回）`，
不会用占位行伪造曲目。

歌单广场 `playlist_square(cat, order, limit, offset)` 的 `cat` 既可以是数字
`categoryid`，也支持 `全部` / `推荐`、`华语` / `国语`、`流行`、`古风`、
`民谣`、`摇滚`、`电子`、`说唱`、`轻音乐`、`粤语`、`日语`、`韩语`、
`hires` 等名称；`华语` 映射为 `categoryid=84`。

`my_playlists` 和用户歌单曲目需要有效 token。`20017` / `20018` 表示登录
信息失效，映射为 `Unauthorized`，CLI 会提示重新扫码。可先尝试
`samewave refresh kugou`；刷新需要外部注入 `KUGOU_LOGIN_AES_KEY` /
`KUGOU_LOGIN_AES_IV`，缺少材料时仍提示重新扫码，不会绕过验证。
`account()` 在会员接口返回 `Unauthorized` 时仍返回本地昵称/userid，会员
状态为 `Unknown`，歌单统计为 `None`。歌单数来自 `my_playlists()`；若其中
出现「我喜欢」「我喜欢听的歌」或「我喜欢的音乐」，其曲目数用作
`liked_count`，否则为 `None`。

会员状态以响应顶层的 `is_vip` / `vip_type` / `user_type` 为准；`busi_vip[]`
里可能仍保留已过期的概念版赠送记录，不能优先用它判断当前主会员。VIP 账号
遇到 `/v5/url` 返回空时，可能是设备注册/SSA 二次验证未通过，不等于会员
解析失败；`samewave kugou-device register` 只会刷新 `dfid`，不会绕过 SSA。

歌单写操作（创建、改名、描述、标签、增删曲目、删除、收藏/取消收藏）已接入；
新建/加歌/删歌走明文 JSON，改名/描述/标签/删除/取消收藏走云歌单 AES/RSA
封装。写操作要求登录态与网关签名材料，接口成功码与空数据都会校验，失败
不会伪装成功。离线 fixture 覆盖端点和加歌参数；未对真实账号执行变更。

### 2026-12-06 实测状态

| 能力 | 状态 |
|---|---|
| 六类搜索、歌曲/专辑/歌手详情 | 实测可用 |
| MV 详情与 720p 直链 | 实测可用 |
| 评论、相似歌曲 | 实测可用 |
| 歌单广场、官方榜单 | 实测可用；TOP500 曲目数 500 |
| 每日推荐、私人 FM、场景音乐 | 实测可用 |
| FM 电台、长音频专辑/章节 | 实测可用 |
| 搜索建议、热搜 | 实测可用；默认搜索词当前账号上游返回 `null` |
| 听歌历史、关注歌手、粉丝 | 实测可用；云盘接口可解密，当前账号为空 |
| 歌单写操作 | 代码与离线测试完成；未对真实账号执行 |
| VIP 取流 | 仍被设备/SSA 二次验证拦截；不绕过 |

## `music_adapter::kugou`

```rust
pub const ID: PlatformId = PlatformId::Kugou;

// search.rs
pub const CATEGORIES: &[(SearchCategory, &str, &str)];
pub const ROUTER_HEADER: &str = "complexsearch.kugou.com";
pub fn type_param(category: SearchCategory) -> Option<&'static str>;
pub fn endpoint_for(category: SearchCategory) -> Option<&'static str>;
pub fn build_params(q: &SearchQuery) -> Vec<(String, String)>;

// load.rs
pub const ENDPOINT_URL: &str = "/v5/url";
pub const ENDPOINT_PRIVILEGE: &str = "/v2/get_res_privilege/lite";
pub const ROUTER_HEADER: &str = "trackercdn.kugou.com";
pub const ROUTER_PRIVILEGE: &str = "media.store.kugou.com";
pub fn quality_param(q: Quality) -> &'static str;
pub fn build_url_params(track: &Track, q: Quality) -> Vec<(String, String)>;
```

`quality_param` 映射：`Low128→128`、`High320→320`、`Flac→flac`、
`Flac24Bit→flac`、`HiRes→high`、`ViperAtmos→viper_atmos`、
`ViperClear→viper_clear`、`ViperTape→viper_tape`、`Dsd→super`。实际音质
仍按响应 `ext` / `bitrate` 回传，不按请求档位谎报。
酷狗默认在注册表内。公开接口搜索、歌词和免费曲取流无需任何签名材料；
需要社区网关能力时同时配置两段签名材料即可自动切换。
