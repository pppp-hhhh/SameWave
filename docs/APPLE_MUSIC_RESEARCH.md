# Apple Music 接口调研

> 调研日期：2026-12-07
>
> 本文只记录公开接口事实、官方与社区方案、适配边界；不记录私钥、Developer Token、
> Music User Token、Cookie、`amp-api` 私有路由参数，也不记录任何 DRM 解密、
> 地区绕过或账号池实现。
>
> 结论先行：Apple Music 的官方 REST 接口覆盖目录搜索、详情、榜单、个人库读取和
> 部分歌单写入，但**不提供整曲音频直链、歌词正文或评论**。完整播放必须通过
> MusicKit；社区客户端大多转向网页播放器的未公开接口并抓取浏览器会话，不适合
> 作为本仓库的稳定依赖。

## 一、调研范围与方法

### 1.1 证据来源

| 来源 | 用途 | 标记 |
|---|---|---|
| Apple Music API 官方文档 `developer.apple.com/documentation/applemusicapi` | 端点、参数、字段、状态码 | 【官方】 |
| MusicKit、MusicKit for Web、MusicKit for Android 文档 | 授权、Token 管理、完整播放 | 【官方】 |
| Apple Music Feed 文档 | 批量目录导出与使用限制 | 【官方】 |
| iTunes Search API（Apple Services Performance Partners） | 匿名搜索、30 秒试听、条款 | 【官方】 |
| Apple RSS Marketing Tools | 地区榜单 | 【官方】 |
| GitHub API 与社区仓库 README、源码目录 | 项目状态、许可、实现路线 | 【社区】 |
| 2026-12-07 的本地 HTTP 实测 | RSS CN、iTunes US/CN 的可见行为 | 【实测】 |
| 本仓库 `crates/music-core`、`crates/music-adapter` | `Platform` 模型与适配约束 | 【仓库】 |

### 1.2 调研方法

1. 官方文档站是 DocC 生成的页面，正文可以按同一路径的 JSON 读取。本文按端点
   逐项提取 `path`、`query`、`limit`、`status`，再用示例响应校对字段名。
2. 对搜索结果、批量歌曲、歌单、榜单、个人库、评分与推荐分别建立端点清单，
   区分“目录资源”和“个人库资源”。
3. 对 MusicKit 与 Apple Music API 分开记录：前者负责授权和播放，后者负责
   元数据、个人库和写操作，不能把两者的能力混在一起。
4. 社区项目只读取公开 README、许可证与仓库元数据，记录它们采用的路线和限制；
   不复制私有路由、Token 抓取代码或解密实现。
5. 最后对照本仓库的 `PlatformId`、`Platform` trait、`PlayUrl`、`Availability`
   与能力表，标出不能直接映射的部分。

### 1.3 结论摘要

1. **Apple Music 有官方 REST，但它不是“取流 API”。**
   `https://api.music.apple.com/v1` 提供目录、个人库、榜单、推荐、评分和歌单
   写入；歌曲对象里的 `playParams` 是给 MusicKit 的播放参数，不是 HTTP 音频
   直链。〔官方〕
2. **完整播放必须走 MusicKit。**
   Apple 平台用 Swift MusicKit，Web 用 MusicKit JS，Android 用 MusicKit for
   Android。官方 REST 只提供约 30 秒的 `previews[]` 试听。`previews` 的使用
   受 Apple 媒体条款约束，不能当完整曲库。〔官方〕
3. **Developer Token 是 JWT/ES256。**
   Header 需要 `kid`（10 位 Key ID），Claims 需要 `iss`（Team ID）、`iat`、
   `exp`；`exp` 距当前时间不得超过 `15777000` 秒（约 6 个月）。Web 可加
   `origin` 限制来源。需要 Apple Developer Program 与 MusicKit 私钥。〔官方〕
4. **个人数据还要 Music User Token。**
   Apple 平台与 MusicKit Web 会自动管理；Android 需要手动获取；直接发 REST
   请求时要自己带 `Music-User-Token`。它不是账号密码，也不是可共享的 Cookie。
   〔官方〕
5. **官方 REST 没有歌词正文。**
   歌曲只有 `hasLyrics` 布尔值；没有评论、社交、相似歌曲的公开端点。社区项目
   使用的逐字歌词、Replay、pins 等属于私有接口，需要 privileged developer
   token，不能作为本仓库依赖。〔官方 + 社区〕
6. **搜索分目录搜索和库内搜索两套。**
   目录搜索走 `/catalog/{storefront}/search`，库内搜索走 `/me/library/search`；
   前者 `types` 是 `songs`、`albums` 等，后者是 `library-songs`、
   `library-albums` 等，不能混用。〔官方〕
7. **分页必须跟随 `next`。**
   批量歌曲 `ids` 最多 300 个，ISRC 查询最多 25 个；目录搜索 `limit` 默认 5、
   最大 25；榜单默认 20、最大 200。响应里的 `next` 是子路径，不要自己拼
   offset。〔官方〕
8. **官方写操作有边界。**
   可创建歌单、向歌单加曲、把资源加入库、Favorite、Like/Dislike 评分；官方
   文档没有公开的删除歌单、删曲、改名、排序端点。社区 Python 客户端能通过私有
   `amp-api` 做这些事，但那不是官方能力。〔官方 + 社区〕
9. **社区方案分两条路线。**
   Musish、Cider 1、trax 一类走官方 Developer Token + MusicKit JS；Cider 2 闭源，
   并明确说明 MusicKit.js 无法解密 lossless。`sync-fm/applemusic-api`、
   `LunaParker/apple-music-py`、`amsync` 一类直接使用网页播放器的 `amp-api`，
   靠浏览器会话抓 token；能力强但不稳定、条款风险高。〔社区〕
10. **本仓库不能直接把 Apple 塞进现有 `play_url`。**
    `Platform::play_url` 要求返回可播放的 HTTP 直链；Apple 官方 REST 没有整曲
   直链。若要做，只能选“只做搜索/详情/迁移”“只返回 30 秒 `Preview`”或
   “把完整播放交给独立的 MusicKit 后端”三条路线之一。当前任务只做调研，
   不新增 `PlatformId::AppleMusic`，也不写适配器。

## 二、官方 Apple Music API 基础

### 2.1 域名与路径

【官方】请求根路径：

```text
https://api.music.apple.com/v1
```

根路径下的主要资源分组：

| 路径 | 含义 |
|---|---|
| `/catalog/{storefront}/...` | 公开 Apple Music 目录 |
| `/me/...` | 用户个人库、评分、推荐、历史等个性化数据 |
| `/storefronts` | 可用地区与语言；不隶属于 `/catalog` 或 `/me` |

- `{storefront}` 是 iTunes Store 地区，使用 ISO 3166 alpha-2，例如 `cn`、`us`。
  目录请求必须带 storefront。
- `l` 是本地化语言标签，例如 `l=zh-CN`；不传时使用该 storefront 的默认语言。
- 目录资源与个人库资源使用不同的 ID 体系；个人库曲目可能在 `playParams` 里
  带 `catalogId`，但不能把 library ID 当成 catalog ID 直接跨接口使用。

### 2.2 请求头

