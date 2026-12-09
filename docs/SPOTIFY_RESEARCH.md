# Spotify 接口调研

> 调研日期：2026-12-07
>
> 本文只记录 Spotify 官方 Web API、OAuth、平台政策、公开社区项目与本仓库的
> 适配差异；不记录 Client Secret、Access Token、Refresh Token、用户 Cookie，
> 也不记录任何 DRM 解密、音频密钥获取、地区绕过或账号池实现。
>
> 本次没有使用真实 Spotify 账号，也没有发起需要用户授权的真实 API 请求。
> 除特别标注外，结论来自 2026-12-07 抓取的官方文档、OpenAPI schema、变更日志
> 与社区仓库 README；落地前仍需用真实账号和目标 market 复核。
>
> 结论先行：Spotify 的官方 Web API 能做目录搜索、详情、个人库、歌单读取与
> 歌单写入，但**不提供整曲音频直链**。官方播放路径是 Spotify 客户端、
> Spotify Connect 或 Web Playback SDK，且后两者依赖 Premium；`preview_url`
> 只是已弃用的 30 秒试听。开发模式对用户数、端点集和账号类型都有限制，2026 年
> 还发生了一轮明显的端点收缩。对本仓库而言，Spotify 更适合作为“元数据与歌单
> 迁移源/目标”，不适合直接塞进现有 `Platform::play_url`。

## 一、调研范围与方法

### 1.1 证据来源

| 来源 | 用途 | 标记 |
|---|---|---|
| Spotify Web API 官方文档 `developer.spotify.com/documentation/web-api` | 端点、参数、字段、错误、分页、限流 | 【官方】 |
| Spotify OpenAPI schema `open-api-schema.yaml` | 端点清单、参数上限、响应 schema | 【官方】 |
| Authorization、PKCE、Redirect URI、Scopes 文档 | 桌面授权、scope、回环地址规则 | 【官方】 |
| Web API Changelog 与迁移指南 | 2024-11、2026-02、2026-03、2026-05、2026-07 的变化 | 【官方】 |
| Developer Policy、Developer Terms、Quota Modes | 开发模式、扩展配额、内容与商业边界 | 【官方】 |
| Web Playback SDK 文档 | 官方浏览器播放能力、Premium 与商业限制 | 【官方】 |
| `librespot-org/librespot`、`ramsayleung/rspotify` README | 社区播放路线、SDK 状态、许可与已知失败 | 【社区】 |
| `spotify/web-api-examples`、`spotify/web-api-ts-sdk` | 官方 OAuth/Web API 示例与客户端 SDK | 【官方/社区】 |
| 本仓库 `crates/music-core`、`crates/music-service` | `Platform` trait、`Track`、`Availability`、迁移流程 | 【仓库】 |

### 1.2 标记约定

- 【官方】：来自 Spotify 官方文档、OpenAPI schema、政策或变更日志。
- 【社区】：来自第三方仓库 README、源码或 issue，不代表 Spotify 授权。
- 【仓库】：来自本仓库现有模型、trait 与调用流程。
- 【推断】：基于已确认事实的工程判断，落地前需要复核。
- 【未实测】：需要真实账号、真实 market 或真实播放器才能确认。

### 1.3 调研限制

1. 本次没有真实 Spotify 账号，也没有完成扫码/浏览器授权、token 刷新、个人库读取
   或播放测试。
2. OpenAPI schema 仍可能保留已弃用的旧端点；本文以 changelog 和迁移指南优先，
   同时用 schema 校对字段与参数上限。
3. Spotify 的端点可用性同时受“应用创建时间、开发模式/扩展配额、market、
   account 类型、scope、 Premium 状态”影响，不能只看一个文档页面。
4. 社区项目只读取公开 README、许可和已知问题，不复制其私有协议、DRM 处理或
   账号抓取实现。
5. 本文是工程调研，不是法律意见；Developer Policy 与 Developer Terms 的最终
   解释以 Spotify 官方文本为准。

### 1.4 结论摘要

1. **官方 REST 不提供整曲直链。**
   `GET /tracks/{id}` 返回元数据、`preview_url`、`is_playable` 和限制原因，没有
   完整音频 URL。`preview_url` 是 30 秒 MP3 试听，且已弃用；2024-11-27 后注册的
   新应用不能再依赖它。完整播放必须走官方客户端、Spotify Connect 或 Web
   Playback SDK。【官方】
2. **桌面应用应使用 Authorization Code with PKCE。**
   授权入口是 `https://accounts.spotify.com/authorize`，换 token 是
   `POST https://accounts.spotify.com/api/token`；桌面端不需要、也不应该内置
   Client Secret。PKCE 使用 `S256`，并需要校验 `state`。【官方】
3. **回环回调有硬规则。**
   Redirect URI 通常必须是 HTTPS；loopback 可用 HTTP，但必须使用显式 IPv4/IPv6
   地址（如 `http://127.0.0.1:PORT/callback`），不能写 `localhost`。注册时可用
   不带端口的 IP 字面量，运行时再带动态端口。【官方】
4. **Access Token 失效很快，Refresh Token 也不是永久。**
   Access Token 有效期 1 小时（3600 秒）；Dashboard 应用的 Refresh Token 有效期
   6 个月，刷新不会延长其寿命，过期后要重新授权。刷新响应可能不再返回新的
   Refresh Token，此时应继续使用旧值。【官方】
5. **2026-02 是一次明显的端点收缩。**
   批量 `/tracks`、`/albums`、`/artists` 等被移除，搜索 `limit` 最大值从 50 降到
   10、默认值从 20 降到 5，`/users/{id}`、`/markets`、`/browse/*` 等被移除，
   歌单路径 `tracks` 改为 `items`。`external_ids` 曾标移除，2026-03 又恢复。
   【官方】
6. **公开歌单的条目不再对普通调用者开放。**
   `GET /playlists/{id}/items` 只对“当前用户拥有或作为 collaborator 的歌单”可用；
   其他歌单只返回元数据，条目请求会 `403`。这直接限制“把 Spotify 任意公开歌单
   迁移出去”的能力。【官方】
7. **开发模式不是无限个人 API。**
   2025-05-15 起 Extended Quota 只接受组织，且要求已上线服务、至少 250k MAU
   等条件；个人项目通常只能留在 Development Mode。2026-02 起开发模式还要求
   Premium、单 Client ID 最多 5 个授权用户和较小端点集；2026-07 才把 Client ID
   数量上限从 1 放宽到 25，但 5 用户/端点限制并未被取消。【官方】
8. **官方推荐/相似/音频特征对新应用关闭。**
   Related Artists、Recommendations、Audio Features、Audio Analysis、Featured
   Playlists、Category Playlists 等从 2024-11-27 起对新应用和部分旧开发模式应用
   不可用；已有 Extended Mode 应用不受同一批变更影响。【官方】
9. **社区播放路线不稳定。**
   `librespot` 是 Rust/MIT 的 Spotify Connect 客户端，但 README 明确写着：只支持
   Premium；Spotify 改变音频 DRM/key 交付机制后，某 cutoff 之后创建的账号无法取得
   解密 key，播放会报 `audio key error 0 1`，当前无 workaround；README 还自述
   “probably forbidden by them”。【社区/README】
10. **本仓库不能直接映射 `Platform::play_url`。**
    `Platform::play_url` 要求 HTTP 直链；Spotify 官方 REST 没有。即便 `is_playable`
    为 true，也只表示“该 Spotify 账号/市场可在 Spotify 内播放”，不表示本仓库能
    取到音频。若只做元数据和歌单，必须让 `probe` 明确返回不可由本仓库取流，避免
    换源调度选中 Spotify 后才发现无法播放。【仓库 + 推断】

## 二、官方 Web API 基础

### 2.1 域名与路径

【官方】主要域名：

```text
https://api.spotify.com/v1
https://accounts.spotify.com
```

- `api.spotify.com/v1` 是 Web API 资源根路径。
- `accounts.spotify.com/authorize` 负责用户授权。
- `accounts.spotify.com/api/token` 负责 code 换 token 和 refresh token。
- 2026-02 变更后，路径和字段命名要优先看当前 changelog，而不是旧博客或旧 SDK
  的硬编码。

常用资源分组：

| 路径 | 含义 | 2026-12 状态 |
|---|---|---|
| `/search` | 搜索 album、artist、track、playlist、show、episode、audiobook | 可用 |
| `/tracks/{id}` | 单曲详情 | 可用 |
| `/albums/{id}`、`/albums/{id}/tracks` | 专辑详情与曲目 | 可用 |
| `/artists/{id}`、`/artists/{id}/albums` | 歌手详情与专辑 | 可用 |
| `/me/playlists` | 当前用户拥有或关注的歌单 | 可用 |
| `/playlists/{id}/items` | 歌单条目 | 仅 owner/collaborator 可读 |
| `/me/tracks` | 当前用户收藏的歌曲 | 可用 |
| `/me/library` | 统一保存/移除库项目 | 写入用，按 Spotify URI 操作 |
| `/me` | 当前用户资料 | 可用；部分旧字段已移除 |
| `/me/player` | Spotify Connect 当前播放状态 | 可用，但只是控制面 |
| `/me/player/play` | 控制一个已激活的 Connect 设备播放 | 可用，Premium 限定 |

