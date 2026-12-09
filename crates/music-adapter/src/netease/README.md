# music-adapter::netease

网易云音乐适配器。状态：**只走网页版真实接入，不接入官方 OpenAPI**。

14 个顶层功能文件保持与酷狗、QQ 同构，负责分类、音质和端点参数核对；
真实请求、Cookie 会话、扫码/手机号/邮箱登录、账号/红心/每日推荐与歌单读写全部在 `web/`。

接口调研与网页版实测见
[docs/NETEASE_RESEARCH.md](../../../../docs/NETEASE_RESEARCH.md)。

## 路径

| 路径 | 用途 | 说明 |
|---|---|---|
| `web/` | 搜索、状态、详情、歌词、探测、取流、网页登录、歌单读写 | 用户自己的网页 Cookie，数字 id |
| 顶层功能文件 | 分类映射、音质映射与参数构造 | 用于分类展示、参数核对与单元测试 |

网页版使用 `music.163.com` 的公开网页接口和用户自己的 Cookie，不实现、
不传播社区封装层的逆向签名或设备指纹。

## 目录

```text
netease/
├── mod.rs             模块导出与平台常量
├── search.rs          分类映射 + 参数构造
├── load.rs            音质映射 + 参数构造
├── detail.rs          详情参数构造
├── playlist.rs        歌单参数构造
├── user.rs            账户与收藏参数构造
├── auth.rs            登录端点与凭据字段
├── lyric.rs           歌词参数构造
├── recommend.rs       推荐参数构造
├── comment.rs         评论参数构造
├── rank.rs            榜单参数构造
├── suggest.rs         搜索建议参数构造
├── radio.rs           电台参数构造
├── mv.rs              MV 详情/播放参数构造
└── web/               网页版真实接入
    ├── mod.rs          NeteaseWebPlatform / Platform trait 实现
    ├── config.rs       Cookie 文件、base URL、UA
    ├── cookie.rs       Cookie 合并、0600 持久化、Debug 脱敏
    ├── client.rs       网页 GET/POST、Set-Cookie 捕获、错误映射
    ├── login.rs        网页登录：二维码、手机号密码/短信、网易邮箱密码
    ├── dto.rs          网页响应结构（内部）
    ├── map.rs          DTO -> 统一领域模型（内部）
    ├── search.rs       POST /api/cloudsearch/pc（内部）
    ├── suggest.rs      POST /api/search/suggest/web 搜索建议（内部）
    ├── load.rs         歌曲详情 / 播放地址（内部）
    ├── album.rs        /api/v1/album 专辑详情（内部）
    ├── artist.rs       /api/v1/artist + /api/artist/albums 歌手详情（内部）
    ├── mv.rs           /api/v1/mv/detail + /api/song/enhance/play/mv/url（内部）
    ├── user.rs         账号聚合 / 喜欢列表 / 红心（内部）
    ├── recommend.rs    /api/v1/discovery/recommend/songs 每日推荐（内部）
    ├── playlist.rs     歌单详情 / 全量曲目 / 我的 / 广场 / 榜单 / 读写（内部）
    ├── lyric.rs        /api/song/lyric 行级歌词（内部）
    ├── comments.rs     /api/v1/resource/comments 歌曲评论（内部）
    └── similar.rs      /api/v1/discovery/simiSong 相似歌曲（内部）
```

## 分类映射

定义在 `search.rs` 的 `CATEGORIES`：`1` 单曲 / `10` 专辑 / `100` 歌手 /
`1000` 歌单 / `1004` MV / `1006` 歌词。网页版搜索会把统一分类映射到
`POST /api/cloudsearch/pc` 的 `type` 参数。

## 音质映射

定义在 `load.rs` 的 `level_param`：

| 统一档位 | 平台 level |
|---|---|
| `Low128` | `standard` |
| `High320` | `exhigh` |
| `Flac` | `lossless` |
| `Flac24Bit` | `hires` |
| `HiRes` | `jymaster` |

## 启用

```bash
cargo run -- login                       # 网页二维码
cargo run -- login netease --method mobile-password --phone 13800000000
cargo run -- login netease --method mobile-captcha --phone 13800000000
cargo run -- login netease --method email-password --email someone@163.com
cargo run -- sources                     # 匿名也能看状态
cargo run -- search 五月天 -c song
cargo run -- play 起风了 --from netease
```

`login` 在终端渲染二维码并输出 `https://music.163.com/login?codekey=<unikey>`，
用网易云音乐 App 扫码即可。登录成功后 Cookie 默认保存到
`~/.config/music-player/netease-web-cookie.json`（Unix `0600`）。