| Header | 适用场景 | 说明 |
|---|---|---|
| `Authorization: Bearer <developer token>` | 所有请求 | 证明调用方是受信任的 Apple Developer |
| `Music-User-Token: <music user token>` | `/me/...` 和个人数据 | 代表用户已授权该 App 访问其 Apple Music 数据 |
| `Content-Type: application/json` | `POST` / `PUT` | 写入请求的 JSON body |
| `Accept: application/json` | 可选 | 期望 JSON 响应 |

注意：

- Developer Token 是 JWT，不是普通 API Key；私钥只用于签发 Token，不能下发到
  客户端或仓库。
- 直接 REST 访问时用官方 Header `Music-User-Token`。社区网页私有接口常见
  `Media-User-Token`，两者不要混用。
- 不要把 Token 写进日志、错误信息、埋点或崩溃上报。

### 2.3 响应结构

【官方】常见响应形态：

| 形态 | 关键字段 | 说明 |
|---|---|---|
| 资源集合 | `data` | 单个或多个资源对象 |
| 结果型响应 | `results` | 搜索、榜单等按类型分组的结果 |
| 关系响应 | `data` + `next` | 歌单曲目、专辑曲目等关系集合 |
| 错误响应 | `errors` | 一个或多个错误对象，HTTP 状态码表示主错误 |
| 分页响应 | `next` | 下一页的子路径；跟随它继续请求 |

补充：

- 单个资源不存在：`404`，响应没有 `data`。
- 批量按 ID 请求，若一个都不存在：仍可能是 `200`，但 `data` 为空数组。
- 写操作成功但无 body：`204 No Content`。
- 加入库、Favorite 等异步接受：`202 Accepted`，不代表立即可见。

### 2.4 状态码

| 状态码 | 含义 | 处理建议 |
|---|---|---|
| `200 OK` | 请求成功 | 正常解析 `data` / `results` |
| `201 Created` | 资源创建成功 | 新建歌单成功 |
| `202 Accepted` | 已接受，异步生效 | 加入库 / Favorite 后不要立即断言失败 |
| `204 No Content` | 成功但无 body | 加曲、删除评分等写操作成功 |
| `400 Bad Request` | 参数或请求体不合法 | 检查 `types`、`ids`、JSON 结构 |
| `401 Unauthorized` | Developer Token 缺失、无效、过期或算法不对 | 重新签发 Developer Token |
| `403 Forbidden` | Music User Token 无效或权限不足 | 重新授权用户，检查 Token 是否过期 |
| `404 Not Found` | 单个资源不存在 | 标记为不可用，不要当成网络错误 |
| `429 Too Many Requests` | 触发限流 | 指数退避，降低并发；Apple 未公开阈值 |
| `5xx` | Apple 服务端错误 | 有限重试并上报，不要无限重放 |

### 2.5 分页与上限

【官方】文档中的常用上限：

| 端点 | 参数 | 默认 | 最大 |
|---|---|---|---|
| 目录搜索 | `limit` | 5 | 25 |
| 搜索建议 | `limit` | 5 | 10 |
| 库内搜索 | `limit` | 5 | 25 |
| 榜单 | `limit` | 20 | 200 |
| 最近播放 | `limit` | 10 | 10 |
| 最近播放单曲 | `limit` | 30 | 30 |
| 库歌单曲目关系 | `limit` | 25 | 100 |
| 批量歌曲 `ids` | `ids` | — | 300 |
| 批量 ISRC 查询 | `filter[isrc]` | — | 25 |
| 等价地区歌曲 | `filter[equivalents]` | — | 300 |

分页规则：

- 成功响应可能带 `next`，它是完整子路径，例如
  `/v1/me/library/playlists?offset=25`。
- 跟随 `next` 继续请求，不要自己拼 `offset` 或猜测总数。
- 建议设置单次同步上限和总页数上限，避免一次拉取整个大库。

## 三、认证与 MusicKit

### 3.1 两层凭据

| 凭据 | 代表什么 | 谁需要 |
|---|---|---|
| Developer Token | 开发者/App 的身份 | 所有 Apple Music API 请求 |
| Music User Token | 某个用户对该 App 的授权 | `/me/...` 和个人数据 |

两者都不是账号密码，也都不能当作可共享的账号池凭据。

### 3.2 Developer Token

【官方】生成规则：

- 算法：`ES256`，即 ECDSA P-256 + SHA-256。
- Header：`alg=ES256`，`kid` 为 10 位 Key ID。
- Claims：`iss` 为 10 位 Team ID，`iat` 为签发时间，`exp` 为过期时间。
- `exp` 距当前 Unix 时间不得超过 `15777000` 秒（约 6 个月）。
- Web 客户端可加 `origin`，只允许来自指定 Origin 的请求使用该 Token。

前置条件：

- Apple Developer Program 会员。
- 在开发者后台创建 MusicKit identifier 与私钥（`.p8`）。
- 私钥只在服务端/本机签名流程中使用，不能打进客户端包，也不能提交到仓库。

管理建议：

- 把 Developer Token 视为敏感凭据，设置自动轮换和过期告警。
- 签名私钥放系统钥匙串或外部 Secret 管理；不写入日志。
- 401 时先检查 `alg`、`kid`、`iss`、`exp` 与系统时间，再考虑重新签发。

### 3.3 Music User Token

【官方】获取方式：

| 平台 | 管理方式 |
|---|---|
| iOS / iPadOS / macOS / tvOS / watchOS / visionOS | Swift MusicKit 自动管理 |
| Web | MusicKit JS 自动为 Apple Music API 请求附加 |
| Android | 需按 MusicKit for Android 文档手动获取 |
| 直接 REST | 自己把 Token 放到 `Music-User-Token` Header |

特点：

- 代表用户对某个开发者 App 的授权，不应跨用户共享，也不应做账号池。
- 可能因用户撤销授权、Token 过期或账号状态变化而失效；失效时回到重新授权。
- 不写日志、不放进 URL、不做跨设备同步承诺。

### 3.4 MusicKit

【官方】MusicKit 是播放与模型层，和 REST 的分工如下：

| 能力 | Apple Music API（REST） | MusicKit |
|---|---|---|
| 目录搜索 / 详情 | 有 | 有模型层封装 |
| 个人库读取 | 有，需要 User Token | 有 |
| 歌单创建 / 加曲 | 有，官方文档列出 | 有部分封装 |
| 完整音频播放 | **没有** | 有，受订阅、DRM 与平台能力约束 |
| 歌词正文 | 没有公开端点 | 不作为公开 REST 能力使用 |
| 评论 / 社交 | 没有 | 没有 |

平台形态：

- **Swift MusicKit**：Apple 平台首选，提供 `ApplicationMusicPlayer`、
  `SystemMusicPlayer` 等播放器与自动 Token 管理。
- **MusicKit JS**：Web 端通过 `MusicKit.configure({ developerToken, app })` 配置，
  调用 `authorize()` 后得到 `musicUserToken`；播放发生在浏览器/MusicKit 内部。
- **MusicKit for Android**：提供 Android 端模型与播放能力，User Token 需按文档
  手动管理。

关键边界：

- `playParams` 不是 URL。它告诉 MusicKit “播放哪个资源、用什么类型”，不能拿去
  当 `audio/mpeg` 直链。
- 完整播放依赖 FairPlay/DRM 与 MusicKit 播放器；不要尝试解密或提取音频。
- Cider 2 的公开 README 明确说明：MusicKit.js 无法解密 lossless，因此其
  Web 端无法提供无损；原生 MusicKit 的能力要按平台和账号另行验证。〔社区〕

### 3.5 授权流程