### 2.2 请求头与响应

【官方】所有 Web API 请求使用：

```http
Authorization: Bearer <access_token>
Accept: application/json
```

写入请求通常还需要：

```http
Content-Type: application/json
```

认证 token 的获取请求则是：

```http
Content-Type: application/x-www-form-urlencoded
```

常见响应：

- 单资源：直接返回资源对象，例如 track、album、artist。
- 集合：返回 `href`、`items`、`limit`、`offset`、`next`、`previous`、`total`
  的分页对象。
- 搜索：返回 `tracks`、`albums`、`artists`、`playlists`、`shows` 等按类型分组的
  `Paging` 对象；某类型没有结果时该键可能缺失。
- 错误：返回 `{"error":{"status":...,"message":"..."}}`，并配合 HTTP 状态码。

常见状态码：

| 状态码 | 含义 | 处理建议 |
|---|---|---|
| `200` | 成功 | 正常解析 |
| `201` | 创建成功 | 新建歌单、向歌单加曲 |
| `204` | 成功但无 body | 某些写操作或控制操作 |
| `400` | 参数/请求体非法 | 检查 `type`、`limit`、URI、JSON |
| `401` | token 缺失、失效、格式错误 | 先刷新 token，再重试一次；刷新失败则重新授权 |
| `403` | scope 不足、Premium 不足、歌单 owner/collaborator 限制 | 区分 `Unauthorized` 与 `Unavailable` |
| `404` | 资源不存在、无激活设备 | 标记不可用，不要当网络错误 |
| `429` | 限流或开发模式 quota | 读取 `Retry-After`，退避；不要并发轰炸 |
| `5xx` | Spotify 服务端错误 | 有限重试并上报 |

### 2.3 Token 生命周期

【官方】

- Access Token 有效期 1 小时，即 `3600` 秒。
- Dashboard 应用拿到的 Refresh Token 有效期 6 个月。
- 刷新 Access Token **不会延长** Refresh Token 的寿命。
- Refresh Token 过期、被撤销或失效后，必须让用户重新授权。
- 刷新响应不一定每次都返回新的 Refresh Token；没有返回时继续使用旧值。

工程上应保存：

| 字段 | 说明 |
|---|---|
| `access_token` | 短期 Bearer token，不写入日志 |
| `refresh_token` | 长期凭据，等同密码级别 |
| `expires_at` | 本地计算的过期时间，建议提前 60 秒刷新 |
| `scope` | 本次授权的 scope 快照，用于判断是否需要重新授权 |
| `client_id` | 应用标识，不是秘密，但也不应在日志中暴露完整上下文 |

不应保存或内置：

- `client_secret`：PKCE 桌面客户端不需要，也不应进入客户端包。
- 真实用户 Cookie：Spotify Web API 使用 OAuth，不使用网易云式网页 Cookie。
- 他人的 token、共享账号或账号池材料。

### 2.4 限流与 quota

【官方】限流规则要点：

- 基于滚动 30 秒窗口。
- Development Mode 与 Extended Quota 的具体限额不同，官方没有在公开页面给出
  一个可直接写死的数值。
- 部分端点可能有独立限制。
- 超限通常返回 `429`，并带 `Retry-After`（秒）。
- Development Mode 还有独立 quota，和普通 rate limit 不是一回事。

2026-07 起，quota 的 429 响应可带：

```json
{
  "error": {
    "status": 429,
    "message": "Too many requests",
    "reason": "QUOTA_EXCEEDED"
  }
}
```

实现建议：

1. 单进程设置全局限速器，不要按端点各开一个无限并发池。
2. `429` 先读 `Retry-After`，等待后重试一次；连续失败就终止本轮批量任务。
3. 批量歌单操作按 100 条一段，批量库操作按 40 条一段，中间保留节流。
4. 不在日志中记录完整 token、code、code_verifier。

### 2.5 2026-02 端点与字段收缩

【官方】2026-02 changelog 与迁移指南的要点如下。schema 中可能仍能看到
`deprecated: true` 的旧条目，不能据此认为旧端点仍然可用。

#### 被移除的批量端点

以下批量取多个对象的能力被移除，改为逐个 `GET /.../{id}`：

```text
GET /tracks
GET /albums
GET /artists
GET /episodes
GET /shows
GET /audiobooks
GET /chapters
```

这意味着：

- 不能用一次请求补全 50 首歌的详情。
- 歌单或搜索结果里的精简对象要逐首详情化时，请求数会显著增加。
- 迁移或换源必须把 rate limit、超时和部分失败纳入设计。

#### 被移除的其他端点

```text
GET /browse/new-releases
GET /browse/categories
GET /browse/categories/{id}
GET /artists/{id}/top-tracks
GET /markets
GET /users/{id}
GET /users/{id}/playlists
POST /users/{user_id}/playlists
```

新建歌单统一改为 `POST /me/playlists`。用户资料改走 `GET /me`；歌单列表改走
`GET /me/playlists`。

#### 歌单路径改名

```text
GET  /playlists/{id}/tracks  ->  GET  /playlists/{id}/items
POST /playlists/{id}/tracks  ->  POST /playlists/{id}/items
PUT  /playlists/{id}/tracks  ->  PUT  /playlists/{id}/items
DELETE /playlists/{id}/tracks -> DELETE /playlists/{id}/items
```

响应字段同步改名：

```text
tracks                       -> items
tracks.tracks                -> items.items
tracks.tracks.track          -> items.items.item
PlaylistTrackObject.track    -> item（旧 track 字段已弃用）
```

#### 搜索上限

| 参数 | 变更 |
|---|---|
| 搜索 `limit` 最大值 | `50` -> `10` |
| 搜索 `limit` 默认值 | `20` -> `5` |
| 搜索 `offset` 最大值 | `1000` |

#### 字段移除与恢复

| 对象 | 2026-02 文档变化 | 备注 |
|---|---|---|
| Track | `available_markets`、`linked_from`、`popularity` 移除 | `external_ids` 曾标移除，2026-03 恢复 |
| Album | `album_group`、`available_markets`、`label`、`popularity` 移除 | `external_ids` 曾标移除，2026-03 恢复 |
| Artist | `followers`、`popularity` 移除 | 热门歌曲端点也已移除 |
| User | `country`、`email`、`explicit_content`、`followers`、`product` 移除 | 2026-05 新增 `account_id` |
| Show/Audiobook/Chapter | 多项 `available_markets` 等字段移除 | 不是本仓库主路径 |

工程结论：

- 不能用 `available_markets` 判断市场可播性；应在请求里显式带 `market`，再看
  `is_playable` / `restrictions`。
- 不能用 `popularity` 做排序或热门歌曲兜底。
- 不能用 `User.product` 稳定推断 Premium；无法确认时 `VipStatus` 应为 `Unknown`。
- `external_ids.isrc` 目前又可用了，但接入前仍要按实际响应复核。

## 三、认证、scope 与开发模式

### 3.1 推荐授权方式：Authorization Code with PKCE

【官方】桌面/CLI 应用应使用 Authorization Code with PKCE，而不是在客户端内置
Client Secret。

#### 第一步：打开授权页

```text
GET https://accounts.spotify.com/authorize
```

常用 query：

| 参数 | 值/说明 |
|---|---|
| `client_id` | Dashboard 创建的应用 Client ID |
| `response_type` | `code` |
| `redirect_uri` | 必须与 Dashboard 注册值完全一致 |
| `state` | 随机值，回调时必须校验 |
| `scope` | 空格分隔的 scope |
| `code_challenge` | `BASE64URL(SHA256(code_verifier))` |
| `code_challenge_method` | `S256` |

#### 第二步：处理回调并换 token

回调会带 `code` 和 `state`。校验 `state` 后：

```http
POST https://accounts.spotify.com/api/token
Content-Type: application/x-www-form-urlencoded
```

body：

```text
grant_type=authorization_code
code=<callback code>
redirect_uri=<registered redirect uri>
client_id=<client id>
code_verifier=<original verifier>
```

不要把 `code`、`code_verifier`、`access_token`、`refresh_token` 写进日志。

### 3.2 Redirect URI 与 loopback 规则

【官方】2025-04 的规则调整已要求所有客户端在 2025-11 前迁移。当前规则：

- Redirect URI 一般必须是 HTTPS。
- loopback 是 HTTP 例外，但必须使用显式 IPv4/IPv6 地址：
  `http://127.0.0.1:PORT/...` 或 `http://[::1]:PORT/...`。
- 不能使用 `http://localhost:PORT/...`。
- loopback 可以动态端口；注册时可只登记不带端口的 IP 字面量，运行时把实际端口
  拼回 redirect URI。