浏览器 Cookie 也可以直接导入：

```bash
music login netease --list-methods
music login netease --input-file cookies.txt
music login netease --input-stdin
music logout netease
```

`--input-file` 支持 `Cookie: ...` 头、Netscape `cookies.txt` 和常见 JSON 导出；
导入后先用 `/api/nuser/account/get` 校验，失败不会写会话文件。
`music refresh netease` 会在线复核登录态并续存响应刷新过的 Cookie；网页 Cookie
没有可交换的 refresh token，失效时仍需重新扫码或导入。

手机号/邮箱登录也走网页接口，不用官方 OpenAPI：

- 手机号密码或验证码：`POST /api/w/login/cellphone`；
- 网易邮箱密码：`POST /api/w/login`；
- 短信验证码：`POST /api/sms/captcha/sent`，`secrete=music_middleuser_pclogin`；
- 登录前若没有 `NMTID`，先 `GET /api/nuser/account/get` 获取基础 Cookie。

密码默认隐藏输入，也可用 `--password-stdin`；只在内存中计算 MD5，不落盘、
不进日志。`-460` 映射为 `RiskControl`，不绕过。

## 环境变量

| 变量 | 必填 | 说明 |
|---|---|---|
| `NETEASE_WEB_COOKIE_FILE` | 否 | Cookie 文件路径，默认 `~/.config/music-player/netease-web-cookie.json` |
| `NETEASE_WEB_COOKIE` | 否 | 直接注入 `MUSIC_U=...; __csrf=...`，优先级高于文件 |
| `NETEASE_WEB_BASE_URL` | 否 | 默认 `https://music.163.com`，测试可指向本地测试服务器 |
| `NETEASE_WEB_LOGIN_BASE_URL` | 否 | 默认 `https://music.163.com/login` |
| `NETEASE_WEB_LOGIN_API_BASE_URL` | 否 | 默认 `https://interface.music.163.com`，二维码 key/轮询域名 |
| `NETEASE_WEB_LOGIN_USER_AGENT` | 否 | 默认 `NeteaseMusicDesktop/3.0.18` |
| `NETEASE_WEB_USER_AGENT` | 否 | 默认桌面 Chrome UA |

## 网页版端点