Apple 平台：

1. 在 `Info.plist` 提供 `NSAppleMusicUsageDescription`。
2. 调用 `MusicAuthorization.request()` 获取用户许可。
3. 配置 MusicKit / 使用系统自动 Token 管理。
4. 用 MusicKit 播放器加载 `Song`、`Album`、`Playlist` 等模型。

Web：

1. 由开发者托管一个 MusicKit JS 页面。
2. 用 Developer Token 配置 `MusicKit.configure`。
3. 调用 `authorize()`，让用户在自己的 Apple 账号下授权。
4. 从 MusicKit 实例读取 `musicUserToken`，后续请求由 MusicKit 自动附加。
5. Developer Token 若带 `origin`，页面 Origin 必须在允许列表中。

直接 REST：

1. 在服务端/本机生成 Developer Token。
2. 通过 MusicKit（Apple 平台/Web/Android）完成用户授权，取得 User Token。
3. 每个 `/me` 请求同时带 `Authorization` 与 `Music-User-Token`。

与本仓库的差异：

- Apple 没有二维码登录，也没有“导入网页 Cookie”这种等价流程。
- 现有 `LoginMethodKind` 只覆盖扫码和 Cookie 导入；接 Apple 需要新增 OAuth/
  Token 授权类登录方式，或把 Apple 作为独立的外部授权流程。

### 3.6 凭据落盘

若将来实现，最低要求：

- Developer Token 私钥与 Token 不进入仓库、日志、埋点或错误上报。
- Music User Token 只存在本机，文件权限至少 `0600`，优先系统钥匙串。
- 不把 Token 拼进 URL；统一走 Header。
- 刷新/轮换失败时明确提示重新授权，不静默降级到匿名个人库请求。

## 四、目录搜索与资源

### 4.1 搜索端点

| 能力 | 端点 | 关键参数 | 说明 |
|---|---|---|---|
| 目录搜索 | `GET /v1/catalog/{storefront}/search` | `term`、`types`、`limit`、`offset`、`l` | 搜索公开目录 |
| 搜索建议 | `GET /v1/catalog/{storefront}/search/suggestions` | `term`、`kinds`、`types`、`limit`、`l` | `kinds=terms` 或 `topResults` |
| 搜索提示 | `GET /v1/catalog/{storefront}/search/hints` | `term`、`limit`、`l` | 输入联想/提示 |
| 库内搜索 | `GET /v1/me/library/search` | `term`、`types`、`limit`、`offset`、`l` | `types` 必填，使用 `library-*` |

参数要点：

- `term` 需要 URL 编码；文档示例用 `+` 表示空格。
- 目录搜索的 `types` 支持 `activities`、`albums`、`apple-curators`、`artists`、
  `curators`、`music-videos`、`playlists`、`record-labels`、`songs`、`stations`。
- 目录搜索可加 `with=topResults`，让响应带一个 `topResults` 分组。
- 库内搜索的 `types` 支持 `library-albums`、`library-artists`、
  `library-music-videos`、`library-playlists`、`library-songs`。
- 搜索响应通常是 `results` 映射，每个类型下有自己的 `data`，可能还有 `next`。

### 4.2 统一分类映射

| 本仓库统一分类 | Apple 目录类型 | 备注 |
|---|---|---|
| 单曲 | `songs` | 主力 |
| 专辑 | `albums` | 有曲目关系 |
| 歌手 | `artists` | 有专辑/单曲关系 |
| 歌单 | `playlists` | 目录歌单与个人库歌单不同 |
| MV | `music-videos` | 详情可读，直链不可得 |
| 电台/Station | `stations` | 播放仍走 MusicKit |
| 策展人/厂牌 | `curators`、`apple-curators`、`record-labels` | 不是本仓库核心分类 |
| 歌词 | 无 | 只有 `hasLyrics` 布尔值 |
| 评论/用户 | 无 | 官方没有社交接口 |

### 4.3 歌曲字段

【官方】`Song` 的常用属性：

| 字段 | 类型 | 用途 |
|---|---|---|
| `id` | string | 目录歌曲 ID |
| `isrc` | string | 跨平台匹配的最佳键 |
| `name` | string | 曲名 |
| `artistName` | string | 歌手展示名 |
| `albumName` | string | 专辑名 |
| `durationInMillis` | integer | 时长，毫秒 |
| `trackNumber` / `discNumber` | integer | 专辑内序号 |
| `releaseDate` | string | 发行日期 |
| `artwork.url` | string | 封面模板，含 `{w}x{h}` 占位 |
| `playParams` | object | MusicKit 播放参数，不是 URL |
| `previews[]` | array | 试听；`url` 通常约 30 秒，可能有 `hlsUrl` |
| `hasLyrics` | boolean | 是否有歌词，正文不可得 |
| `audioVariants` | array | `dolby-atmos`、`dolby-audio`、`hi-res-lossless`、`lossless`、`lossy-stereo` |
| `contentRating` | string | `clean` / `explicit` |
| `inFavorites` | boolean | 是否在用户 Favorite 中 |
| `isAppleDigitalMaster` | boolean | 是否 Apple Digital Master |
| `url` | string | Apple Music 分享页，不是音频 |

映射到本仓库 `Track`：

- `source_id` 用目录歌曲 `id`，但需要额外保存 storefront；否则跨区同曲会冲突。
- `duration_secs` 由 `durationInMillis / 1000` 得到，注意取整。
- `cover_url` 把 `artwork.url` 的 `{w}x{h}` 替换成目标尺寸。
- `artists` 可先用 `artistName` 构造；要拿 artist ID 需再查关系。
- `album_id` 可从歌曲的 `relationships.albums` 取，或单独请求专辑。
- `isrc` 是目前最可靠的跨平台匹配键；不要只靠标题与歌手。

### 4.4 详情与批量

| 能力 | 端点 | 说明 |
|---|---|---|
| 单曲详情 | `GET /v1/catalog/{storefront}/songs/{id}` | 支持 `include` 关系 |
| 批量歌曲 | `GET /v1/catalog/{storefront}/songs?ids=...` | 最多 300 个 ID |
| ISRC 查询 | `GET /v1/catalog/{storefront}/songs?filter[isrc]=...` | 最多 25 个 ISRC |
| 等价地区歌曲 | `GET /v1/catalog/{storefront}/songs?filter[equivalents]=...` | 最多 300 个源 ID |
| 专辑 | `GET /v1/catalog/{storefront}/albums/{id}` | 可带曲目关系 |
| 歌手 | `GET /v1/catalog/{storefront}/artists/{id}` | 可带专辑/单曲关系 |
| 歌单 | `GET /v1/catalog/{storefront}/playlists/{id}` | 可带 `tracks` 关系 |
| MV | `GET /v1/catalog/{storefront}/music-videos/{id}` | 详情可读，播放走 MusicKit |

注意事项：

- 一个 ISRC 可能返回多首歌曲（同录音的不同版本/地区），需要按标题、歌手、
  发行日期、时长做二次筛选。
- `filter[equivalents]` 用于“同一个录音在目标 storefront 的可用版本”，不是
  跨平台匹配。
- 关系请求可能分页；不要假设一次 `include=tracks` 就拿到全部曲目。

### 4.5 榜单

【官方】：

```text
GET /v1/catalog/{storefront}/charts
```

常用参数：