对本仓库的含义：

- CLI/TUI 需要启动一个短生命周期的本地 HTTP 回调服务，再打开系统浏览器。
- 回调只监听 loopback，处理一次后关闭；校验 `state` 后再换 token。
- 这不是“网页 Cookie 导入”，不能把 Spotify 放进 `ImportedCookie` 语义里。
- 现有 `LoginMethodKind::ExternalOAuth` 最接近，但它的展示文案是“第三方授权”；
  如果要严格表达 OAuth，未来可能需要新增更准确的 kind。本次只做调研，不改模型。

### 3.3 Client Credentials 的边界

【官方】Client Credentials 只适合访问不涉及用户信息的目录端点，例如公开目录
搜索、单曲/专辑/歌手详情。它不能读取：

- 当前用户资料、个人库、红心、听歌历史；
- 用户自己的歌单或他人歌单的条目；
- 需要 `playlist-*`、`user-*` scope 的写入操作。

因此，一个“只做公开搜索和元数据”的实现可以使用 Client Credentials；一旦要
登录自己的账号、读取喜欢列表或迁移歌单，就必须使用 PKCE 用户授权。

### 3.4 常用 scope

| scope | 用途 |
|---|---|
| `playlist-read-private` | 读取私有歌单、当前用户歌单和可访问的歌单条目 |
| `playlist-read-collaborative` | 读取协作歌单 |
| `playlist-modify-private` | 创建/修改私有歌单、写歌单 |
| `playlist-modify-public` | 创建/修改公开歌单、写歌单 |
| `user-library-read` | 读取收藏歌曲/专辑等个人库 |
| `user-library-modify` | 保存/移除个人库项目 |
| `user-follow-read` | 读取关注的歌手 |
| `user-follow-modify` | 关注/取消关注歌手 |
| `user-read-private` | 读取当前用户资料 |
| `user-read-email` | 读取邮箱；注意 User.email 已在 2026-02 变更中移除，scope 仍在但字段不可依赖 |
| `user-top-read` | 读取 top artists/tracks |
| `user-read-recently-played` | 读取最近播放 |
| `user-read-playback-state` | 读取当前播放状态与设备 |
| `user-modify-playback-state` | 控制播放、暂停、切歌、音量等 |
| `user-read-currently-playing` | 读取当前正在播放 |
| `streaming` | Web Playback SDK 创建/控制浏览器播放，必须 Premium |

最小授权建议：

- 只做目录：不需要用户 scope，使用 Client Credentials。
- 只读个人库与歌单：至少 `playlist-read-private`、`playlist-read-collaborative`、
  `user-library-read`、`user-read-private`、`user-read-recently-played`、
  `user-follow-read`。
- 做歌单迁移目标：再加 `playlist-modify-private`、`playlist-modify-public`。
- 做 Web Playback SDK：再加 `streaming`，并明确要求 Premium。

### 3.5 开发模式、扩展配额与 2026 时间线

这是 Spotify 接入中最容易被旧教程误导的部分。

【官方】2024-11-27：

- 新应用和仍在 Development Mode、且没有待审扩展申请的旧应用，不能使用
  Related Artists、Recommendations、Audio Features、Audio Analysis、Featured
  Playlists、Category Playlists、多对象响应中的 30 秒 preview URL，以及一部分
  算法/Spotify 自有编辑歌单。
- 已有 Extended Mode 访问的应用不受这批变更影响。

【官方】2025-05-15 起：

- Extended Quota 只接受组织，不再接受个人。
- 条件包括合法注册企业、已有上线服务、至少 250k MAU、在关键市场可用、具备商业
  可行性、遵守 Developer Terms。
- 审核最长约 6 周。
- 个人自用项目基本只能留在 Development Mode。

【官方】2026-02-06 公告及 2026-03-09 追加说明：

- 2026-02-11 起新 Client ID 适用更新后的 Development Mode 规则。
- 2026-03-09 起这些规则也适用于已有 Development Mode 集成。
- Development Mode 使用要求 Spotify Premium 账号；单个 Client ID 最多 5 个授权
  用户；端点集更小。
- 2026-03-09 追加说明：对已有集成的“端点收紧”被推迟；Premium 要求、5 用户上限、
  单开发者 Client ID 数量限制仍按计划推进。
- 因此必须区分“新 Client ID”“已有 Development Mode 集成”“已有 Extended Mode
  应用”，不能把所有应用写成一刀切。

【官方】2026-05：

- `GET /me` 增加 `account_id`：公开、不可变、伪匿名，推荐用于账号关联；旧 `id`
  不应作为账号关联键。

【官方】2026-07：

- 每个开发者的 Client ID 上限从 1 提高到 25。
- Development Mode 的 quota 按开发者账号统一计数，不再按单个 Client ID 分开。
- quota 超限的 429 body 增加 `"reason":"QUOTA_EXCEEDED"`。

对个人项目的直接含义：

1. 自用一个账号可以走 Development Mode，但不能把它当作无限制公共 API。
2. 一个 Client ID 只能授权最多 5 个用户；不能做共享账号池。
3. Extended Quota 不是个人项目能轻易获得的路径。
4. 2026 年的变更仍在滚动，接入前必须重新检查 changelog 与 Dashboard 状态。

### 3.6 账号关联与市场

【官方】

- `GET /me` 的 `account_id` 是公开、不可变、伪匿名的关联键；`id` 更适合作为
  Spotify 内部标识，不应用于跨系统账号关联。
- 目录请求可以带 `market`，值是 ISO 3166-1 alpha-2 市场代码；`is_playable` 和
  `restrictions` 的含义依赖请求的市场。
- 不同 market 可能触发 Track Relinking：同一个可播放曲目可能来自另一个专辑版本。
- 2026-02 后 `linked_from` 不再可靠/已移除，不能依赖它还原原始请求对象。
- 歌曲可播性必须用“当前账号 + 当前 market”解释，不能把一次探测结果长期缓存成
  全局事实。

## 四、搜索与目录资源

### 4.1 `GET /search`

【官方】基本请求：

```text
GET https://api.spotify.com/v1/search
  ?q=<urlencoded query>
  &type=track
  &market=US
  &limit=10
  &offset=0
```

参数要点：

| 参数 | 必填 | 说明 |
|---|---|---|
| `q` | 是 | 关键词；支持 `album:`、`artist:`、`track:`、`year:`、`upc:`、`isrc:`、`genre:`、`tag:hipster`、`tag:new` 等过滤 |
| `type` | 是 | `album,artist,playlist,track,show,episode,audiobook` 的逗号分隔列表 |
| `market` | 否 | 建议显式传入，否则可播性语义不稳定 |
| `limit` | 否 | 默认 5，最大 10，按每个 type 分别限制 |
| `offset` | 否 | 默认 0，最大 1000 |
| `include_external` | 否 | `audio` 表示客户端能播放外部托管的音频，响应会把相应内容标为可播 |

过滤字段的适用范围：

- `isrc`、`track:` 只用于 track。
- `album:` 可用于 album 和 track。
- `artist:`、`year:` 可用于 album、artist、track。
- `genre:` 可用于 artist、track。
- `upc:`、`tag:new`、`tag:hipster` 只用于 album。

对本仓库的映射：

| `SearchCategory` | Spotify `type` |
|---|---|
| `Song` | `track` |
| `Album` | `album` |
| `Artist` | `artist` |
| `Playlist` | `playlist` |
| `Mv` | 不支持 |
| `Lyric` | 不支持 |

迁移到 Spotify 时，搜索 `limit` 必须在 adapter 内强制 clamp 到 10；仓库
`MigrationOptions::search_limit` 默认 5，正常落在范围内，但用户传入更大值时不能
直接透传。

### 4.2 单曲对象

【官方】`GET /tracks/{id}?market=...` 返回的关键字段：

| Spotify 字段 | 含义 | 映射到本仓库 |
|---|---|---|
| `id` | track id | `Track.source_id`，不要带 `spotify:track:` 前缀 |
| `uri` | `spotify:track:<id>` | 写歌单/库时使用 |
| `name` | 曲名 | `Track.title` |
| `artists[]` | 歌手数组 | `Track.artists`，可保留多个 id |
| `album` | 专辑对象 | `Track.album`、`album_id`、封面 |
| `duration_ms` | 毫秒时长 | `duration_secs = duration_ms / 1000` |
| `explicit` | 是否有 explicit 内容 | 不是歌词；本仓库无对应字段 |
| `external_ids.isrc` | ISRC | 可用于匹配，但本仓库 `Track` 当前没有 `isrc` 字段 |
| `is_playable` | 在当前 market 是否可播 | 只能作为 Spotify 内部可播性，不能当成 HTTP 直链可取 |
| `restrictions.reason` | `market` / `product` / `explicit` | 映射 `Availability` 时需要区分 |
| `preview_url` | 30 秒 MP3 试听 | 已弃用；新应用不可依赖 |
| `is_local` | 是否为本地文件 | 不能通过 Web API 添加或取流 |