| 能力 | 端点 | 说明 |
|---|---|---|
| 搜索 | `POST /api/cloudsearch/pc` | 表单 `s/type/limit/offset/total`；匿名可用 |
| 登录二维码 key | `POST interface.music.163.com/api/login/qrcode/unikey` | 表单 `type=3`，返回 `unikey` |
| 登录轮询 | `POST interface.music.163.com/api/login/qrcode/client/login` | 表单 `key/type=3`；`800/801/802/803` |
| 手机号登录 | `POST /api/w/login/cellphone` | `type=1`、`phone`、`countrycode`、`password=<MD5>` 或 `captcha`、`remember=true` |
| 邮箱登录 | `POST /api/w/login` | `type=0`、`username`、`password=<MD5>`、`rememberLogin=true`；仅网易邮箱 |
| 发送验证码 | `POST /api/sms/captcha/sent` | `ctcode`、`cellphone`、`secrete=music_middleuser_pclogin` |
| 登录前置 Cookie | `GET /api/nuser/account/get` | 首次请求下发 `NMTID`，邮箱登录前应先取 |
| 账户状态 | `GET /api/nuser/account/get` | `account=null` 表示未登录 |
| 账号统计 | `GET /api/v1/user/detail/<uid>` | 歌单数、关注/粉丝、等级、累计听歌 |
| 喜欢歌曲 id | `GET /api/user/playlist` + `GET /api/v6/playlist/detail` | 优先取 `specialType=5` 歌单的 `trackIds` 顺序；缺失时退回 `GET /api/song/like/get?uid=<uid>` |
| 红心 / 取消红心 | `POST /api/song/like` | `trackId`、`userid`、`like`、`csrf_token` |
| 关注歌手数 | `GET /api/artist/sublist` | `limit=1&offset=0` 只取 `count` |
| 每日推荐 | `GET /api/v1/discovery/recommend/songs` | 取 `data.dailySongs`，账号级能力 |
| 歌曲详情 | `GET /api/v3/song/detail?c=[{"id":"..."}]` | 数字 id |
| 专辑详情 | `GET /api/v1/album/<id>` | 返回 `album` 与按顺序排列的 `songs` |
| 歌手详情 | `GET /api/v1/artist/<id>` | 返回 `artist` 与最多 50 首 `hotSongs` |
| 歌手专辑 | `GET /api/artist/albums/<id>` | `limit`、`offset`；返回 `hotAlbums` 与 `more` |
| MV 详情 | `GET /api/v1/mv/detail?id=<id>` | 参数名是 `id`，不是 `mvid`；返回简介、发行日期、互动数据与 `brs` |
| MV 播放 | `GET /api/song/enhance/play/mv/url?id=<id>&r=<br>` | `r` 为 240/480/720/1080；返回短时效 mp4 直链 |
| 播放地址 | `GET /api/song/enhance/player/url/v1` | `ids=[id]&level=...&encodeType=...` |
| 歌词 | `GET /api/song/lyric` | 行级 LRC + 翻译/罗马音 |
| 歌曲评论 | `GET /api/v1/resource/comments/R_SO_4_<id>` | `limit`、`offset`；同时返回 `hotComments` 与 `comments` |
| 相似歌曲 | `GET /api/v1/discovery/simiSong` | `songid`、`limit`、`offset`；不是 `/simi/song` |
| 歌单详情 | `GET /api/v6/playlist/detail` | `n=10&s=8`；`trackIds` 完整，`tracks` 只是预览 |
| 歌单全量曲目 | `GET /api/v3/song/detail` | 按 `trackIds` 顺序每批 200 个请求；`c` 参数实测 231 可用、232 返回 `code=400` |
| 我的歌单 | `GET /api/user/playlist` | 先取 `profile.userId`；`limit` 省略时自动翻页 |
| 搜索歌单 | `POST /api/cloudsearch/pc` | 表单 `s`、`type=1000`、`limit`、`offset`、`total=true` |
| 歌单广场 | `GET /api/playlist/list` | `cat`、`order=hot`、`limit`、`offset`、`total=true`；`order=new` 当前为空 |
| 官方榜单 | `GET /api/toplist` | 返回榜单歌单，详情继续走 `playlist_detail` |
| 创建 / 改名 / 描述 / 标签 | `/api/playlist/create`、`/update/name`、`/desc/update`、`/tags/update` | 写操作要求 `MUSIC_U` + `__csrf`；标签用 `;` 分隔 |
| 加 / 删曲目 | `POST /api/playlist/manipulate/tracks` | `op=add/del`、`pid`、`trackIds=JSON`、`imme=true` |
| 删除歌单 | `POST /api/playlist/remove` | `ids=JSON`；不要用 `/playlist/delete` |
| 收藏 / 取消收藏 | `POST /api/playlist/subscribe` / `unsubscribe` | `id` + `csrf_token` |

`NeteaseWebPlatform::playlist_detail_with_tracks` 一次返回歌单元数据与按
`trackIds` 顺序拉取的全量曲目，供 TUI 打开歌单时使用；不会把详情附带的
前 10 首 `tracks` 当成完整歌单。

## 能力与边界

`Platform::capabilities()` 声明全部可选能力为 `true`：歌单搜索/我的歌单/广场/
榜单/写操作、专辑/歌手/MV 详情、每日推荐、喜欢列表与红心写操作。TUI 据此显示
完整的歌单与账号曲目入口。

| 能力 | 匿名 | 登录后 |
|---|---|---|
| 搜索 / 详情 / 歌词 | ✅ | ✅ |
| 免费曲取流 | ✅ | ✅ |
| 付费 / 会员曲 | 空 URL + `code=-110` -> `NeedsAccount` | 有权限才返回 URL |
| 高音质 | 平台可能静默降级 | 按账号权限返回 |
| 歌单详情 / 全量曲目 / 搜索 / 广场 / 榜单 | ✅ | ✅ |
| 我的歌单 / 写操作 | ❌ | ✅（需 `__csrf`） |
| 账号资料 / 喜欢列表 / 每日推荐 | ❌ | ✅ |
| 红心 / 取消红心 | ❌ | ✅（需 `__csrf`） |

播放地址的 `expi` 是短时效（常见 1200 秒），不会持久化。空 URL 永远不会
被当成成功；网页版也不缓存音频。

## TUI 账号曲目与歌单

账号级曲目：

- `y` 每日推荐，`H` 我喜欢的音乐；
- `L` 切换选中曲目红心，`u` 刷新账号曲目列表；
- Enter 播放、`a` 入队、Esc 关闭。

歌单浏览和管理直接调用 `NeteaseWebPlatform` 的网页版接口：

- `p` 搜索歌单，`m` 我的歌单，`f` 广场，`t` 官方榜单；
- Enter 打开详情并拉取 `trackIds` 全量曲目；
- 详情中 Enter 播放、`a` 入队；
- `e` 改名、`i` 改描述、`T` 改标签、`A` 加歌、`x` 移除选中曲目；
- `S` 收藏/取消收藏、`D` 删除（输入 `yes` 确认）。