| 参数 | 值 | 说明 |
|---|---|---|
| `types` | `songs`、`albums`、`playlists`、`music-videos` | 必填 |
| `chart` | `most-played` | 不传时可先取全部榜单 |
| `genre` | genre ID | 按曲风筛选 |
| `limit` | 默认 20，最大 200 | 每个榜单的条数 |
| `offset` | 分页 | 优先跟随 `next` |
| `with` | `cityCharts`、`dailyGlobalTopCharts` | 非标准榜单集合 |

响应是 `results`，每个类型下是 `Chart` 数组；`Chart.data` 才是资源列表。
映射到本仓库 `RankingBoard` / `Playlist` 时需要额外构造标题、封面和曲目关系。

### 4.6 Storefront

| 端点 | 用途 |
|---|---|
| `GET /v1/storefronts` | 列出可用 storefront 与支持语言 |
| `GET /v1/me/storefront` | 读取当前用户 storefront |

要点：

- storefront 影响可售/可播内容、目录 ID 和本地化文案。
- 同一录音在不同 storefront 可能有不同 catalog ID；跨区同步优先 ISRC。
- `l` 只影响语言，不改变 storefront 的版权范围。

### 4.7 搜索建议与提示

- `search/suggestions` 适合输入联想；`kinds=terms` 返回词条，
  `kinds=topResults` 返回热门资源。
- `search/hints` 更适合轻量提示；`limit` 默认 10。
- 两者都不等于完整搜索，最终仍要回到 `search`。

## 五、个人库、歌单写入、收藏与历史

### 5.1 个人库读取

【官方】个人库资源族使用 `me/library/{type}`：

| 能力 | 端点 |
|---|---|
| 库内歌曲 | `GET /v1/me/library/songs` |
| 库内专辑 | `GET /v1/me/library/albums` |
| 库内歌手 | `GET /v1/me/library/artists` |
| 库内歌单 | `GET /v1/me/library/playlists` |
| 库内 MV | `GET /v1/me/library/music-videos` |
| 库内搜索 | `GET /v1/me/library/search` |
| 歌单曲目 | `GET /v1/me/library/playlists/{id}/tracks` |

歌单曲目关系：

- `limit` 默认 25、最大 100。
- 必须跟随 `next` 才能取全量。
- 库内曲目 ID 与目录 ID 不同；`playParams.catalogId` 可指向目录版本。

### 5.2 歌单写入

【官方】当前公开文档列出的写操作：

| 操作 | 端点 | 成功状态 |
|---|---|---|
| 新建库歌单 | `POST /v1/me/library/playlists` | `201 Created` |
| 向库歌单加曲 | `POST /v1/me/library/playlists/{id}/tracks` | `204 No Content` |
| 把资源加入库 | `POST /v1/me/library?ids[...]` | `202 Accepted` |
| 加入 Favorite | `POST /v1/me/favorites?ids[...]` | `202 Accepted` |
| 设置歌曲评分 | `PUT /v1/me/ratings/songs/{id}` | `200 OK` |
| 读取歌曲评分 | `GET /v1/me/ratings/songs/{id}` | `200 OK` |
| 删除歌曲评分 | `DELETE /v1/me/ratings/songs/{id}` | `204 No Content` |

加入库和 Favorite 的 `ids[...]` 是必填查询参数，按资源类型分组，例如
`ids[albums]=1577502911`；不能只发空 `POST`。评分请求体需要明确 `type` 与
`attributes.value`：

```json
{
  "type": "rating",
  "attributes": {
    "value": 1
  }
}
```

`value=1` 表示 Like，`value=-1` 表示 Dislike；只有这两种取值。

新建歌单请求体大致形态：

```json
{
  "attributes": {
    "name": "迁移歌单",
    "description": "optional"
  },
  "relationships": {
    "tracks": {
      "data": [
        { "id": "1440806041", "type": "songs" }
      ]
    }
  }
}
```

加曲请求体：

```json
{
  "data": [
    { "id": "1440806041", "type": "songs" }
  ]
}
```

写入注意：

- 加入库 / Favorite 是 `202 Accepted`，可能有延迟；不要立即用“列表里没有”
  断言失败。可先按返回的 ID 单资源查询，或等待后重试。
- 评分只有 Like / Dislike 两种，不是 1–5 星；不要把它映射成五星评分。
- 官方文档没有公开的删除歌单、删曲、改名、排序端点。社区 Python 客户端通过
  私有 `amp-api` 实现，不能写成官方能力。

### 5.3 推荐与历史

| 能力 | 端点 | 说明 |
|---|---|---|
| 默认推荐 | `GET /v1/me/recommendations` | 基于用户库/购买历史，支持 `limit`、`offset`、`include` |
| 最近播放 | `GET /v1/me/recent/played` | `types` 必填，`limit` 默认 10、最大 10 |
| 最近播放单曲 | `GET /v1/me/recent/played/tracks` | 单曲历史单独读取 |
| 重度循环 | `GET /v1/me/history/heavy-rotation` | 用户近期高频内容 |
| 用户 storefront | `GET /v1/me/storefront` | 当前地区 |

没有与网易云“每日推荐”、QQ“私人 FM”完全一一对应的端点；推荐是通用推荐流，
电台/Station 的播放仍走 MusicKit。

`GET /v1/me/recent/played` 的 `types` 只接受 `artists`、`curators`、`albums`、
`library-albums`、`playlists`、`library-playlists`、`stations`；要取最近播放的
单曲，应使用 `/v1/me/recent/played/tracks`，不要把 `songs` 塞进前者的 `types`。

### 5.4 个人库语义

- `inFavorites` 表示目录资源是否在用户 Favorite 中。
- 评分是 Like/Dislike，和 Favorite 不是同一概念。
- `library-songs` 里可能包含用户购买、导入或从 Apple Music 添加的内容，不能
  假定都在目录里有对应 ID。
- 同一首歌的 catalog ID 与 library ID 的评分会同步，但接口路径不同。

### 5.5 官方缺失项

| 能力 | 官方状态 | 说明 |
|---|---|---|
| 歌词正文 | 无 | 只有 `hasLyrics` |
| 评论/弹幕 | 无 | 没有社交接口 |
| 相似歌曲 | 无 | 只有用户级推荐，不是单曲相似 |
| 关注歌手列表 | 无公开端点 | 不能映射 `followed_artists` |
| 云盘上传/管理 | 无 | 个人库不是云盘 API |
| 用户资料/VIP 状态 | 无完整端点 | 只能读 storefront 等有限信息 |
| 歌单删除/改名/排序 | 官方文档未列出 | 社区私有接口才有 |

## 六、播放与歌词边界

### 6.1 官方 REST 不提供整曲直链

歌曲对象里和播放相关的只有：

- `previews[]`：公开试听，通常约 30 秒，可能有 `hlsUrl`。
- `playParams`：MusicKit 的播放参数，包含 `id`、`kind`，可能带 `isLibrary`、
  `catalogId`、`reporting`。
- `url`：Apple Music 分享页，不是音频文件。

官方 REST 没有 `audioUrl`、`m4a`、`flac` 或类似完整曲目 URL 字段。不要从
`playParams` 猜直链，也不要用社区私有接口的返回值当官方能力。

### 6.2 MusicKit 的播放能力

- Apple 平台：Swift MusicKit 播放器负责加载、DRM、音质和系统媒体控制。
- Web：MusicKit JS 在浏览器内播放；受浏览器、DRM、账号和地区影响。
- Android：MusicKit for Android 提供对应播放能力。