注意：

- 要求 `market` 时，`is_playable` 才适合用于判断；没有 `market` 时不要把字段缺失
  解读成“不可播”。
- `is_playable=true` 不是“本仓库可播放”。它只表示“Spotify 账号在该市场可以在
  Spotify 内播放”。
- `preview_url` 不是整曲 URL，也不应缓存为长期播放地址。
- `is_local=true` 的曲目只能作为歌单元数据出现，不能通过 Web API 添加本地文件，
  也不能用 Web API 取流。

### 4.3 专辑与歌手

#### 专辑

仍然可用：

```text
GET /albums/{id}
GET /albums/{id}/tracks
```

可映射：

- `Album.album_id`、`title`、`artists`、`cover_url`、`song_count = total_tracks`。
- `AlbumDetail.tracks` 可按 `/albums/{id}/tracks` 分页取。
- `publish_time_ms` 只能从 `release_date` 的日期/月份/年份精度推断；不是所有专辑
  都有精确毫秒时间。
- `company` 依赖 `label`，但 `label` 在 2026-02 被移除；不能稳定映射。
- `description` 没有官方字段。

#### 歌手

仍然可用：

```text
GET /artists/{id}
GET /artists/{id}/albums
```

已关闭或受限：

```text
GET /artists/{id}/top-tracks       # 2026-02 移除
GET /artists/{id}/related-artists  # 2024-11 对新应用关闭
```

影响：

- 歌手基础资料和专辑列表可以映射。
- 热门歌曲没有官方来源，`ArtistDetail.hot_songs` 只能为空；上层若把热门歌曲当
  必需内容，不能把 Spotify 的 `artist_detail` 声明为完整能力。
- `followers`、`popularity` 已移除，不能映射关注数和热度。
- 关注状态可用 `/me/following/contains` 的 scope 查询；但这是另一组端点。

### 4.4 分页与对象补全

【官方】

- `PagingObject` 的 `next` 是可直接请求的 URL；跟随它比手工拼 offset 更稳。
- 搜索 `offset` 最大 1000；超过后不能继续翻页。
- 2026-02 后没有批量 `/tracks`、`/albums`，搜索结果中的精简对象要逐条请求详情。
- 对迁移任务，逐条补全详情会放大请求数和 429 风险；应在调度层限制最大补全量，
  并允许在精简对象已足够匹配时跳过详情。

## 五、个人库、歌单与迁移

### 5.1 当前用户与账号资料

【官方】`GET /me` 返回当前授权用户资料。2026-05 后推荐使用 `account_id` 做稳定
账号关联：

| 字段 | 说明 |
|---|---|
| `account_id` | 公开、不可变、伪匿名，适合跨系统关联 |
| `id` | Spotify 用户 id；不应用于账号关联 |
| `display_name` | 展示名 |
| `images` | 头像 |
| `country`、`email`、`explicit_content`、`followers`、`product` | 2026-02 变更中已移除/不再可靠 |

映射到 `Account` 时：

- `user_id` 用 `account_id`；
- `nickname` 用 `display_name`；
- `avatar_url` 从 `images` 取合适尺寸；
- `vip` 在无法可靠取得 Premium 状态时填 `Unknown`；
- `playlist_count`、`liked_count`、`followed_artist_count` 需要额外请求对应列表的
  `total`，不能从 `/me` 单个响应直接得到。

`PlatformStatus` 的 `vip: bool` 没有“未知”档；Spotify 的 `product` 字段又在 2026
变更中失去可靠性。因此当前模型无法完整表达“已登录但会员状态未知”。这是必须
在适配前明确的模型差异，不能为了填字段而猜。

### 5.2 个人库与喜欢列表

#### 收藏歌曲

【官方】读取：

```text
GET /me/tracks
  ?market=US
  &limit=50
  &offset=0
```

- 需要 `user-library-read`。
- `limit` 默认/最大按通用分页参数，最大 50。
- 返回 `SavedTrackObject`，曲目在 `track` 字段内。
- 对大量收藏，逐页拉全量会产生很多请求；`liked_song_ids()` 若实现成“一次拉全”，
  必须设置总页数上限和失败中止策略。

#### 保存/移除歌曲

2026-02 后统一走 `PUT /me/library` / `DELETE /me/library`：

```text
PUT    /me/library?uris=spotify:track:<id>
DELETE /me/library?uris=spotify:track:<id>
```

- 需要 `user-library-modify`。
- 参数是完整 Spotify URI，不是裸 id。
- 单次最多 40 个 URI。
- 不是“红心开关”专用语义；它也可保存专辑、episode、show、audiobook、用户、
  歌单。

同一个端点也可以用：

```text
GET /me/library/contains?uris=spotify:track:<id>
```

判断某项目是否已在库中；需要合适的 `user-library-read` 等 scope。

对本仓库的映射：

- `liked_songs(offset, limit)` 可以映射 `GET /me/tracks`，但 adapter 必须把
  `limit` clamp 到 50。
- `set_track_liked(track_id, liked)` 要在 adapter 内把裸 id 拼成
  `spotify:track:<id>`，并 clamp 到 40 个 URI/请求。
- `liked_song_ids()` 如果要返回完整 id 列表，需要跟随分页，成本高。

### 5.3 歌单读取

#### 我的歌单

【官方】

```text
GET /me/playlists?limit=50&offset=0
```

- 返回当前用户拥有或关注的歌单。
- 需要 `playlist-read-private`。
- `offset` 在 schema 中最大 100000；分页仍应跟随 `next`。
- `limit` 最大 50。

#### 歌单元数据

```text
GET /playlists/{playlist_id}?market=US
```

- 可获得歌单名、描述、owner、封面、公开/私有状态等元数据。
- 2026-02 后，其他用户的歌单只返回元数据，不返回条目内容。

#### 歌单条目

```text
GET /playlists/{playlist_id}/items
  ?market=US
  &limit=50
  &offset=0
```

- 只有当前用户拥有、或当前用户是 collaborator 的歌单可读。
- 非 owner/collaborator 会得到 `403`。
- 可以带 `fields` 减少响应体。
- 响应中的对象层级为 `items.items.item`；旧的 `tracks.tracks.track` 已过时。
- 需要 `playlist-read-private`；协作歌单通常还需要 `playlist-read-collaborative`。

这是本仓库做 Spotify 迁移时最关键的限制：

> 只能稳定迁移“自己拥有或参与协作”的 Spotify 歌单。不能把任意公开 Spotify
> 歌单当作可靠的源歌单。

`PlaylistDetail` 的映射：

| 本仓库字段 | Spotify 来源 | 说明 |
|---|---|---|
| `playlist.playlist_id` | `id` | 裸 id |
| `playlist.title` | `name` | |
| `playlist.creator` | `owner.display_name` | |
| `playlist.cover_url` | `images[]` | 短时效 |
| `playlist.track_count` | `items.total` | 仅在可读 items 时可靠 |
| `description` | `description` | |
| `tags` | 无 | 应为空 |
| `subscribed` | 需结合当前用户关系判断 | Spotify 不直接给 `subscribed` 布尔 |
| `is_private` | `public` 取反 | `public=false` 即私有 |
| `creator_id` | `owner.id` 或 `owner.account_id` | 视关联需求 |
| `play_count` | 无 | 应为 `None` |
| `track_ids` | `items.items.item.id` | 只有 owner/collaborator 能拿全 |
| `tracks` | 前几页条目 | 不能假定一次返回全量 |

### 5.4 歌单写入

#### 创建歌单

```text
POST /me/playlists
Content-Type: application/json
```

body 示例：

```json
{
  "name": "迁移歌单",
  "description": "from another platform",
  "public": false
}
```

- `name` 必填。
- `public` 默认 `true`；`public=false` 为私有歌单。
- `collaborative` 默认 `false`；协作歌单必须是非公开，并且需要公开/私有两套
  写 scope。
- 私有歌单需要 `playlist-modify-private`；公开歌单需要
  `playlist-modify-public`。
- 普通用户一般最多 11000 个歌单。

`create_playlist(name, private)` 可直接映射：

```text
public = !private
```

#### 添加曲目

```text
POST /playlists/{playlist_id}/items
Content-Type: application/json
```

```json
{
  "uris": [
    "spotify:track:4iV5W9uYEdYUVa79Axb7Rh",
    "spotify:track:1301WleyT98MSxVHPZCA6M"
  ]
}
```

- 单次最多 100 个 track/episode URI。
- 需要 `playlist-modify-private` 或 `playlist-modify-public`。
- 返回新的 `snapshot_id`。
- `position` 可指定插入位置；不传时追加到末尾。
- 本地文件不能在 Web API 中添加到歌单。

本仓库 `add_playlist_tracks(playlist_id, track_ids)` 收到的是裸 id 数组；adapter
内要：