## 已知坑

| 坑 | 说明 |
|---|---|
| 直连路径不是社区封装 | 搜索是 `POST /api/cloudsearch/pc`，不是 `/cloudsearch` |
| 二维码 `type=3` | key/轮询走 `interface.music.163.com` 的表单 POST；二维码内容是 `music.163.com/login?codekey=...` |
| 网页登录路由 | 手机号/邮箱必须走 `/api/w/login/cellphone`、`/api/w/login`；旧 `/api/login` 实测 `401` |
| 登录风控 | `-460` 是上游风控，映射为 `RiskControl`；不重试、不伪造成功 |
| 失败响应 Cookie | 先校验 `code`，成功后才合并 JSON `cookie`，避免失败响应污染现有会话 |
| 匿名可搜索但付费曲不可播 | 空 URL + `code=-110` 必须显式映射成 `NeedsAccount` |
| 登录态看 `MUSIC_U` | `__csrf` 参与写操作；Cookie 文件权限必须是 `0600` |
| 高音质会降级 | 请求 `lossless` 可能返回 `exhigh`，按响应 `level/br` 标注实际音质 |
| 数字 id | 网页版 id 是数字 id，不要与其他平台的 id 混用 |
| 歌单详情只给预览 | `trackIds` 完整，`tracks` 默认只有前 10 首；全量按 `trackIds` 分批走 `/api/v3/song/detail` |
| 网页歌单删除路由 | 真正可用的是 `/api/playlist/remove`；`/playlist/delete` 返回 400 |
| 歌单写操作缺 CSRF | 只有 `MUSIC_U` 不够，Cookie 必须有非空 `__csrf`，否则明确报错 |
| 歌单字段可能为 null | 榜单/广场的 `subscribed`、`tags`、`trackIds` 等可能为 `null`，DTO 需按空值处理 |
| 喜欢列表顺序 | 网页播放器顺序来自“我喜欢的音乐”歌单的 `trackIds`；`/api/song/like/get` 只作兼容回退 |
| 喜欢读取路由 | 旧回退接口用 `GET /api/song/like/get`；`GET /api/song/like` 返回 400 |
| 喜欢写入参数 | 红心用 `trackId` / `userid` / `like` / `csrf_token`，不是社区 `/like` 的 `id` |
| 每日推荐路由 | 网页直连是 `GET /api/v1/discovery/recommend/songs`；`/api/recommend/songs` 与 `/api/v1/recommend/songs` 均 404 |
| 账号统计容错 | 账号身份成功但统计子请求失败时，只把对应统计留空，不应整页失败 |
| 评论热门列表不认 limit | `hotComments` 可能固定返回 15 条，客户端必须按请求条数截断 |
| 相似歌曲参数名 | 直连接口用 `songid`；传 `id` 返回 `code=400`，且可能固定返回至少 5 条 |
| 歌手对象字段重复 | `/api/v1/artist/<id>` 的 `artist.followed` 可能重复出现，严格 `serde` 会报 duplicate field；先转 `Value` 去重再映射 |
| 歌手热门歌曲上限 | `hotSongs` 通常最多 50 首，`more=true` 表示上游还有更多，不能当成全部作品 |
| MV 详情参数名 | 网页直连接口用 `id`；传 `mvid` 或走 `/api/mv/detail` 不会返回数据 |
| MV 播放双层状态码 | 顶层 `code=200` 不代表成功，必须同时检查 `data.code`；空 URL 报 `Unavailable` |
| MV 文件大小可能为浮点 | `brs[].size` / `data.size` 实测可能是 `19440528.0`，DTO 用 `opt_u64` 兼容 |

## 文件状态

| 文件 | 状态 |
|---|---|
| `mod.rs` / `search.rs` / `load.rs` | ✅ 模块导出 + 参数构造 |
| `detail.rs` / `playlist.rs` / `user.rs` / `auth.rs` | ✅ 参数构造 |
| `lyric.rs` / `recommend.rs` / `comment.rs` / `rank.rs` | ✅ 参数构造 |
| `suggest.rs` / `radio.rs` | ✅ 参数构造 |
| `web/` | ✅ status / search / search_suggestions / song_detail / album_detail / artist_detail / mv_detail / mv_play_url / probe / play_url / lyric / comments / similar_songs / 歌单读写 + 网页二维码/手机号密码/短信/邮箱登录 |

## 凭据字段

| 字段 | 作用 |
|---|---|
| `MUSIC_U` | 核心登录态 |
| `__csrf` | 网页写操作校验 |
| `NMTID` | 辅助标识 |