限制：

- 完整播放需要用户有相应 Apple Music 订阅/权限，并按 MusicKit 的授权流程使用。
- Cider 2 公开 README 明确说 MusicKit.js 无法解密 lossless，Web 端无法提供
  无损；不要据此推断原生 MusicKit 也不能，但必须逐平台验证。〔社区〕
- 不要实现 FairPlay 解密、音频提取、转存或再分发。

### 6.3 歌词

- 官方 REST 只返回 `hasLyrics` 布尔值，没有歌词正文。
- 社区 `MusanovaKit` 调用私有逐字歌词端点，需要 privileged developer token，
  README 明确标注“仅研究/内部工具，可能违反条款”。〔社区〕
- Musish 的歌词来自 Genius 后端，不是 Apple 官方歌词。〔社区〕
- 本仓库若接 Apple，`Platform::lyric` 只能返回 `NotImplemented`，或只展示
  “该曲有歌词”的标记；不能伪造歌词正文。

### 6.4 试听条款

iTunes Search API 文档对预览内容的要求〔官方〕：

- 仅用于推广 Apple Music / iTunes 内容，不得用于独立娱乐目的。
- 仅流式播放，不得下载、保存、缓存或与视频同步。
- 必须靠近商店徽章/推广链接，并按要求标注来源。

Apple Music API 的 `previews` 同样是试听资源。若以试听形式使用，应按 Apple
媒体条款保守处理：

- UI 明确标注“试听 30 秒”，不能伪装成完整播放。
- 不把试听文件写入本地缓存或转存。
- 不做批量下载、离线库或对外提供。

### 6.5 对本仓库的含义

`Platform::play_url` 当前语义是“返回可直接播放的 HTTP URL”。Apple 官方 REST
无法满足完整曲目；只有三种选择：

1. **只做元数据/迁移**：`probe` 和 `play_url` 返回 `NotImplemented` /
   `Unavailable`，Apple 只参与搜索、详情和歌单迁移。
2. **只做试听**：`probe` 返回 `Availability::Preview { seconds: 30 }`，
   `play_url` 返回 `previews[].url`，并在 UI 标记试听；遵守条款，不缓存。
3. **完整播放交给 MusicKit**：新增独立的播放后端/外部播放器抽象，不能把
   MusicKit 播放塞进 `PlayUrl`。

## 七、其他官方数据源

### 7.1 iTunes Search API

【官方】这是 Apple 面向推广场景的公开搜索接口，不是 Apple Music 订阅 API。

```text
https://itunes.apple.com/search
```

常用参数：

| 参数 | 说明 |
|---|---|
| `term` | 搜索词，必填，URL 编码 |
| `country` | ISO 3166 alpha-2，默认 `US` |
| `media` | `music` 表示音乐 |
| `entity` | `song`、`album`、`musicArtist`、`musicVideo` 等 |
| `attribute` | 限定按歌曲名、歌手名、专辑名等字段搜索 |
| `limit` | 1–200，默认 50 |
| `lang` | `en_us` / `ja_jp` |
| `explicit` | 是否包含 explicit 内容 |

能力与限制：

- 匿名可用，不需要 Developer Token。
- 返回 `previewUrl`，官方文档明确是 30 秒试听。
- 官方文档写明约 20 次/分钟，且建议大量使用时改用 Enterprise Partner Feed。
- 只能做搜索/查 ID/拿试听，不提供完整播放、个人库、歌单写入。
- 条款要求预览仅用于推广、仅流式播放，不得下载、保存、缓存或与视频同步，
  并且要靠近商店徽章。

本轮实测〔实测〕：

- `country=US&media=music&entity=song&term=jack+johnson&limit=2` 返回 2 条，
  含 `previewUrl` 等字段。
- `country=CN&media=music&entity=song&term=周杰伦&limit=2` 返回
  `resultCount: 0`。这只能说明该接口在该关键词/地区组合下没有返回结果，
  **不能推断 Apple Music 的中国目录为空**；Apple Music API 需要 Developer
  Token 才能验证。

### 7.2 Apple RSS Marketing Tools

【官方】公开榜单源，匿名可用：

```text
https://rss.marketingtools.apple.com/api/v2/{storefront}/music/most-played/{limit}/{songs|albums}.json
```

常用：

```text
https://rss.marketingtools.apple.com/api/v2/cn/music/most-played/10/songs.json
https://rss.marketingtools.apple.com/api/v2/us/music/most-played/25/albums.json
```

要点：

- `limit` 常用 10 / 25 / 50，具体以生成器页面为准。
- 返回 `feed.results`，含 `artistName`、`id`、`name`、`releaseDate`、
  `artistId`、`artistUrl`、`url` 等字段。
- 不是完整搜索、不是详情、不是播放 API，只适合做地区榜单/首页推荐位。
- 本轮实测 `cn` 的 songs 榜单正常返回中文歌曲、数字 ID 与 Apple Music URL。
  〔实测〕

### 7.3 Apple Music Feed

【官方】面向批量目录导出：

- 通过 Apple Media Feed API 请求导出。
- 数据格式为 Parquet，适合离线处理。
- 覆盖专辑、歌曲、歌手和流行度榜单等元数据。
- 每 24 小时完整刷新。

限制非常明确：

- 只能用于在 App 内**公开推广 Apple Music 内容**。
- 禁止用于内部系统/工具、禁止与第三方共享数据、禁止做音乐/艺人分析等
  非推广用途。

因此 Apple Music Feed **不适合本仓库**：这是个人自用的聚合播放器，不是
Apple Music 推广 App。

### 7.4 几种官方来源的定位

| 来源 | 鉴权 | 能拿到什么 | 能否完整播放 | 适合本仓库吗 |
|---|---|---|---|---|
| Apple Music API | Developer Token；个人数据再加 User Token | 目录、个人库、榜单、推荐、评分、歌单写入 | 否，交给 MusicKit | 可做元数据/迁移，不能直接取流 |
| MusicKit | Apple 平台自动 / Web 自动 / Android 手动 | 模型 + 播放能力 | 是，受订阅与 DRM 约束 | 只能作为独立播放后端 |
| iTunes Search API | 无 | 搜索、ID、30 秒 `previewUrl` | 否 | 可做匿名搜索/试听，条款严格 |
| Apple RSS | 无 | 地区榜单 | 否 | 可做榜单展示 |
| Apple Music Feed | Developer Token | 批量 Parquet 元数据 | 否 | 不适合，使用目的受限 |

## 八、社区方案

### 8.1 两条路线

社区项目基本分成两类：

1. **官方路线**：Developer Token + MusicKit JS/原生 MusicKit。
   优点是接口公开、鉴权路径明确；缺点是需要 Apple Developer Program、需要
   托管授权页面，完整播放仍受 MusicKit/DRM 约束。
2. **网页私有接口路线**：直接调用 `amp-api.music.apple.com`，从已登录的
   music.apple.com 网页会话中获取 Token/Cookie。
   优点是能力更全、接入快；缺点是未公开、可能随时变化、条款风险高，且通常
   需要浏览器自动化或手动抓包。

本仓库不应采用第二条路线：不实现 Token 抓取、不内置私有路由、不把网页会话
当长期凭据。

### 8.2 项目对照

以下状态来自 2026-12-07 的 GitHub API 与公开 README〔社区〕：