1. 拼成 `spotify:track:<id>`；
2. 按最多 100 条切块；
3. 捕获每块的 `snapshot_id`；
4. 某块失败时停止后续块并保留已写入数量。

`music-service` 的 `write_batch_size` 默认 50，因此正常不会超限；但 adapter 仍应
独立 clamp 到 100，不能依赖调用方永远传合法值。

#### 删除曲目

```text
DELETE /playlists/{playlist_id}/items
Content-Type: application/json
```

```json
{
  "items": [
    { "uri": "spotify:track:4iV5W9uYEdYUVa79Axb7Rh" }
  ]
}
```

- 单次最多 100 个对象。
- 可带 `snapshot_id` 做并发校验。
- 删除的是 URI 匹配的条目；对重复曲目的具体行为应在真实账号上复核。

#### 重排/替换

```text
PUT /playlists/{id}/items
```

- 重排用 `range_start`、`insert_before`、`range_length`、`snapshot_id`。
- 替换/清空用 `uris`，单次最多 100 条。
- 重排和替换是互斥操作，不能在同一请求里混用。

#### 改名、描述与封面

```text
PUT /playlists/{playlist_id}
```

可更新：

- `name`；
- `description`；
- `public`；
- `collaborative`；
- `snapshot_id`。

本仓库的 `rename_playlist`、`set_playlist_desc` 可映射该端点。
`set_playlist_tags` 没有官方字段，应保持 `NotImplemented`，不要伪造标签。

#### 删除歌单

官方 Web API **没有**“删除歌单本体”的端点。可用的是：

- 用 `DELETE /me/library?uris=spotify:playlist:<id>` 把歌单从自己的库中移除/取消
  保存；
- 旧的 `DELETE /playlists/{id}/followers` 已标记弃用，且语义是 cancel follow，
  不是删除歌单。

因此 `Platform::remove_playlist` 不能如实映射成“删除”。如果实现，应明确文档为
“取消保存/取消关注”，或者直接返回 `NotImplemented`。当前更安全的结论是：

- `playlist_write` 可以为 true（创建、改名、改描述、加删曲目）；
- `remove_playlist` 仍不满足真正的“删除”语义。

#### 收藏/取消收藏歌单

```text
PUT    /me/library?uris=spotify:playlist:<id>
DELETE /me/library?uris=spotify:playlist:<id>
GET    /me/library/contains?uris=spotify:playlist:<id>
```

可映射 `set_playlist_subscribed`；单次最多 40 个 URI。

### 5.5 URI、ID 与 snapshot

【官方】

- Web API 路径通常使用裸 id，例如 `4iV5W9uYEdYUVa79Axb7Rh`。
- 写入歌单/库时使用完整 URI，例如 `spotify:track:4iV5W9uYEdYUVa79Axb7Rh`。
- 不要把 `spotify:track:` 前缀存进 `Track.source_id`；本仓库主键应保持裸 id。
- 歌单 `snapshot_id` 是版本号，写操作可带它做并发控制。
- 不要在 cached `Track` 中保存签名直链；Spotify 本来也没有可长期保存的整曲
  直链。

### 5.6 封面与缓存

【官方】封面图片 URL 是短时效资源，不应长期存储或作为自有 CDN 转发。展示时应
回链 Spotify，并遵守内容归属要求。

- 可以临时缓存展示用封面，但必须有 TTL，且不能据此建立独立图片服务。
- 不要缓存整首音频；本仓库本来也不能从 Web API 获取整曲音频。
- 元数据缓存只作为个人客户端的性能优化，不建立公开数据库或索引服务。

### 5.7 迁移流程与限制

本仓库现有迁移路径是：

```text
源 Platform::playlist_detail_with_tracks
  -> 对每首源曲目调用目标 Platform::search
  -> matcher 按标题、歌手、时长 ±5 秒匹配
  -> 目标 Platform::create_playlist
  -> 目标 Platform::add_playlist_tracks
```

#### Spotify 作为源

- 只能处理当前用户拥有或协作的歌单；公开他人的歌单在
  `playlist_detail_with_tracks` 阶段就会因 `GET /playlists/{id}/items` 的
  owner/collaborator 限制而失败。
- 歌单条目必须跟随分页；`limit` 最大 50。
- 每首歌的详情要逐条请求；没有批量 `/tracks`。
- `Track.source_id` 是 Spotify 裸 id；`external_ids.isrc` 可帮助匹配，但本仓库
  `Track` 当前没有 ISRC 字段。

#### Spotify 作为目标

- 搜索 `limit` 最大 10，默认 `MigrationOptions.search_limit=5`，能落在范围内；
  但召回天然较低。必要时可以按 `track:`、`artist:` 重新组合 query，或对已知 ISRC
  用 `isrc:` 查询；后者需要额外的源侧 ISRC 通道。
- 创建歌单走 `POST /me/playlists`；私有/公开由 `public` 控制。
- 加曲每批最多 100 个 URI；仓库默认 50 条，adapter 仍应再 clamp。
- 目标搜索只能看到当前 market 的结果；必须显式指定 market 或在 adapter 里固定。
- 失败策略要允许“已写入 N 首后停止”，不能把部分成功当全量成功。

#### 迁移语义

- Spotify 的“收藏歌单”与“拥有歌单”不是一个概念；旧 `followers` 端点已弃用，
  新语义统一到 `/me/library`。
- 没有“删除歌单”端点，因此跨平台迁移不应依赖删除源/目标歌单。
- 不能把 Spotify 的私有歌单内容导出成公开数据集；迁移只用于用户自己的个人
  歌单，并且需要在界面上提示条目可读范围。

## 六、播放与歌词边界

### 6.1 官方 REST 不提供整曲音频

这是本次调研最重要的结论。

【官方】Web API 的 track/album/playlist/search 响应没有“完整音频 URL”字段。
可能出现的播放相关字段只有：

| 字段/端点 | 实际含义 |
|---|---|
| `preview_url` | 30 秒 MP3 试听；已弃用，新应用不能依赖 |
| `is_playable` | 当前 Spotify 账号/市场是否能在 Spotify 内播放 |
| `restrictions.reason` | `market` / `product` / `explicit` 等限制原因 |
| `/me/player` | 读取当前 Connect 播放状态或设备，不返回音频字节 |
| `/me/player/play` | 控制已激活的 Connect 设备，不是取流接口 |
| Web Playback SDK | 浏览器端创建 Spotify Connect 本地设备，走官方播放 |

因此不能把 Spotify 当作“返回 HTTP 直链的第三方音源”。

### 6.2 `preview_url`

【官方】

- 30 秒 MP3 试听，不是整曲。
- 在 2024-11-27 的变更中，多对象响应里的 preview URL 对新应用/部分旧开发模式
  应用关闭。
- 字段本身已标记 deprecate；新应用不能把它作为主播放路径。
- Developer Policy 还限制把试听作为独立服务提供。

本仓库如果遇到旧应用仍能返回 preview，可以构造：

```text
Availability::Preview { seconds: 30 }
```

但这只能作为兼容兜底，不能成为迁移后的完整播放方案。新接入不应依赖它。

### 6.3 Player API 与 Web Playback SDK

#### Player API

【官方】`/me/player`、`/me/player/play`、`/me/player/pause` 等端点用于控制
Spotify Connect 设备：

- 需要用户授权和相应 scope；
- `/me/player/play` 等播放控制需要 Premium；
- 没有激活设备时可能返回 `404` 或空状态；
- 它们不返回整曲音频字节，因此不能替代 `Platform::play_url`。

#### Web Playback SDK

【官方】

- 仅浏览器 JavaScript；
- 在浏览器中创建一个 Spotify Connect 本地设备；
- 必须 Spotify Premium，mobile-only Premium 不算；
- 商业项目需要 Spotify 事先书面批准；
- 主要用于网页/桌面 WebView，不是 Rust 原生播放器 SDK。

对本仓库而言：

- 当前 TUI 不能直接使用 Web Playback SDK；
- 未来桌面壳如果使用 WebView，可以把 SDK 嵌入播放页；
- 这仍然不是 `PlayUrl` 直链，而是官方 SDK 内部的播放通道；
- 需要 `streaming` scope 和 Premium，不能作为免费账号的默认播放层。

### 6.4 社区方案：librespot

`librespot-org/librespot` 是 Rust/MIT 的 Spotify Connect 客户端/接收器。

【社区/README】明确限制：

- 只支持 Spotify Premium；
- 不支持免费账号的广告、限制跳曲等能力；
- Spotify 已改变音频 DRM/key 交付机制；
- 某个 cutoff 之后创建的账号无法获得 librespot 所需的解密 key；
- 播放失败表现为 `audio key error 0 1`；
- 当前没有已知 workaround；
- 这是 Spotify 侧限制，不是配置问题；
- README 自述使用该代码连接 Spotify “probably forbidden by them”。

因此不能把 librespot 作为本仓库默认取流层，也不能把“社区可用”当作稳定承诺。
如果未来要实验，只能作为独立可选组件，并明确：

1. 仅限用户自己的 Premium 账号；
2. 不绕过 DRM 或市场限制；
3. 不随主程序默认启用；
4. 不承诺新账号可用；
5. 先核对 Developer Terms 与当地法律。

### 6.5 歌词与评论

【官方】Web API 没有歌词正文端点：

- track 只有 `explicit` 布尔值，表示是否含 explicit 内容，不是歌词；
- 没有逐行歌词、翻译、罗马音或歌词搜索；
- 没有歌曲评论端点；
- 没有相似歌曲端点；
- 没有 MV 播放端点。

因此：

- `Platform::lyric` 应返回 `NotImplemented`，不要伪造空歌词；
- `Platform::comments` 应返回 `NotImplemented`；
- `Platform::similar_songs` 应返回 `NotImplemented`；
- `Platform::mv_detail` / `mv_play_url` 应返回 `NotImplemented`。

## 七、官方缺失与收紧项

### 7.1 2024-11-27 收紧

【官方】新应用和仍在 Development Mode、且没有待审扩展申请的旧应用，不可访问：

1. Related Artists；
2. Recommendations；
3. Audio Features；
4. Audio Analysis；
5. Featured Playlists；
6. Category Playlists；
7. 多对象响应中的 30 秒 preview URL；
8. 一部分算法/Spotify 自有编辑歌单。

已有 Extended Mode 访问的应用不受同一批变更影响。这个区别对判断“文档里为什么
还有端点”很重要：端点可能存在，但对新应用返回 403 或被政策禁止。

### 7.2 2026-02 端点收缩

除了前文的批量端点移除，还要注意：

| 能力 | 2026-02 后状态 | 本仓库含义 |
|---|---|---|
| 批量歌曲/专辑/歌手详情 | 移除 | 必须逐条请求 |
| 新发行浏览 | 移除 `/browse/new-releases` | 不能做“新歌广场” |
| 分类与分类歌单 | 移除 | `playlist_square` 不能建立在此上 |
| 歌手热门歌曲 | 移除 `/artists/{id}/top-tracks` | `ArtistDetail.hot_songs` 无来源 |
| 用户公开资料/歌单 | 移除 `/users/{id}` 系列 | 只能围绕当前用户 |
| 市场列表 | 移除 `/markets` | market 由用户/配置决定 |
| 搜索上限 | 10 | 迁移召回下降 |

### 7.3 能力对照

| 能力 | Spotify 官方现状 | 说明 |
|---|---|---|
| 歌曲搜索 | 可用 | `/search?type=track` |
| 专辑搜索/详情 | 可用 | 单条详情可用，批量已移除 |
| 歌手搜索/详情 | 部分可用 | 基础资料与专辑可用，热门歌曲不可用 |
| 歌单搜索 | 可用 | 搜索返回歌单元数据 |
| 我的歌单 | 可用 | `/me/playlists` |
| 公开歌单条目 | 仅 owner/collaborator | 其他公开歌单拿不到 `items` |
| 歌单创建 | 可用 | `/me/playlists` |
| 歌单改名/描述 | 可用 | `PUT /playlists/{id}` |
| 加/删曲目 | 可用 | 单次最多 100 URI |
| 删除歌单 | 无 | 只能取消保存/取消关注 |
| 收藏歌曲 | 可用 | `/me/tracks`、`/me/library` |
| 收藏写入 | 可用 | 单次最多 40 URI |
| 听歌历史 | 可用 | `/me/player/recently-played` |
| 关注歌手 | 可用 | `/me/following` |
| 红心 | 可用 | 统一为 library save/remove |
| 每日推荐 | 无公开端点 | 不能映射 |
| 私人 FM/电台 | 无公开端点 | 不能映射 |
| 官方榜单 | 无公开曲库端点 | 不能映射 |
| 歌单广场 | 无/已关闭 | Featured/Category 已不可用 |
| 热搜/搜索建议 | OpenAPI 未提供 | 不能映射 |
| 歌词 | 无 | 不能映射 |
| 评论 | 无 | 不能映射 |
| MV | 无公开端点 | 不能映射 |
| 完整音频直链 | 无 | 不能映射 `play_url` |
| 30 秒试听 | 旧应用/部分场景 | 已弃用，新应用不可依赖 |
| Show/Episode/Audiobook | 有单独资源 | 与本仓库 `Radio` 模型不完全对齐 |

## 八、社区方案对照

### 8.1 `librespot-org/librespot`

【社区】

- Rust，MIT；
- Spotify Connect 客户端/接收器，不是 Web API 封装；
- 支持多种音频后端；
- 只支持 Premium；
- 受 Spotify 音频 DRM/key 交付变更影响；
- 已知失败 `audio key error 0 1`；
- README 自述可能违反 Spotify 条款。

定位：可以作为独立播放器实验，不适合嵌入本仓库作为默认 `Platform` 实现。

### 8.2 `ramsayleung/rspotify`

【社区】

- Rust，MIT；
- Spotify Web API 封装；
- 支持全部授权流和端点 helper；
- README 已宣布进入 maintenance mode。

定位：如果未来要做 Web API 适配，可参考其类型与授权流程；但不能把“第三方
封装存在”当作官方维护承诺，也不能假设它已经覆盖 2026 的端点变化。

### 8.3 官方示例与 SDK

【官方/社区】

- `spotify/web-api-examples`：官方 Web API 示例仓库，含 PKCE 示例。
- `spotify/web-api-ts-sdk`：官方 TypeScript SDK。
- Web Playback SDK：官方浏览器播放 SDK。

对本仓库：

- PKCE 示例适合对照授权流程；
- TypeScript SDK 不适合直接作为 Rust 依赖；
- Web Playback SDK 只能作为未来桌面 WebView/网页层的播放方案；
- 目前没有官方 Rust 原生播放 SDK。

### 8.4 社区方案的共同结论

1. **元数据路线可以走 Web API。**
2. **整曲播放没有稳定、合规、可直接嵌入 Rust/TUI 的官方直链方案。**
3. **librespot 的技术可用性受账号创建时间和 Premium 限制，且条款风险高。**
4. **第三方 SDK 的维护状态和 2026 API 变化必须单独验证。**

## 九、地区、合规与错误处理

### 9.1 地区与 market

【官方】Spotify 的国家/市场选择页在 2026-12-07 可看到约 292 个市场/语言条目
（含同一市场的语言变体），其中可见：

- 香港：`hk-zh`、`hk-en`；
- 澳门：`mo-zh`、`mo-en`；
- 台湾：`tw`；
- 新加坡：`sg`；
- 页面未列出中国大陆 `cn` 条目。

这只能说明“官方市场选择页没有列中国大陆”，不能据此对当地法律可用性下结论。
实现时必须：

- 使用用户账号实际 market；
- 对目录请求显式带 `market`；
- 对 `restrictions.reason=market` 明确报不可用；
- 不实现任何地区绕过、代理伪装或 IP 欺骗。

### 9.2 Developer Policy 红线

【官方】Developer Policy（2025-05-15 生效）和 Developer Terms 的关键限制：

- 不得用 Spotify Content 训练机器学习/AI；
- 不得反向工程、反编译、提取源码或绕过技术保护；
- 不得绕过地区限制；
- 不得做 stream ripping、永久复制或下载整曲；
- 不得抓取、索引 Spotify Service 或歌单数据；
- 不得存储、聚合或建立 Spotify Content 数据库，运营 SDA 必需除外；
- 本地缓存只限临时元数据/封面，以及 Premium 的 Conditional Downloads；
- 不得把 Spotify Content 转给第三方；
- 不得做 ringtone、游戏、语音助手或非交互式 webcasting；
- 不得把 Spotify Content 与其他服务内容混播，也不得 segue/mix/overlap；
- 不得做面向儿童或商业场所（店内/零售）的产品；
- 不得模仿或替代 Spotify 核心体验，除非有书面许可；
- Streaming 仅限 Premium；
- 商业 Streaming SDA 基本不允许；
- 必须提供断连账号并删除用户数据的机制；
- 必须显示 Spotify 标识并回链；
- 不得把元数据、封面或试听作为独立服务。

对本项目尤其是：

- “多平台聚合 + 单曲换源”不能把 Spotify 音频和其他平台音频拼接、混播或交叉
  淡入淡出；
- 公开分发的客户端即使标为“个人自用”，也不能当然获得 Spotify 的商业/再分发
  许可；
- 不应把 Spotify token、Client Secret 或用户数据上传到第三方；
- 应提供 logout 并删除本地 token/账号关联数据。

### 9.3 安全要求

- 不请求 Spotify 用户名/密码；只走 OAuth。
- 不把 Client Secret 打进 CLI/桌面客户端。
- 不把 token 写进日志、错误信息、埋点或崩溃报告。
- token 文件使用 `music-store` 现有的 keychain/加密能力，不新增明文配置路径。
- Web API 调试日志对 `Authorization`、`code`、`code_verifier`、`refresh_token`
  做脱敏。