| 项目 | 技术栈 / 许可 | 最近提交 | 路线 | 对本项目的价值 |
|---|---|---|---|---|
| `Musish/Musish` | React + MusicKit JS；AGPL-3.0 | 2020-08-30 | 官方 REST + MusicKit JS | 可参考 Web 授权、搜索、播放流程；歌词另接 Genius |
| `ciderapp/Cider` | Electron + Vue 2；AGPL-3.0 | 2024-12-10，已归档 | MusicKit JS 桌面封装 | 只作历史参考，官方 README 已停止支持 |
| `ciderapp/Cider-2` | Vue/TS + Electron/.NET；闭源 | 2026-10-26 | 自有 MusicKit 服务/私有实现 | 公开仓库只做 issue tracking；README 可证明 MusicKit.js 的无损限制 |
| `sync-fm/applemusic-api` | TypeScript/Bun；MIT | 2026-06-23 | 非官方 `amp-api`，自动抓取会话 Token | 可参考端点类型化与 Token 管理设计；不应依赖 |
| `LunaParker/apple-music-py` | Python；MIT | 2026-11-21 | Playwright 登录 + `amp-api` | 可参考库读取/歌单增删改/ISRC 查询的产品形态；不应依赖 |
| `Random-Scientist/amsync` | Rust；MIT | 2025-04-19 | DevTools 抓 Token + ISRC 匹配 | 可参考换源匹配启发式；重复加歌与匹配缺口需注意 |
| `bomertech/trax` | TypeScript；无许可证字段 | 2026-02-19 | 官方 Developer Token + MusicKit JS User Token | 可参考官方路线的歌单迁移示例；无许可证不宜复制 |
| `rryam/MusanovaKit` | Swift；MIT | 2026-09-30 | 私有 privileged endpoints | 仅研究/内部工具；README 明确可能违反条款，不采用 |

### 8.3 逐项观察

**Musish**

- README 明确写的是 React + Apple MusicKit JS + 官方 Apple Music API。
- 使用 Apple 官方登录窗口，用户 Token 不经过第三方服务器；后端只处理歌词/
  艺人信息，歌词来自 Genius。
- 最后提交停在 2020-08-30，仓库未归档但已长期不活跃。
- 参考价值：Web 端如何用 Developer Token 配置 MusicKit、如何做搜索/播放；
  不适合直接作为现代 Rust 项目的依赖。

**Cider 1**

- Electron + Vue 2，仓库已于 2024-12-10 归档，README 明确不再提供支持。
- 依赖里有 MusicKit 类型，属于 MusicKit JS 桌面封装路线。
- 参考价值有限；只适合了解桌面端如何托管 MusicKit 页面。

**Cider 2**

- 公开仓库只做 issue tracking，源码闭源，许可证为 proprietary。
- README 明确列出限制：MusicKit.js 无法解密 lossless；crossfade 受音频管理
  限制；smart playlists、shared playlists 受 Apple 私有 API 限制。
- 这说明“用 Web MusicKit 做完整 Apple Music 客户端”本身就有硬边界，不适合
  作为本仓库“拿到直链”的依据。

**sync-fm/applemusic-api**

- `AuthType` 支持 `Scraped`、`DeveloperToken`、`UserTokenViaDevToken`、
  `UserTokenUnofficial`。
- 默认是自动抓取并校验网页会话 Token，直接面向 `amp-api`。
- 端点类型化做得较完整（专辑、歌手、歌曲、MV、搜索、提示、建议、关系）。
- 结论：可作为“社区如何组织 Apple Music 端点”的阅读材料；不引入依赖。

**LunaParker/apple-music-py**

- Alpha 状态，MIT；README 明确说目标就是 `amp-api.music.apple.com`。
- Playwright 打开 Chromium，让用户正常登录（含 2FA），抓取 developer JWT、
  `media-user-token` 和 cookies，缓存到 `~/.cache/applemusic/credentials.json`
  （POSIX 权限 `0600`）。
- 支持库读取、库搜索、ISRC 批量查询、歌单创建/更新/删除/加曲/删曲、库增删。
- 支持跟随 `next` 分页、429 退避与 `Retry-After`。
- 结论：它证明了社区客户端大量依赖私有 `amp-api`，也证明了“删除/改名/删曲”
  在私有接口里存在；这些都不是官方 REST 能力，不能写进本仓库的平台实现。

**Random-Scientist/amsync**

- Rust + MIT，Spotify → Apple Music 单向迁移。
- 从 DevTools 抓 bearer、media user token 和 cookies。
- 用 ISRC 找候选，再用标题/歌手的 Levenshtein 距离 + 发行日期差做启发式排序。
- README 明确说重复运行会重复加歌，且 ISRC 在 Spotify 有、Apple 没有时会匹配
  失败。
- 结论：匹配思路可参考；但它的凭据获取和重复写入问题不适合直接作为库。

**bomertech/trax**

- TypeScript，无许可证字段；用官方 `APPLE_TEAM_ID`、`APPLE_KEY_ID`、
  `APPLE_PRIVATE_KEY` 与 `APPLE_MUSIC_USER_TOKEN`。
- 通过 MusicKit JS 的 `authorize()` 获取 User Token，再按 ISRC 找 Apple Music
  曲目并加入歌单。
- 这是较接近“官方路线”的迁移示例；但仓库没有许可证，不能直接复制代码。

**rryam/MusanovaKit**

- Swift + MIT，封装私有 Apple Music 端点：逐字歌词、Replay、pins、taste、
  editorial rooms、social 等。
- README 明确要求 privileged developer token，并写明“仅研究/内部工具，
  生产使用可能违反 Apple 条款”。
- 结论：不采用；本仓库不实现私有歌词或 privileged token。

### 8.4 社区方案的共同结论

1. **官方路线的瓶颈是授权，不是端点。**
   Developer Token 需要开发者会员和私钥；User Token 需要 MusicKit 授权页面，
   没有二维码/Cookie 导入这种轻量替代。
2. **私有路线的瓶颈是稳定性与合规。**
   `amp-api` 未公开，Token 抓取依赖网页结构；Apple 可以随时改版。
3. **没有社区项目提供合法、稳定的完整曲目直链。**
   Cider 2 的无损限制、Musish/trax 的 MusicKit 播放、Python 客户端的私有接口，
   都指向同一个事实：完整播放属于 MusicKit/DRM，不属于 REST 元数据。
4. **可借鉴的只有工程方法。**
   端点类型化、ISRC 匹配、分页/429 处理、试听标记可以借鉴；Token 抓取、
   私有路由、解密、账号池一律不借鉴。

## 九、地区、限流与错误处理

### 9.1 Storefront 与地区

- storefront 是 ISO 3166 alpha-2，例如 `cn`、`us`、`jp`。
- 目录可用性、价格、语言、ID 都可能与 storefront 相关。
- `GET /v1/storefronts` 可列出现有 storefront 与支持语言；`GET /v1/me/storefront`
  读取当前用户地区。
- 跨区匹配优先 ISRC；不要把某个 storefront 的 catalog ID 当全局主键。
- 不要在没有授权的情况下做地区切换或代理绕过。

### 9.2 限流

| 来源 | 限流 | 处理 |
|---|---|---|
| Apple Music API | 官方只说明有速率限制，超限返回 `429`，未公开阈值 | 指数退避，降低并发，不无限重试 |
| iTunes Search API | 约 20 次/分钟 | 缓存搜索结果；批量场景改用官方 Feed |
| Apple RSS | 无公开数值 | 低频轮询，按榜单刷新周期缓存 |
| Apple Music Feed | 批量导出，24 小时刷新 | 不适合实时查询 |