- 回调服务只监听 loopback，校验 `state`，一次性使用后关闭。

### 9.4 错误映射到 `PlatformError`

| Spotify 响应 | 建议映射 | 说明 |
|---|---|---|
| `400` 参数非法 | `Config` | `limit`、`type`、URI、JSON 拼错 |
| `401` token 失效 | `Unauthorized` | 先刷新；刷新失败则重新授权 |
| `403` scope 不足 | `Unauthorized` | 重新授权并补 scope |
| `403` 歌单 owner/collaborator 限制 | `Unavailable` | 明确说明只能读本人/协作歌单 |
| `403` Premium 限制 | `NeedsAccount` 对应到 `Availability`；平台错误可用 `Unavailable` | 不要把会员限制伪装成网络错误 |
| `403` 地区限制 | `Unavailable` | reason 写清 market restriction |
| `404` 资源不存在/无激活设备 | `Unavailable` | 不要无限重试 |
| `429` rate limit/quota | `RiskControl` | message 带 `Retry-After`，执行退避 |
| `5xx` 或超时 | `Network` | 有限重试 |
| JSON 结构不符 | `BadResponse` | 不猜测字段 |

`Availability` 的 raw 映射建议：

| Spotify 字段 | 临时 `Availability` | 注意 |
|---|---|---|
| `is_playable=true` | 原始语义上是 `Playable` | **不能**直接用于本仓库 `probe`，除非 `play_url` 真能工作 |
| `restrictions.reason=market` | `Unavailable` | 当前 market 不可用 |
| `restrictions.reason=product` | `NeedsAccount` | 通常表示需要 Premium |
| `restrictions.reason=explicit` | `Unavailable` | 受 explicit 设置限制 |
| `is_playable=false` | `Unavailable` | 不要当成功 |
| `preview_url` 存在 | `Preview { seconds: 30 }` | 仅旧应用/兼容场景 |
| 没有 `market` 或字段缺失 | 不能可靠判断 | 固定带 `market`，不要猜 |

### 9.5 与换源调度的耦合

本仓库 `music-service::switch` 的契约是：

```text
probe -> Availability::Playable -> play_url
probe -> Availability::Preview  -> play_url（试听兜底）
```

如果 Spotify 适配器把 `is_playable=true` 直接映射成 `Playable`，换源调度会认为
该源可取流，然后调用 `play_url`；但 Web API 没有直链，最终一定失败。这不是
“取流偶发失败”，而是语义错误。

因此二选一：

1. **只做元数据**：Spotify 的 `probe` 对所有曲目返回 `Unavailable` 或
   `NeedsAccount`，reason 明确写“需在 Spotify 官方客户端播放”，并让能力表排除
   本仓库播放路径；
2. **做外部播放桥接**：另建 `spotify` 外部播放器/WebView，由它承担播放，不把
   Spotify 当成 `PlayUrl` 提供者。

不能在没有直链能力时返回 `Playable`。

## 十、与本仓库 Platform 模型的适配差异

### 10.1 当前模型

【仓库】

- `PlatformId` 当前只有 `Netease`、`Kugou`、`QQ`、`Local`。
- `PlatformId::all()` 固定返回三个网络平台。
- `Track` 主键是 `source + source_id`。
- `Platform::play_url` 返回 `PlayUrl`，要求可播放 HTTP URL。
- `Platform::probe` 返回 `Availability`。
- `Platform::search` 使用统一的 `SearchQuery`，只有关键词、分类、limit，没有
  offset/market/ISRC。
- `PlatformCapabilities` 目前没有“可播放”或“仅元数据”能力位。
- `music-service::switch` 默认把所有已注册平台都视为潜在播放源。

这意味着即使新增 `PlatformId::Spotify`，如果 `probe` 或能力位语义没有同步调整，
上层仍会把 Spotify 选进换源链路。

### 10.2 能力映射

建议在真正适配前采用以下判断：

| 能力 | 建议值 | 说明 |
|---|---|---|
| `playlist_search` | `true` | `/search?type=playlist` 可用，但只保证元数据 |
| `my_playlists` | `true` | `/me/playlists` |
| `playlist_square` | `false` | Featured/Category 对新应用关闭，相关端点也已移除 |
| `toplist` | `false` | 无公开榜单端点 |
| `playlist_write` | `true` | 创建/改名/描述/加删曲目可用；删除歌单不支持 |
| `album_detail` | `true` | `/albums/{id}` + `/albums/{id}/tracks` |
| `artist_detail` | 有条件 | 基础资料和专辑可；热门歌曲已移除 |
| `mv_detail` | `false` | 无 MV 端点 |
| `daily_recommendations` | `false` | 无公开每日推荐 |
| `liked_songs` | `true` | `/me/tracks` |
| `liked_write` | `true` | `/me/library`，40 URI/请求 |
| `listening_history` | `true` | `/me/player/recently-played` |
| `cloud_tracks` | `false` | 无云盘 |
| `followed_artists` | `true` | `/me/following` |

如果上层把 `artist_detail` 的 `hot_songs` 当必填，建议暂时声明 `false`，或者先
明确 UI 允许空热门歌曲。不要声明一个用户点进去只有空列表的能力。

### 10.3 `Track` / `Playlist` / `Account` 字段映射

#### Track

```text
source       = Spotify
source_id    = track.id
title        = track.name
artists      = track.artists -> Artist { name, artist_id }
album        = track.album.name
album_id     = track.album.id
duration_secs = track.duration_ms / 1000
cover_url    = 最大 album image 的 url
credits      = 空
```

注意事项：

- `Track.external_ids.isrc` 当前没有归宿字段；若要提升迁移匹配，需要先评估
  模型层新增可选 ISRC，本次不改。
- `credits` 没有官方字段，应保持空，不要从别的平台推断词曲编。
- `cover_url` 短时效，不能长期持久化。

#### Playlist

- `playlist_id` 用裸 id。
- `track_count` 用 `items.total`，但只有可读条目时可靠。
- `tags` 无来源，保持空。
- `subscribed` 需要额外关系查询，不能直接照抄 `public`。
- `tracks` 只能作为预览；全量顺序应从 `items` 分页读取。

#### Account

- `user_id` 建议用 `account_id`。
- `nickname` 用 `display_name`。
- `vip` 在无法确认时用 `Unknown`。
- 统计字段需要额外请求，不能从 `/me` 推断。

### 10.4 登录模型

【仓库】`LoginMethodKind` 当前没有纯 OAuth 专属 kind；`ExternalOAuth` 是最近的
选择。

- Spotify 不应声明 `ImportedCookie`，因为正式接口不是 Cookie 会话。
- 可以声明 `ExternalOAuth`，但实现是 PKCE + 浏览器 + 本地 callback。
- 需要持久化 `access_token`、`refresh_token`、`expires_at`、`scope`、
  `client_id`；`client_secret` 不应进入客户端。
- 授权回调需要 loopback HTTP server；TUI 必须能暂停输入、打开浏览器、等待
  回调并校验 state。

### 10.5 搜索模型

【仓库】`SearchQuery` 只有 `keyword`、`category`、`limit`：

- 没有 `market`、`offset`、`type` 列表；
- 没有 ISRC/专辑/歌手过滤参数；
- `limit` 可能大于 Spotify 的 10；
- `category = Mv/Lyric` 在 Spotify 必须返回 `UnsupportedCategory` 或
  `NotImplemented`，不能拼一个无效 type。

适配建议：

1. adapter 内把 `limit` clamp 到 10；
2. 固定 market 来源（用户设置或账号 market）；
3. `Song` 映射 `type=track`，其余按表映射；
4. 对 `Mv`、`Lyric` 明确返回 `UnsupportedCategory`；
5. 不在通用 `SearchQuery` 里塞平台特化字段，平台特化逻辑留在 Spotify 目录内。

### 10.6 迁移与写操作的模型差异

- Spotify 创建歌单不依赖用户 id；使用 `POST /me/playlists`。
- 写歌单需要完整 URI，不能直接把 `Track.source_id` 透传。
- `add_playlist_tracks` 的 100 上限必须在 adapter 内再 clamp。
- `remove_playlist` 没有真正的删除语义。
- `set_playlist_tags` 无官方字段。
- `set_playlist_subscribed` 可映射 `/me/library`，但语义是保存/取消保存。
- 源侧公开歌单条目不可读，迁移必须限制为本人/协作歌单。

### 10.7 目录、构建与测试约束

如果未来真正接入：

- 需要新增 `PlatformId::Spotify`、显示名、命令行短名、配置与注册表；
- 会破坏当前“三平台网络适配器”的数量假设，必须同步检查 CLI/TUI 的所有遍历；
- 仍应保持平台特化逻辑只在 `crates/music-adapter/src/spotify/`；
- 需要增加一个“不支持直链”的能力位或显式播放策略，否则 `switch` 语义会出错；
- 如果新增目录，文件结构应与其他平台同构，但不应在骨架文件里塞伪实现；
- `cargo build`/`cargo test` 必须回到无 warning、全绿；
- 公开 API 与模块状态变化时同步 `docs/API.md` 和对应 README。

本次任务只新增调研文档，不新增 `PlatformId`、不改 adapter、不跑平台代码。

## 十一、如果以后实现的分阶段路线

### 11.1 路线 A：只做元数据与歌单（推荐先做）

范围：

- Client Credentials 目录搜索；
- PKCE 登录；
- track/album/artist 详情；
- `/me`、`/me/playlists`、`/me/tracks`、`/me/player/recently-played`、
  `/me/following`；
- 歌单创建、改名、描述、加删曲目、保存/取消保存；
- 不实现 `play_url`；`probe` 明确报告本仓库不能直接播放。

优点：

- 与 Spotify 官方政策最接近；
- 不需要处理 DRM、音频密钥和 Premium 播放；
- 可以完成“迁移到 Spotify”和“Spotify 元数据浏览”。

限制：

- 不能在 TUI 内播放 Spotify；
- 不能迁移任意公开 Spotify 歌单；
- 搜索召回受 `limit=10` 限制。

### 11.2 路线 B：Spotify 作为迁移目标，而不是播放源

范围：

- 其他平台歌单 -> Spotify：可用；
- Spotify 歌单 -> 其他平台：只支持当前用户拥有/协作歌单；
- 播放仍由原平台或其他平台承担。

这是最符合本仓库“多平台聚合 + 单曲换源”能力的低风险组合。需要在 UI 上明确
标注“Spotify 仅迁移，不提供直链播放”。

### 11.3 路线 C：官方客户端/Web Playback SDK 播放

范围：

- 桌面壳新增 WebView；
- 使用 Web Playback SDK 创建 Connect 设备；
- 需要 Premium 和 `streaming` scope；
- 由官方 SDK 播放，不把音频 URL 注入 `PlayUrl`；
- CLI/TUI 只控制播放状态或打开官方客户端。

风险：

- 当前 TUI 无法直接使用；
- 商业分发需要书面批准；
- Premium 是所有播放路径的前提；
- 不应把 SDK 播放伪装成普通 HTTP 音源。

### 11.4 路线 D：librespot 实验层

只在明确接受以下风险时考虑：

- 仅 Premium；
- 新账号可能因 DRM/key cutover 直接不可用；
- 需要独立缓存/凭据目录并设置严格权限；
- README 自述可能违反 Spotify 条款；
- 不进入默认构建，不作为 `Platform` 的默认取流实现；
- 不提供 DRM 绕过或 key 获取实现。

本仓库当前不建议把这条路线作为主线。

### 11.5 不建议的路线

- 直接把 `preview_url` 当整曲播放；
- 用浏览器抓包得到的非公开音频 URL；
- 用 librespot 破解/绕过新账号 DRM；
- 把 Spotify 音频与其他平台音频混播；
- 把抓取到的 Spotify 歌单/元数据建成公开数据库；
- 把 Client Secret、token 或用户 Cookie 提交到仓库。

## 十二、参考资料

### 12.1 官方

- Web API 总览：<https://developer.spotify.com/documentation/web-api>
- OpenAPI schema：<https://developer.spotify.com/reference/web-api/open-api-schema.yaml>
- Authorization：<https://developer.spotify.com/documentation/web-api/concepts/authorization>
- Authorization Code with PKCE：<https://developer.spotify.com/documentation/web-api/tutorials/code-pkce-flow>
- Redirect URI：<https://developer.spotify.com/documentation/web-api/concepts/redirect_uri>
- Scopes：<https://developer.spotify.com/documentation/web-api/concepts/scopes>
- Quota modes：<https://developer.spotify.com/documentation/web-api/concepts/quota-modes>
- Rate limits：<https://developer.spotify.com/documentation/web-api/concepts/rate-limits>
- Access token：<https://developer.spotify.com/documentation/web-api/concepts/access-token>
- Refreshing tokens：<https://developer.spotify.com/documentation/web-api/tutorials/refreshing-tokens>
- Playlists：<https://developer.spotify.com/documentation/web-api/concepts/playlists>
- Track relinking：<https://developer.spotify.com/documentation/web-api/concepts/track-relinking>
- API calls：<https://developer.spotify.com/documentation/web-api/concepts/api-calls>
- Spotify URIs/IDs：<https://developer.spotify.com/documentation/web-api/concepts/spotify-uris-ids>
- Web Playback SDK：<https://developer.spotify.com/documentation/web-playback-sdk>
- 2024-11-27 变更：<https://developer.spotify.com/blog/2024-11-27-changes-to-the-web-api>
- 2025-04-15 扩展访问：<https://developer.spotify.com/blog/2025-04-15-updating-the-criteria-for-web-api-extended-access>
- 2026-02-06 开发者访问与平台安全：<https://developer.spotify.com/blog/2026-02-06-update-on-developer-access-and-platform-security>
- 2026-02 changelog：<https://developer.spotify.com/documentation/web-api/references/changes/february-2026>
- 2026-02 迁移指南：<https://developer.spotify.com/documentation/web-api/tutorials/february-2026-migration-guide>
- 2026-03 changelog：<https://developer.spotify.com/documentation/web-api/references/changes/march-2026>
- 2026-05 changelog：<https://developer.spotify.com/documentation/web-api/references/changes/may-2026>
- 2026-07 changelog：<https://developer.spotify.com/documentation/web-api/references/changes/july-2026>
- Developer Policy：<https://developer.spotify.com/policy>
- Developer Terms：<https://developer.spotify.com/terms>
- 国家/市场选择页：<https://www.spotify.com/us/select-your-country/>

### 12.2 社区

- librespot：<https://github.com/librespot-org/librespot>
- rspotify：<https://github.com/ramsayleung/rspotify>
- 官方 Web API 示例：<https://github.com/spotify/web-api-examples>
- 官方 TypeScript SDK：<https://github.com/spotify/web-api-ts-sdk>

### 12.3 仓库内

- `crates/music-core/src/platform.rs`：`Platform` trait、`PlatformError`、
  `PlatformCapabilities`。
- `crates/music-core/src/model/platform.rs`：`PlatformId`、`Quality`。
- `crates/music-core/src/model/track.rs`：`Track`、`Availability`、`PlayUrl`。
- `crates/music-core/src/model/entity.rs`：`Playlist`、`PlaylistDetail`。
- `crates/music-core/src/model/account.rs`：`Account`、`VipStatus`。
- `crates/music-service/src/matcher.rs`：标题/歌手/时长 ±5 秒匹配。
- `crates/music-service/src/migrate.rs`：歌单迁移流程。
- `crates/music-service/src/switch.rs`：`probe -> play_url` 的换源契约。

## 十三、待确认

1. 用真实账号确认目标 market；目录请求必须带哪个 market、账号默认 market 是否
   随账号变化。
2. 2026-02 端点收紧对“已有 Development Mode 集成”的最终生效范围，尤其是
   3 月 9 日推迟后的时间线。
3. Development Mode 的“Premium 要求”是应用 owner 必须 Premium，还是所有授权
   用户都必须 Premium；官方公告的不同页面表述需要一起核对。
4. `GET /me` 在真实响应中是否仍返回 `product`，以及如何可靠获取 Premium 状态；
   当前 schema 仍有 deprecated 字段，但 changelog 已标移除。
5. 搜索中文标题、繁简、英文别名和多位歌手的实际召回质量；本文没有做真实查询。
6. `GET /playlists/{id}/items` 对公开歌单、协作歌单、已关注歌单的实际响应差异；
   owner/collaborator 限制已经由文档明确，但仍需实测错误 body。
7. 封面 URL 的具体有效期与 CDN 行为；应按官方短时效约束做保守缓存。
8. Development/Extended 的精确限流数值没有公开；只能按 429 + `Retry-After`
   运行时适配。
9. `external_ids.isrc` 在 2026-03 恢复后的稳定范围，以及是否所有 market/track
   都返回。
10. `GET /me/tracks`、`GET /me/player/recently-played` 的未来变更；接入前重新
    检查 changelog。
11. librespot 的 DRM/key cutoff 具体账号时间边界；README 只给出“apparent cutoff
    date”，不能用它推断所有账号。
12. 若未来实现，是否需要在 `PlatformCapabilities` 中新增“可直链播放”能力位，
    以及 `switch` 如何排除仅元数据平台。

## 十四、本次改动范围

本次只新增调研文档，并同步文档导航：

- 新增：`docs/SPOTIFY_RESEARCH.md`；
- 更新：`README.md` 文档导航；
- 更新：`docs/STRUCTURE.md` 的 docs 目录树；
- 不新增 `PlatformId::Spotify`；
- 不新增 Spotify adapter 或骨架实现；
- 不修改 `docs/API.md`（没有公开 API 或模块状态变化）；
- 不执行 `cargo build` / `cargo test`（本次没有 Rust 代码变更）。