### 9.3 错误映射到 `PlatformError`

若将来实现 Apple 适配器，建议映射：

| Apple 响应 | 本仓库错误 | 说明 |
|---|---|---|
| `401` | `Unauthorized` 或 `Config` | Developer Token 问题优先按配置错误处理 |
| `403` | `Unauthorized` | User Token 失效/权限不足 |
| `404` | `Unavailable` | 单曲/专辑不存在，不应当成网络错误 |
| `429` | `RiskControl` | 记录退避时间，不重放写操作 |
| `5xx` | `Network` | 有限重试，保留上下文 |
| `400` | `Config` 或 `BadResponse` | 参数/JSON 结构错误 |
| `202` / `204` | 成功 | 异步写入不要立即断言失败 |
| `200` + 空 `data` | `Unavailable` | 批量查询常见，不是异常 |

### 9.4 分页

- 统一跟随 `next`，不要假设 `offset` 一定是数字或固定步长。
- 对库歌单曲目，`limit` 上限 100；建议每页 50–100，记录 `next` 直到为空。
- 对搜索，`limit` 上限 25；需要更多结果时继续跟随 `next`。
- 对榜单，`limit` 上限 200；按 UI 需求取前 N 条即可。
- 对批量 ID，宁可按 300 分批；对 ISRC，按 25 分批。

### 9.5 安全

- Token 只在内存/钥匙串中使用，不写日志。
- 错误信息里不打印完整 Header，尤其 `Authorization` 和 `Music-User-Token`。
- 不把 Token 放 URL，避免被代理/访问日志记录。
- 写操作要有幂等/去重设计，避免重试导致重复加歌。

### 9.6 本轮实测

| 请求 | 结果 | 结论 |
|---|---|---|
| `GET https://rss.marketingtools.apple.com/api/v2/cn/music/most-played/10/songs.json` | `200`，返回中文榜单与数字 ID | 匿名榜单可用，CN storefront 有数据 |
| `GET https://itunes.apple.com/search?term=jack+johnson&country=US&media=music&entity=song&limit=2` | `200`，`resultCount=2` | iTunes Search 匿名可用，US 正常 |
| `GET https://itunes.apple.com/search?term=周杰伦&country=CN&media=music&entity=song&limit=2` | `200`，`resultCount=0` | 该接口在 CN/中文关键词下无结果，不能据此推断 Apple Music 目录为空 |

Apple Music API 本体（`api.music.apple.com`）没有 Developer Token，本轮未做真实
请求；相关端点、参数和限制均来自官方文档与示例响应。

## 十、与本仓库 Platform 模型的适配差异

### 10.1 当前模型

相关文件：

- `crates/music-core/src/model/platform.rs`：`PlatformId` 只有 `Netease`、
  `Kugou`、`QQ`、`Local`，`all()` 只返回三个网络平台。
- `crates/music-core/src/platform.rs`：`Platform` trait 定义了 `search`、
  `song_detail`、`playlist_*`、`probe`、`play_url`、`lyric`、`comments` 等。
- `crates/music-core/src/model/track.rs`：`Track` 用 `source + source_id` 作主键；
  `PlayUrl` 是 HTTP 直链；`Availability` 有 `Preview { seconds }`。
- `crates/music-adapter/src/lib.rs`：默认注册三个平台，测试也假定三个平台。
- 仓库约束：三个平台目录同构、上层只依赖 `Platform` trait、直链不持久化。

### 10.2 能力映射

| 本仓库能力 | Apple 官方端点 | 可行性 | 说明 |
|---|---|---|---|
| `search` | `/catalog/{storefront}/search` | 可用 | 目录搜索，`types` 映射 |
| 库内搜索 | `/me/library/search` | 可用 | 需要 User Token，类型不同 |
| `song_detail` | `/catalog/{storefront}/songs/{id}` 或批量 | 可用 | `durationInMillis` 等可映射 |
| `album_detail` | `/catalog/{storefront}/albums/{id}` | 可用 | 曲目关系需分页 |
| `artist_detail` | `/catalog/{storefront}/artists/{id}` | 可用 | 专辑/单曲关系需分页 |
| `mv_detail` | `/catalog/{storefront}/music-videos/{id}` | 可用 | 详情可读 |
| `mv_play_url` | 无官方直链 | 不可 | 播放走 MusicKit |
| `playlist_detail` | `/catalog/.../playlists/{id}` 或 `/me/library/playlists/{id}` | 可用 | 目录/库两种 ID |
| `playlist_tracks` | 关系端点 | 可用 | 跟随 `next`，库歌单上限 100 |
| `my_playlists` | `/me/library/playlists` | 可用 | 需要 User Token |
| `playlist_square` | 无直接等价 | 部分 | 只能用 charts/search 组合 |
| `toplist` | `/catalog/{storefront}/charts` | 可用 | 需要转换 `Chart` |
| `liked_songs` | 库歌曲 / Favorite | 部分 | 语义不完全一致 |
| `liked_write` | Favorite / Rating | 部分 | Like/Dislike ≠ 红心 |
| `listening_history` | `/me/recent/played` | 可用 | `limit` 最大 10 |
| `daily_recommendations` | `/me/recommendations` | 部分 | 不是“每日” |
| `personal_fm` | 推荐/Station | 部分 | 播放仍走 MusicKit |
| `comments` | 无 | 不可 | 官方无评论 |
| `similar_songs` | 无单曲相似端点 | 不可 | 只有用户级推荐 |
| `lyric` | 无正文 | 不可 | 只有 `hasLyrics` |
| `cloud_tracks` | 无云盘 API | 不可 | 个人库不是云盘 |
| `followed_artists` | 无公开端点 | 不可 | 不能映射 |
| `account` | 无完整资料/VIP 端点 | 部分 | 只能读 storefront 等 |
| `probe` | 无“可播性”端点 | 部分 | 只能按 `previews`/订阅状态推断 |
| `play_url` | 无完整直链 | 不可 | 最多返回 30 秒试听 |
| `set_track_liked` | Favorite / Rating | 部分 | 需要明确语义映射 |

### 10.3 认证不匹配

现有登录模型：

- 网易云：网页二维码 + Cookie。
- 酷狗：扫码 + 会话导入 + Token 刷新。
- QQ：扫码 + Web Cookie。

Apple：

- 没有二维码登录。
- 没有“导入 music.apple.com Cookie 就能长期调用官方 REST”的等价流程。
- 需要 Developer Token（开发者私钥签发）和 Music User Token（MusicKit 授权）。
- 若要接入，`LoginMethodKind` 需要新增 OAuth/Token 授权类方式，或把 Apple
  作为独立的外部授权工具，而不是硬塞进现有扫码模型。

`status` 也无法像网易云/QQ 那样读取用户资料；最多用 `/me/storefront` 验证
User Token 是否可用。`account` 的昵称、VIP 状态没有官方公开端点。

### 10.4 播放不匹配

这是最大的冲突：

- `Platform::play_url` 返回 `PlayUrl { url, quality, expires_in, ... }`。
- Apple 官方 REST 没有完整曲目 URL；`playParams` 只能交给 MusicKit。
- `previews[].url` 是 30 秒试听，不是完整曲目。

可选方案：

| 方案 | `probe` | `play_url` | 影响 |
|---|---|---|---|
| 只做元数据/迁移 | `NotImplemented` 或 `Unavailable` | `NotImplemented` | Apple 不参与换源；只做搜索、详情、歌单迁移 |
| 只做试听 | `Preview { seconds: 30 }` | 返回 `previews[].url` | UI 必须标记试听；遵守条款，不缓存 |
| 完整 MusicKit 播放 | 由 MusicKit 判断 | 不经过 `PlayUrl` | 需要新增播放后端/外部播放器抽象 |

如果选择“只做试听”，还要注意 `PlayUrl` 的注释说它是“短时效签名直链”，而
试听 URL 的语义不同；应在类型或字段上明确区分，避免上层把它当完整曲目。

### 10.5 身份与 ID

- 目录歌曲 ID 与个人库歌曲 ID 不同。
- 同一录音在不同 storefront 可能有不同 catalog ID。
- `Track` 目前只有 `source + source_id`；如果 `source_id` 只存 Apple catalog
  ID，不带 storefront，跨区/跨库会冲突。
- 建议（仅设计，不实现）：
  - 用 ISRC 作为跨平台匹配的主键之一。
  - `source_id` 存“storefront + catalog id”或新增独立的 storefront 字段。
  - 库内曲目保留 library ID，并通过 `playParams.catalogId` 关联目录版本。

### 10.6 目录结构与测试约束

仓库当前硬约束：

- 三个平台目录同构：`netease/`、`kugou/`、`qq/` 各有同名能力文件。
- `PlatformId::all()` 返回三个网络平台。
- `build_platforms()` 默认注册三个平台，测试断言数量为 3。
- `PlatformCapabilities` 的 `playlist_write`、`liked_write` 是布尔值，无法表达
  Apple “只能创建/加曲，不能删除/改名/排序”的部分能力。

若接 Apple，需要先做产品/架构决策：

1. 把 Apple 作为第四个平台，扩展 `PlatformId`、`all()`、注册表和所有相关测试，
   并同步三平台目录同构约束；
2. 或者把 Apple 作为独立迁移/元数据工具，不进入默认 `build_platforms()`，
   避免破坏现有三平台假设。

无论选哪种，都不要在骨架文件里写“看起来能用”的假实现。

### 10.7 如果以后实现，建议分阶段

1. **配置与鉴权**：Developer Token 签发/轮换、Music User Token 授权与安全存储；
   不实现二维码或 Cookie 导入。
2. **只读目录适配**：搜索、单曲/专辑/歌手/MV 详情、榜单、目录歌单。
3. **个人库与迁移**：我的歌单、库内搜索、创建歌单、加曲、ISRC 匹配。
4. **试听播放**：显式 `Preview`，不缓存、不转存，UI 标注 30 秒。
5. **完整播放**：独立的 MusicKit 播放后端，不复用 `PlayUrl`；按平台能力验证
   无损/空间音频。
6. **测试**：wiremock 固定响应，不对真实账号执行写操作；覆盖 401/403/429/
   202/204/空 `data` 等边界。

### 10.8 本次改动范围

本次只新增调研文档并更新文档导航：

- 不新增 `PlatformId::AppleMusic`；
- 不新增 `crates/music-adapter/src/apple_music/`；
- 不修改 `Platform` trait、`PlayUrl`、`Availability`；
- 不修改 `docs/API.md`（公开 API 未变化）；
- 不跑 `cargo build` / `cargo test`（只改 Markdown，不影响编译）。

## 十一、合规边界

这是个人自用工具，以下不做：

- 分发账号凭据、做账号池或共享会员；
- 把音频转存/缓存后对外提供；
- 实现 FairPlay/DRM 解密、音频提取、转码或再分发；
- 抓取 music.apple.com 网页会话 Token，或内置 `amp-api` 私有路由；
- 使用 privileged developer token 调用私有歌词/Replay/pins 等端点；
- 绕过地区、订阅、版权或账号权限限制；
- 在代码、文档、日志里写入真实私钥、Developer Token、Music User Token、
  Cookie 或设备指纹。

Apple 官方路径的最低要求：

- 只使用用户自己的 Apple Music 账号与订阅；
- 完整播放交给 MusicKit，不提取音频；
- 试听遵守 iTunes/Apple 媒体条款：仅推广、仅流式、不下载/缓存/同步；
- Developer Token 私钥与 User Token 按敏感凭据管理；
- Apple Music Feed 不用于内部工具或数据分析。

社区项目的边界：

- 只读公开 README/许可证/目录，作为调研材料；
- 不复制 Token 抓取、私有路由、解密或账号池代码；
- 不把社区私有接口写成官方能力。

## 十二、参考资料

### 官方

- [Apple Music API](https://developer.apple.com/documentation/applemusicapi/)
- [Generating Developer Tokens](https://developer.apple.com/documentation/applemusicapi/generating-developer-tokens)
- [User Authentication for MusicKit](https://developer.apple.com/documentation/applemusicapi/user-authentication-for-musickit)
- [Handling Requests and Responses](https://developer.apple.com/documentation/applemusicapi/handling-requests-and-responses)
- [MusicKit](https://developer.apple.com/documentation/MusicKit/)
- [MusicKit on the Web](https://developer.apple.com/musickit/web/)
- [Apple Music Feed](https://developer.apple.com/documentation/applemusicfeed/)
- [iTunes Search API](https://performance-partners.apple.com/search-api)
- [Apple RSS Marketing Tools](https://rss.marketingtools.apple.com/)

### 社区

- [Musish](https://github.com/Musish/Musish)
- [Cider 1](https://github.com/ciderapp/Cider)
- [Cider 2](https://github.com/ciderapp/Cider-2)
- [sync-fm/applemusic-api](https://github.com/sync-fm/applemusic-api)
- [LunaParker/apple-music-py](https://github.com/LunaParker/apple-music-py)
- [Random-Scientist/amsync](https://github.com/Random-Scientist/amsync)
- [bomertech/trax](https://github.com/bomertech/trax)
- [rryam/MusanovaKit](https://github.com/rryam/MusanovaKit)

### 仓库内

- `crates/music-core/src/platform.rs`
- `crates/music-core/src/model/platform.rs`
- `crates/music-core/src/model/track.rs`
- `crates/music-adapter/src/lib.rs`
- `docs/音乐平台API调研报告.md`

## 十三、待确认

1. Apple Music API 在中国 storefront 的实际目录覆盖，需要 Developer Token
   实测；iTunes Search API 的 `country=CN` 返回 0 不能代表 Apple Music 目录为空。
2. MusicKit JS 对 lossless/空间音频的支持边界。Cider 2 已明确说 MusicKit.js
   无法解密 lossless；原生 MusicKit 的能力需按平台/账号验证。
3. Apple Music API 的具体限流阈值与 429 退避窗口，官方未公开数值。
4. 官方是否存在未文档化的歌单删除/改名/排序端点。当前文档只列出创建/加曲/
   读取，不能把社区私有接口推断成官方能力。
5. Music User Token 的实际有效期、撤销行为与跨设备可移植性。社区经验约 6 个月，
   官方 REST 文档没有给出固定值。
6. 是否值得为 Apple 增加第四个 `PlatformId`，还是只做独立的迁移/元数据工具；
   这需要结合现有三平台目录同构与测试约束做产品决策。

