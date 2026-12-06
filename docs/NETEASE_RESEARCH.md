# 网易云音乐接口调研

> 调研日期：2026-12-05
>
> 本文记录官方公开接口事实、网页版实测与适配边界，不记录社区 Web 路由的逆向签名、
> 密钥、抓包参数或绕过平台限制的实现。当前仓库只实现 `netease/web/` 的网页版
> 直连接口与用户自己的 Cookie，不接入官方 OpenAPI。

## 一、调研范围与方法

### 1.1 证据来源

| 来源 | 用途 | 标记 |
|---|---|---|
| 网易云音乐开放平台文档中心 | 官方 OpenAPI 的准入、公共参数、端点、字段与错误码 | 【官方】 |
| 网易云音乐个人接入指南 / `ncm-cli` | 个人开发者可用路径 | 【官方】 |
| `NeteaseCloudMusicApiEnhanced/api-enhanced` 文档与源码 | 社区 Web/App 路由、参数与已知坑 | 【社区】 |
| 本仓库 `crates/music-adapter/src/netease/` | 当前适配层的真实实现与参数构造 | 【仓库】 |

### 1.2 官方文档的读取方式

开放平台文档首页是 qiankun 主应用，正文在独立子应用 `/st/platformDoc`。文档正文与目录都有匿名可读的 JSON 接口：

```bash
# 完整目录 + 每篇正文
curl -L 'https://developer.music.163.com/api/openplatform/developer/api/doc/category'

# 单篇正文
curl -L 'https://developer.music.163.com/api/openplatform/developer/apidoc/get?docId=<docId>'

# 文档搜索
curl -L 'https://developer.music.163.com/api/openplatform/apidoc/search?keyword=歌词'
```

这些接口只用于读取公开文档，不是业务 API。本文的官方结论均来自上述目录中的正文。

### 1.3 结论摘要

1. 网易云存在两套完全不同的接口体系：
   - 官方 OpenAPI：面向厂商/合作方，域名 `openapi.music.163.com`，需要 appId、私钥签名、设备信息和 accessToken。
   - 社区 Web/App 路由：第三方项目对网页端/客户端接口的封装，使用数字 id 与 Cookie 登录态。
2. 当前仓库的顶层参数构造保留社区路由名，真实网页版直接调用
   `music.163.com` 的 `/api/*` 接口，不经过社区封装层。
3. 开放平台提供个人入驻入口；个人应用拿到 appId/privateKey 后走同一套官方 OpenAPI。官方 `ncm-cli` 也是这套接口的参考客户端。
4. 官方 OpenAPI 使用加密后的字符串 ID；社区 Web 路由使用数字 ID。两者不能混用。
5. 官方目录中未发现“创建歌单/删除歌单”能力；社区 Web 路由有。歌单迁移写回时需要区分这两条线。
6. 网页版匿名可搜索、看详情/歌词；免费曲可匿名取流，付费/会员曲返回空 URL。登录只提升个人数据与可播范围，
   不是搜索的前置条件。
7. 当前仓库只落地网页版；官方 OpenAPI 的材料仅作为调研背景，不产生运行时代码、
   环境变量或 CLI 开关。

---

## 二、官方开放平台

### 2.1 准入与个人开发者

【官方】开放平台地址：<https://developer.music.163.com/st/developer/>

官方接入类型包括移动应用、IoT 设备、网页应用、游戏联运、活动接入、网易云音认证等。常见门槛：

- 需要厂商/商务入驻，由平台分配 `appId`、`channel`、`deviceType`、`os` 等字段；
- 私钥由接入方生成，公钥上传到控制台；
- 个人开发者可通过开放平台个人入驻申请；实际可用能力以控制台为准；
- 个人场景官方提供 `ncm-cli`：

```bash
npm install -g @music163/ncm-cli
ncm-cli login
```

`ncm-cli` 的播放依赖本机 mpv 或网易云 App，但它的网络请求可以作为官方 OpenAPI 的实测参照。

### 2.2 公共参数与限制

【官方】音乐 OpenAPI 统一域名：`https://openapi.music.163.com`

公共参数（除匿名/二维码 key 等少数接口外）：

| 参数 | 说明 |
|---|---|
| `appId` | 平台分配的应用 ID |
| `signType` | 固定 `RSA_SHA256` |
| `sign` | 请求签名 |
| `timestamp` | 毫秒时间戳，服务端校验时效（文档举例超过 5 分钟拒绝） |
| `bizContent` | 业务参数的 JSON 字符串 |
| `accessToken` | 登录令牌；匿名接口不需要，其他接口按文档要求传 |
| `device` | 设备信息 JSON |

关于 `appSecret`：端点文档引用的「IOT 公共参数」不含它；官方 `ncm-cli` 0.1.7
的真实请求也不带它。刷新 token 时 `appSecret` 作为 `clientSecret` 放进
`bizContent`。本仓库不接入官方 OpenAPI，因此不实现这些签名与 token 配置。

`device` 必含字段：

```text
channel, deviceId, deviceType, appVer, os, osVer, brand, model, clientIp
```

其中 `channel`、`deviceType`、`os`、`brand` 通常由平台分配，不能随意填。

限制：

- 限流以 AppID + 接口为单位，文档示例阈值约为 50；
- 触发限流返回 `-444` / `-445` / `-446`；
- 未登录或非会员只返回试听片段或无链接；
- `accessToken` / `refreshToken` 至少预留 512 字符空间；
- 业务 ID 多为加密字符串，不是网页端的数字 ID。

常见错误码：

| 错误码 | 含义 |
|---|---|
| `1406` | token 过期 |
| `1407` | 账号不存在或封禁 |
| `1408` | token 无效 |

### 2.3 登录与 token 生命周期

| 能力 | 官方端点 | 关键参数 |
|---|---|---|
| 获取登录二维码 | `/openapi/music/basic/user/oauth2/qrcodekey/get/v2` | `type=2`、`expiredKey=300` |
| 轮询二维码状态 | `/openapi/music/basic/oauth2/device/login/qrcode/get` | `key`、`clientId`；需匿名 token |
| 匿名登录 | `/openapi/music/basic/oauth2/login/anonymous` | `clientId` |
| 回调 code 换 token | `/openapi/music/basic/user/oauth2/token/get/v2` | `grantCode` |
| 刷新 token | `/openapi/music/basic/user/oauth2/token/refresh/v2` | `clientId`、`clientSecret`、`refreshToken` |

二维码状态：

| 状态 | 含义 |
|---|---|
| `800` | 不存在或过期 |
| `801` | 等待扫码 |
| `802` | 授权中 |
| `803` | 授权登录成功 |
| `804` | 未知错误 |

token 默认有效期：accessToken 7 天，refreshToken 20 天。任意接口提示 token 过期时先刷新；`1407` / `1408` 直接引导重新登录。

#### 2.3.1 官方 `ncm-cli` 实测校正（2026-12-05）

【官方客户端实测】对 `@music163/ncm-cli` 0.1.7 的匿名登录、二维码 key、轮询请求做了参数对照。只记录参数名与结构，不记录签名、token 或用户凭据。

公共参数：

```text
appId, signType=RSA_SHA256, timestamp, bizContent, device, accessToken, sign
```

实测**不带** `appSecret`。`device` 字段：

```json
{
  "deviceType": "openapi",
  "os": "ncmcli",
  "appVer": "0.1.7",
  "channel": "ncmcli",
  "model": "Mac_arm64_cli",
  "brand": "ncmcli",
  "osVer": "15.0",
  "clientIp": "<真实公网出口 IP>",
  "deviceId": "ncmcli_<24位十六进制>"
}
```

`clientIp` 不是 `127.0.0.1`；官方客户端在运行时自动获取公网出口 IP。用回环地址会得到：

```text
code=400
message=公共参数校验失败，请检查os/channel/brand等是否符合约定
```

二维码请求：

| 步骤 | bizContent |
|---|---|
| 获取二维码 key | `{"type":2,"expiredKey":"300"}` |
| 轮询状态 | `{"key":"<uniKey>","clientId":"<appId>"}` |

二维码响应 `data` 为 `{qrCodeUrl, uniKey}`；轮询等待时 `data` 为 `{accessToken:"", status:801, msg:"等待扫码"}`，授权成功后 `status=803` 并返回用户 `accessToken`。

另一个实测差异：匿名 token 调用户信息/搜索接口返回 `code=301`（`用户未授权当前接口`），这是“需要用户登录”，不是响应格式异常。适配层把它映射为 `LoggedOut` / `Unauthorized`。

### 2.4 官方 OpenAPI 能力表

以下路径均来自官方文档目录正文。【官方】

#### 搜索

| 能力 | 官方路径 | 关键参数 |
|---|---|---|
| 搜索歌曲 | `/openapi/music/basic/search/song/get/v3` | `keyword`、`limit`、`offset`、`qualityFlag` |
| 搜索专辑 | `/openapi/music/basic/search/album/get/v2` | `keyword`、`limit`、`offset` |
| 搜索歌手 | `/openapi/music/basic/search/artists/get/v2` | `keyword`、`limit`、`offset` |
| 搜索歌单 | `/openapi/music/basic/search/playlist/get/v2` | `keyword`、`limit`、`offset` |
| 综合搜索 | `/openapi/music/basic/complex/search` | `keyword` |
| 搜索提示词 | `/openapi/music/basic/search/suggest/keyword/get/v2` | `keyword` |
| 搜索热词 | `/openapi/music/basic/search/hot/keyword/get/v2` | `limit` |
| 热搜榜 | `/openapi/music/basic/search/charts/list/get` | — |

#### 歌曲、播放与歌词

| 能力 | 官方路径 | 关键参数 |
|---|---|---|
| 歌曲详情 | `/openapi/music/basic/song/detail/get/v2` | `songId`、`withUrl`、`bitrate`、`level` |
| 批量歌曲信息 | `/openapi/music/basic/song/list/get/v2` | `songIdList` |
| 歌曲播放 URL | `/openapi/music/basic/song/playurl/get/v2` | `songId`、`bitrate`、`level`、`effects`、`immerseType` |
| 批量播放 URL | `/openapi/music/basic/batch/song/playurl/get` | `songIds` |
| 不可播文案 | `/openapi/music/basic/song/text/play/get/v2` | `songId` |
| 歌词 | `/openapi/music/basic/song/lyric/get/v2` | `songId` |
| 逐字歌词 | `/openapi/music/basic/song/lyric/word/by/word/get` | `songId` |

官方音质口径：

- `bitrate`：128 标准、192 较高、320 极高、999 无损、1999 Hi-Res；
- `level`：`vivid`、`sky`、`jymaster`、`jyeffect`；
- 无损以上需要开通高品质服务；
- 官方优先级：杜比 > 沉浸环绕 > 超清母带 > 高清臻音 > Hi-Res > 无损 > 极高 > 标准。

官方歌词字段：

- `/song/lyric/get/v2`：`lyric`、`transLyric`、`txtLyric`、`romalrc`、`noLyric`、`pureMusic`；
- `/song/lyric/word/by/word/get`：`lyrics`、`ytlrcs`、`lrc`、`tlyric`；
- 逐字结构：`WordByWordLyricVO { start, duration, words }`；
- 官方明确说明 `ytlrcs` 只是时间与 yrc 对齐，格式仍是逐行，没有逐字翻译。

#### 歌单、专辑、艺人

| 能力 | 官方路径 | 关键参数 |
|---|---|---|
| 歌单详情 | `/openapi/music/basic/playlist/detail/get/v2` | `playlistId` |
| 歌单曲目 v3 | `/openapi/music/basic/playlist/song/list/get/v3` | `playlistId`、`limit`（最多 500）、`offset` |
| 歌单曲目 v5 | `/openapi/music/basic/playlist/song/list/get/v5` | `playlistId`、`limit`、`offset` |
| 用户创建的歌单 | `/openapi/music/basic/playlist/created/get/v2` | `limit`、`offset` |
| 用户收藏的歌单 | `/openapi/music/basic/playlist/subed/get/v2` | `limit`、`offset` |
| 用户红心歌单 | `/openapi/music/basic/playlist/star/get/v2` | — |
| 收藏歌单 | `/openapi/music/basic/playlist/sub/v2` | `playlistId` |
| 取消收藏歌单 | `/openapi/music/basic/playlist/unsub/v2` | `playlistId` |
| 批量加歌到歌单 | `/openapi/music/basic/playlist/song/batch/like` | `playlistId`、`songIdList` |
| 批量删除歌单歌曲 | `/openapi/music/basic/playlist/song/batch/delete` | `playlistId`、`songIdList` |
| 专辑详情 | `/openapi/music/basic/album/detail/get/v2` | `albumId` |
| 专辑曲目 | `/openapi/music/basic/album/song/list/get/v3` | `albumId`、`limit`、`offset` |
| 艺人详情 | `/openapi/music/basic/artist/detail/get/v2` | `artistId` |
| 艺人热门歌曲 | `/openapi/music/basic/artists/song/list/get` | `artistId`、`limit`、`offset` |
| 用户收藏的艺人 | `/openapi/music/basic/artist/subed/get/v2` | `limit`、`offset` |

【官方】目录中未发现“创建歌单”“删除歌单”接口。官方只提供收藏关系与歌单内歌曲的增删。

#### 推荐、榜单、评论、用户

| 能力 | 官方路径 | 关键参数 |
|---|---|---|
| 每日推荐 | `/openapi/music/basic/recommend/songlist/get/v2` | `limit`（最大 40） |
| 推荐歌单 | `/openapi/music/basic/recommend/playlist/get` | `limit`、`offset` |
| 心动模式 | `/openapi/music/basic/song/play/intelligence/get` | `songId`、`type`、`playlistId`、`count` |
| 私人漫游 | `/openapi/music/basic/private/fm/roaming/song/list` | 场景参数 |
| 榜单列表 | `/openapi/music/basic/toplist/get/v2` | — |
| 评论列表 | `/openapi/music/basic/comments/get/v2` | `resourceId`、`type`、`limit`、`offset`、`cursor` |
| 歌曲热评 | `/openapi/music/comment/get-best-comments-by-song` | `songId` |
| 发布一级评论 | `/openapi/v1/resource/comments/add` | `threadId`、`content`、`resourceType` 等 |
| 回复评论 | `/openapi/v1/resource/comments/reply` | `commentId`、`threadId`、`content` 等 |
| 用户基本信息 | `/openapi/music/basic/user/profile/get/v2` | — |
| 听歌排行 | `/openapi/music/basic/query/song/record/get` | 时间范围参数 |

评论列表的官方 `type` 是字符串资源类型（`song` / `playlist` / `album` 等），与社区 Web 路由的数字 `type` 不同。

---

## 三、社区 Web/App 路由

### 3.1 来源与维护状态

- 原版 `Binaryify/NeteaseCloudMusicApi` 已归档，README 仅保留“保护版权,此仓库不再维护”。
- 当前可参考资料是 `NeteaseCloudMusicApiEnhanced/api-enhanced`（MIT，Node.js 22+）：
  - <https://github.com/NeteaseCloudMusicApiEnhanced/api-enhanced>
  - <https://neteasecloudmusicapienhanced.js.org/>

社区项目提供的是路由封装：对外是 `/song/detail`、`/playlist/detail` 这类短路径，内部再转换为平台 Web/App 请求。本文的“社区路由”指对外路由，不展开内部签名与加密。

### 3.2 搜索与详情

| 能力 | 社区路由 | 关键参数 / 坑 |
|---|---|---|
| 搜索 | `/cloudsearch` | `keywords`、`type`、`limit`、`offset`；比 `/search` 返回更全 |
| 歌曲详情 | `/api/v3/song/detail` | `c=[{"id":...}]`；社区路由文档写最多 1000 首，但网页版实测 231 首可用、232 首返回 `code=400`，本项目固定每批 200 首 |
| 专辑 | `/api/v1/album/{id}` | 路径参数；网页直连返回专辑元数据与 `songs` |
| 歌手单曲 | `/api/v1/artist/{id}` | 路径参数；网页直连返回 `artist` 与最多 50 首 `hotSongs` |
| 歌手专辑 | `/api/artist/albums/{id}` | `limit`、`offset`；返回 `hotAlbums` 与 `more` |
| 歌手热门 | `/artist/top/song` | `id` |
| 相似歌手 | `/simi/artist` | 对外参数 `id`；底层原始接口使用 `artistid` |
| 相似歌单 | `/simi/playlist` | 对外参数 `id` 是歌曲 id，不是歌单 id |
| 相似 MV | `/simi/mv` | `mvid` |
| 相似歌曲 | `/simi/song` | `id`（歌曲 id）；这是社区封装路由，网页直连见下方 |

网页直连相似歌曲是 `GET /api/v1/discovery/simiSong?songid=<歌曲 id>&limit=<n>`。
参数名必须是 `songid`，传 `id` 返回 `code=400`。

### 3.3 歌单

| 能力 | 社区路由 | 关键参数 / 坑 |
|---|---|---|
| 歌单详情 | `/playlist/detail` | `id`、`n=100000`、`s=8`；只给前 10 首，`trackIds` 完整 |
| 歌单全量 | `/playlist/track/all` | `id`、`limit`、`offset` |
| 创建歌单 | `/playlist/create` | `name`、`privacy`（0 公开 / 10 私密）、`type`（NORMAL / VIDEO / SHARED） |
| 删除歌单 | `/playlist/delete` | `id`，多个用逗号分隔；底层增强实现会转成 `ids='[id]'` |
| 增删歌单歌曲 | `/playlist/tracks` | `op=add/del`、`pid`、`tracks` 逗号分隔 |
| 我的歌单 | `/user/playlist` | `uid`、`limit` 默认 30、`offset`、`includeVideo=true` |
| 喜欢列表 | `/likelist` | `uid` |
| 喜欢/取消喜欢 | `/like` | `id`、`like=true/false` |
| 听歌排行 | `/user/record` | `uid`、`type=1` 周 / `0` 全部 |
| 关注歌手 | `/artist/sublist` | `limit`、`offset`、`total=true` |

底层增强实现的歌单曲目写入使用 `/api/v1/playlist/manipulate/tracks`，参数是 `trackIds=JSON.stringify([...])` 与 `imme=true`；`/playlist/tracks` 是对外封装。真实接入时不要同时按两套参数名调用。

### 3.4 播放、歌词与推荐

| 能力 | 社区路由 | 关键参数 / 坑 |
|---|---|---|
| 播放 URL | `/song/url/v1` | `id`、`level`；未登录/非会员只返回试听片段 |
| 歌词 | `/lyric` | `id`、`tv=-1`、`lv=-1`、`rv=-1`、`kv=-1`、`_nmclfl=1` |
| 逐字歌词 | `/lyric/new` | `id`、`cp=false`、`tv/lv/rv/kv/yv/ytv/yrv=0` |
| 每日推荐 | `/recommend/songs` | `afresh` |
| 每日歌单 | `/recommend/resource` | — |
| 私人 FM | `/personal/fm` | — |
| 心动模式 | `/playmode/intelligence/list` | `id`、`pid`、可选 `sid` |

### 3.5 评论

评论资源类型必须区分“列表/热门评论”和“发评论”两套口径。社区文档中：

```text
0 歌曲
1 MV
2 歌单
3 专辑
4 电台节目
5 视频
6 动态
7 电台
```

对应用户的 `threadId` 前缀：

```text
0 R_SO_4_
1 R_MV_5_
2 A_PL_0_
3 R_AL_3_
4 A_DJ_1_
5 R_VI_62_
6 A_EV_2_
7 A_DR_14_
```

| 能力 | 社区路由 | 关键参数 |
|---|---|---|
| 歌曲评论 | `/comment/music` | `id`、`limit`、`offset`、`before` |
| 专辑评论 | `/comment/album` | 同上 |
| 歌单评论 | `/comment/playlist` | 同上 |
| MV 评论 | `/comment/mv` | 同上 |
| 电台节目评论 | `/comment/dj` | `id`、`limit`、`offset` |
| 视频评论 | `/comment/video` | `id`、`limit`、`offset` |
| 动态评论 | `/comment/event` | `threadId`，不是数字 id |
| 热门评论 | `/comment/hot` | `id`、`type`、`limit`、`offset` |
| 发/删评论 | `/comment` | 发送 `t=1`；删除 `t=0`；`type`、`id`/`threadId`、`content`、`commentId` |
| 评论点赞 | `/comment/like` | `type`、`cid`、`t`、`id`/`threadId` |

注意：不同版本文档对“发送评论”的底层参数写法不同。社区对外路由 `/comment` 使用 `type` + `id` + `content`；增强版内部还可能走 `threadId` + `resourceType` + `expressionPicId` + `bubbleId`。适配层只应固定一套，不能混写。

网页直连歌曲评论是 `GET /api/v1/resource/comments/R_SO_4_<歌曲 id>`，参数
`limit`、`offset`。响应同时包含 `hotComments` 与 `comments`；`hotComments`
可能不受 `limit` 约束固定返回 15 条，客户端需要自行截断。

### 3.6 榜单与电台

| 能力 | 社区路由 | 关键参数 / 坑 |
|---|---|---|
| 所有榜单 | `/toplist` | — |
| 榜单详情 | `/playlist/detail` | 排行榜也是歌单，传榜单 id；`/top/list` 已废弃 |
| 榜单摘要 | `/toplist/detail` | — |
| 歌手榜 | `/toplist/artist` | `type=1` 华语 / `2` 欧美 / `3` 韩国 / `4` 日本 |
| 电台推荐 | `/dj/recommend` | — |
| 电台分类 | `/dj/catelist` | — |
| 新版分类树 | `/dj/category/list` | 无需登录 |
| 分类推荐 | `/dj/recommend/type` | `type`，不是 `cateId`，也不是 `/dj/category/recommend` |
| 订阅/取消订阅 | `/dj/sub` | `rid`、`t=1/0` |
| 订阅列表 | `/dj/sublist` | — |
| 电台详情 | `/dj/detail` | `rid` |
| 电台节目 | `/dj/program` | `rid`、`limit`、`offset`、`asc` |
| 节目详情 | `/dj/program/detail` | `id` |
| 节目榜 | `/dj/program/toplist` | `limit`、`offset` |
| 分类热门电台 | `/dj/radio/hot` | `limit`、`offset`、`cateId` |
| 个性推荐 | `/dj/personalize/recommend` | `limit` 默认 6，最多 6 |

### 3.7 登录

| 能力 | 社区路由 | 关键参数 / 坑 |
|---|---|---|
| 手机登录 | `/login/cellphone` | `phone`、`countrycode=86`、`password` / `md5_password` / `captcha` |
| 邮箱登录 | `/login` | 仅 163 网易邮箱；`email`、`password` / `md5_password` |
| 登录状态 | `/login/status` | — |
| 刷新登录 | `/login/refresh` | — |
| 二维码 key | `/login/qr/key` | 三个二维码接口都要带时间戳防缓存 |
| 二维码生成 | `/login/qr/create` | `key`、`qrimg=true` |
| 二维码检测 | `/login/qr/check` | `key`；800/801/802/803 |
| 发送验证码 | `/captcha/sent` | `phone`、`ctcode` 默认 86 |
| 新版发送验证码 | `/captcha/sent/v1` | `phone`、`ctcode` |
| 校验验证码 | `/captcha/verify` | `phone`、`captcha`、`ctcode` |

当前仓库已实现网页二维码、浏览器 Cookie 导入、手机号 + 密码/短信验证码与
网易邮箱 + 密码。上表是社区封装路由；网页版真实请求使用下面这组
`music.163.com` 直连端点，不使用社区封装的 `/login/cellphone`、`/login`。

| 网页能力 | 直连端点 | 关键参数 / 坑 |
|---|---|---|
| 手机号密码 / 验证码 | `POST /api/w/login/cellphone` | `type=1`、`https=true`、`phone`、`countrycode`、`password=<MD5>` 或 `captcha`、`remember=true` |
| 网易邮箱密码 | `POST /api/w/login` | `type=0`、`https=true`、`username`、`password=<MD5>`、`rememberLogin=true` |
| 发送短信验证码 | `POST /api/sms/captcha/sent` | `ctcode`、`cellphone`、`secrete=music_middleuser_pclogin` |
| 登录前置 Cookie | `GET /api/nuser/account/get` | 首次请求下发 `NMTID` 等基础 Cookie；缺少时邮箱登录容易被判异常 |

旧的 `/api/login/cellphone`、`/api/login` 实测返回 `401 无权限访问. ENC`。
`-460` 表示上游风控，适配器映射为 `RiskControl` 并直接报错，不绕过。

手机登录不要频繁调用，容易触发风控。登录后只需要持久化 `MUSIC_U`；`__csrf` 参与 weapi 签名，不能丢；`NMTID` 是辅助标识。

### 3.8 YRC 逐字歌词格式

【社区】`/lyric/new` 返回的 YRC 是明文，常见两种行：

元数据 JSON 行：

```json
{"t":0,"c":[{"tx":"作曲: "},{"tx":"柳重言","li":"...","or":"orpheus://..."}]}
```

逐字行：

```text
[16210,3460](16210,670,0)还(16880,410,0)没...
```

字段依次是：

```text
[行起始ms,行时长ms](字起始ms,字时长ms,标志位)文字...
```

解析时：

- 跳过 `{` 开头的元数据行；
- `Syllable.offset_ms` 用“字绝对时间 - 行起始时间”；
- `version` 字段与格式无关，不能用来判断是否逐字；
- 没有逐字片段的普通行按行级歌词返回。

---

## 四、本仓库的落地边界

### 4.1 顶层参数构造对应哪一套

【仓库】`crates/music-adapter/src/netease/` 下的端点常量保留社区 Web 路由名：

```text
/cloudsearch
/song/url/v1
/song/detail
/playlist/detail
/comment/*
/toplist
/dj/*
/login/*
```

因此：

- 参数构造按社区路由核对，用于分类展示与单元测试；
- 顶层构造不引入官方 OpenAPI 的 `bizContent`、`device`、`sign`，也不引入官方加密 ID；
- 网页版只实现 `music.163.com` 直连接口与用户自己的 Cookie 会话；不实现社区封装层的逆向签名或设备指纹。

### 4.2 本次调研修正的偏差

| 位置 | 原实现 | 修正 |
|---|---|---|
| `rank.rs` | 榜单详情用 `/top/list` | 改为 `/playlist/detail`；`/top/list` 已废弃 |
| `detail.rs` | 相似歌单以歌单 id 为种子 | 改为以歌曲 id 为种子；相似歌手注明底层 `artistid` |
| `comment.rs` | 数字 type 映射为 歌曲/专辑/歌单/MV | 改为 歌曲 0 / MV 1 / 歌单 2 / 专辑 3，并补节目 4、视频 5 |
| `radio.rs` | 分类推荐 `/dj/category/recommend` + `cateId` | 改为 `/dj/recommend/type` + `type` |
| `user.rs` | 喜欢接口用 `trackId` | 改为社区 `/like` 的 `id` |
| `auth.rs` | 只有登录端点 | 补验证码端点、手机国家码、邮箱 md5 密码 |
| `suggest.rs` | 只有 `/search/suggest` | 补 `/search/suggest/pc`、`/search/suggest/mobile` |

### 4.3 已落地的网页版路径

`Platform` trait 为专辑、歌手与 MV 详情/播放新增默认方法，网易云新增 `netease/web/`：

- `config.rs` / `cookie.rs`：Cookie 文件、合并 `Set-Cookie`、Unix `0600` 持久化；
- `client.rs`：`music.163.com` 的 GET/POST、Referer/Origin/UA、错误映射；
- `login.rs`：网页二维码 `type=3`、`801/802/803` 轮询；手机号密码/短信
  `/api/w/login/cellphone`、网易邮箱 `/api/w/login`、短信发送
  `/api/sms/captcha/sent`，并先取 `NMTID` 基础 Cookie；
- `search.rs`：`POST /api/cloudsearch/pc`，六类搜索；
- `load.rs`：`/api/v3/song/detail` 与 `/api/song/enhance/player/url/v1`；
- `album.rs`：`/api/v1/album/<id>` 专辑详情与曲目；
- `artist.rs`：`/api/v1/artist/<id>` 与 `/api/artist/albums/<id>`；
- `mv.rs`：`/api/v1/mv/detail` 与 `/api/song/enhance/play/mv/url`；
- `lyric.rs`：`/api/song/lyric` 行级歌词；
- `comments.rs`：`/api/v1/resource/comments/R_SO_4_*` 热门/最新评论；
- `similar.rs`：`/api/v1/discovery/simiSong` 相似歌曲；
- `mod.rs`：`NeteaseWebPlatform` 实现 `Platform`。

CLI 默认构造网页版平台。

### 4.4 边界与后续

- 直链不持久化，缓存必须带 TTL；
- 只缓存元数据，不缓存音频；
- 凭据不进日志、不进埋点；
- 个人自用，不分发账号凭据、不做账号池、不对外提供内容服务；
- 歌单迁移仍只做“读取 + 匹配 + 生成迁移清单”，写回能力单独评估官方/社区两条线的权限差异；
- 不接入官方 OpenAPI；网页版只用公开网页接口和用户自己的 Cookie。

---

## 五、网易云网页版真实接入（默认）

### 5.1 实测端点（2026-12-05，账号能力于 2026-12-06 补测）

以下路径均在 `https://music.163.com` 上直接验证，`Referer: https://music.163.com/`，
匿名 Cookie 为空即可完成搜索/详情/歌词：

| 能力 | 直连端点 | 参数/说明 |
|---|---|---|
| 搜索 | `POST /api/cloudsearch/pc` | 表单 `s`、`type`、`limit`、`offset`、`total=true` |
| 登录二维码 key | `POST https://interface.music.163.com/api/login/qrcode/unikey` | 表单 `type=3`，返回 `unikey` |
| 登录轮询 | `POST https://interface.music.163.com/api/login/qrcode/client/login` | 表单 `key`、`type=3`；`800/801/802/803` |
| 账户状态 | `GET /api/nuser/account/get` | 匿名返回 `{"code":200,"account":null,"profile":null}` |
| 账号统计 | `GET /api/v1/user/detail/<uid>` | `profile.follows/followeds/playlistCount`、`level`、`listenSongs` |
| 喜欢歌曲 id | `GET /api/song/like/get?uid=<uid>` | 返回 `ids`；当前账号实测 343 首 |
| 红心/取消红心 | `POST /api/song/like` | 表单 `trackId`、`userid`、`like=true/false`、`csrf_token`；重复设置幂等 |
| 关注歌手数 | `GET /api/artist/sublist?limit=1&offset=0` | 返回 `count`；支持翻页 |
| 每日推荐 | `GET /api/v1/discovery/recommend/songs` | 返回 `data.dailySongs`；当前账号实测 30 首 |
| 歌曲详情 | `GET /api/v3/song/detail` | `c=[{"id":"<数字 id>"}]` |
| 专辑详情 | `GET /api/v1/album/<id>` | 返回 `album` 与按顺序排列的 `songs`；非法 id 为 `code=400/404` |
| 歌手详情 | `GET /api/v1/artist/<id>` | 返回 `artist`、最多 50 首 `hotSongs`、`more` |
| 歌手专辑 | `GET /api/artist/albums/<id>` | `limit`、`offset`；返回 `hotAlbums`、`more` |
| MV 详情 | `GET /api/v1/mv/detail?id=<数字 id>` | 参数名是 `id`；返回简介、发行日期、互动数据与 `brs` 清晰度列表 |
| MV 播放地址 | `GET /api/song/enhance/play/mv/url?id=<数字 id>&r=<br>` | `r` 为 240/480/720/1080；返回短时效 mp4 直链，资源级 `data.code` 需单独检查 |
| 播放地址 | `GET /api/song/enhance/player/url/v1` | `ids=["<id>"]`、`level`、`encodeType` |
| 歌词 | `GET /api/song/lyric` | `id`、`lv`、`tv`、`rv` |
| 歌曲评论 | `GET /api/v1/resource/comments/R_SO_4_<id>` | `limit`、`offset`；`hotComments` / `comments` |
| 相似歌曲 | `GET /api/v1/discovery/simiSong` | `songid`、`limit`、`offset`；用旧版歌曲字段 |

歌单直连端点（已用登录 Cookie 实测）：

| 能力 | 直连端点 | 参数/说明 |
|---|---|---|
| 歌单详情 | `GET /api/v6/playlist/detail` | `id`、`n=10`、`s=8`；`trackIds` 完整，`tracks` 只是预览 |
| 搜索歌单 | `POST /api/cloudsearch/pc` | `type=1000`，`s`、`limit`、`offset`；匿名可用 |
| 歌单全量曲目 | `GET /api/v3/song/detail` | 按 `trackIds` 分批 `c=[{"id":"..."},...]`，每批 200 首；网页版 `/api/playlist/track/all` 直连 404 |
| 我的歌单 | `GET /api/user/playlist` | 先取 `profile.userId`；`uid`、`limit`、`offset`、`includeVideo=true` |
| 歌单广场 | `GET /api/playlist/list` | `cat`、`order=hot`、`limit`、`offset`、`total=true`；`order=new` 当前返回空 |
| 官方榜单 | `GET /api/toplist` | 返回 `list`；榜单详情仍走歌单详情 |
| 创建歌单 | `POST /api/playlist/create` | `name`、`privacy=0/10`、`type=NORMAL`、`csrf_token` |
| 改名 | `POST /api/playlist/update/name` | `id`、`name`、`csrf_token` |
| 改描述 | `POST /api/playlist/desc/update` | `id`、`desc`、`csrf_token` |
| 改标签 | `POST /api/playlist/tags/update` | `id`、`tags`（分号分隔）、`csrf_token` |
| 加/删曲目 | `POST /api/playlist/manipulate/tracks` | `op=add/del`、`pid`、`trackIds=JSON.stringify([...])`、`imme=true`、`csrf_token` |
| 删除歌单 | `POST /api/playlist/remove` | `ids=JSON.stringify([id])`、`csrf_token`；`/playlist/delete` 返回 400 |
| 收藏/取消收藏 | `POST /api/playlist/subscribe` / `unsubscribe` | `id`、`csrf_token` |

`/api/playlist/catlist`、`/api/playlist/highquality` 在网页直连下返回 404，
不要直接照搬社区封装路由。标签请求必须使用分号分隔；平台标签库之外的标签
即使返回 `code=200` 也可能被清空。写接口的 `code=200` 才代表成功；空 URL、
空响应和 `code=301` 都会显式报错。`code=401` 既可能是登录失效，也可能是
业务拒绝（如“下架歌曲无法收藏”），需要结合 `message` 区分。

账号能力还有一组社区路由在网页直连下不可用，不要接入：

| 社区路由 | 网页直连结果 |
|---|---|
| `GET /api/recommend/songs` | 404 |
| `GET /api/v1/recommend/songs` | 404 |
| `GET /api/user/subcount` | 404 |
| `GET /api/likelist` | 404 |
| `GET /api/user/detail?uid=...` | 404 |
| `GET /api/song/like?uid=...` | 400；读取必须用 `/api/song/like/get` |

### 5.2 匿名搜索实测

`POST /api/cloudsearch/pc`，`s=五月天&type=1&limit=5&offset=0` 返回
`code=200`，`result.songCount=302`。分类参数与官方/社区一致：

| 统一分类 | `type` | 返回字段 |
|---|---|---|
| 单曲 | `1` | `result.songs` |
| 专辑 | `10` | `result.albums` |
| 歌手 | `100` | `result.artists` |
| 歌单 | `1000` | `result.playlists` |
| MV | `1004` | `result.mvs` |
| 歌词 | `1006` | `result.songs`（歌曲命中，不是歌词文本） |

因此“搜索必须先登录”不是平台事实，而是官方 OpenAPI 的权限限制；网页版匿名
搜索不需要登录。

### 5.3 网页登录：二维码、手机号与邮箱

1. `POST https://interface.music.163.com/api/login/qrcode/unikey`，表单 `type=3`，得到 `unikey`；
2. 二维码内容为 `https://music.163.com/login?codekey=<unikey>`，可直接在浏览器打开；
3. 轮询 `POST https://interface.music.163.com/api/login/qrcode/client/login`，表单 `key=<unikey>&type=3`；
4. `803` 时服务端通过 `Set-Cookie` 或 JSON `cookie` 下发 `MUSIC_U`、`__csrf` 等；
5. 适配器合并 Cookie 并写入 `~/.config/music-player/netease-web-cookie.json`（Unix `0600`）。

这条路径就是网页版登录，不要求 appId/私钥。

手机号/邮箱登录同样只使用网页 Cookie：

1. 若 Cookie 中没有 `NMTID`，先 `GET /api/nuser/account/get` 获取基础 Cookie；
2. 手机号密码或验证码：`POST /api/w/login/cellphone`，`type=1`，密码传
   MD5 摘要或传 `captcha`；
3. 网易邮箱密码：`POST /api/w/login`，`type=0`，`username` 为网易邮箱，
   `password` 为 MD5 摘要；
4. 短信验证码：`POST /api/sms/captcha/sent`，表单
   `ctcode=86&cellphone=<号码>&secrete=music_middleuser_pclogin`；
5. 成功后服务端通过 `Set-Cookie` 下发 `MUSIC_U` / `__csrf`，适配器复核
   `/api/nuser/account/get` 再保存 `0600` Cookie 文件。

密码只在进程内存中计算 MD5，不写入命令行历史、会话文件或日志。`code=502`
表示账号或密码错误；`-460` 表示风控，必须原样报错，不尝试绕过。

### 5.4 播放边界实测

- 免费曲示例 `1330348068`（起风了）：匿名 `standard` 返回 128k URL，`exhigh`
  返回 320k URL，`expi=1200`；
- 请求 `lossless`/`hires` 但账号无权限时，平台会静默降级为 `exhigh`，适配器按
  响应的 `level/br` 标注实际音质；
- 付费/会员曲示例 `422104138`（后来的我们）、`385781`（突然好想你）：匿名取流
  返回 `url=null`、`code=-110`、`fee=1`；
- 适配器把空 URL 映射为 `Availability::NeedsAccount`，不会返回假直链；
- 登录后仍以平台实际返回为准：无 VIP/无版权时继续明确失败。

### 5.5 与官方 OpenAPI 的边界

| 维度 | 网页版 | 官方 OpenAPI |
|---|---|---|
| 身份 | Cookie（`MUSIC_U` / `__csrf`） | appId + RSA + accessToken |
| 登录 | 网页二维码 `type=3`、手机号密码/短信、网易邮箱密码 | 官方设备码与匿名 token |
| ID | 数字 id | 加密字符串 id |
| 匿名搜索 | ✅ | ❌（返回 `301`） |
| 个人数据 | 网页 Cookie 范围内 | 官方授权范围内 |
| 凭据文件 | `netease-web-cookie.json` | `netease-token.json` |

两套 ID 与登录态不能混用。本仓库选择网页版，不接入官方 OpenAPI。

### 5.6 测试

网页版测试使用 `wiremock` 本地 server，不访问真实网易云，覆盖：

- 匿名搜索与 DTO 映射；
- 账户状态与旧 Cookie 过期；
- 二维码 `801/802/803` 状态机；
- 手机号密码/短信、邮箱密码登录的请求字段、MD5 摘要、失败响应与 `-460` 风控；
- 失败响应中的 JSON Cookie 不合并、成功后才持久化；
- `Set-Cookie` 合并、Cookie 文件 `0600` 持久化；
- 空播放 URL 不误判成功；
- 实际音质按响应 `level/br` 标注；
- MV 详情映射、浮点文件大小兼容、真实 mp4 直链与空 URL 错误；
- 歌单详情 `trackIds` 全量顺序、分批 `v3/song/detail` 拼接；
- 我的歌单翻页、歌单广场、榜单与 `null` 字段兼容；
- 账号资料聚合、统计子请求容错、未登录 `Unauthorized`；
- 喜欢 id 分页与 `v3/song/detail` 顺序补全、红心表单 `csrf_token`；
- 每日推荐 `data.dailySongs` 映射与 `limit` 截断；
- 创建/改名/描述/标签/增删曲目/删除/收藏/取消收藏的请求参数与 `csrf_token`；
- 未登录、缺少 `__csrf`、空歌曲 id 的显式错误。

## 六、实现范围

- 只使用 `netease/web/`：网页搜索、详情、歌词、探测、取流、网页登录
  （二维码/手机号/邮箱）与歌单读写；
- 不注册任何官方 OpenAPI 适配模块，不读取官方 appId、私钥、device 或 token；
- 不提供官方 OpenAPI 的 CLI 或环境变量开关；
- 官方 OpenAPI 的准入、端点与 token 资料只保留在本文第二节，作为不采用方案的背景。

---

## 七、参考资料

### 官方

- 网易云音乐开放平台：<https://developer.music.163.com/st/developer/>
- 开放平台文档中心：<https://developer.music.163.com/st/platformDoc>
- 个人接入指南（`ncm-cli`）：开放平台文档目录 → 个人接入指南
- 音乐 API 文档 → 公共 → 访问方式
- 用户登录 API → 获取登录二维码 / 轮询二维码状态 / 回调 code 换取 accessToken / 刷新 AccessToken

### 社区

- `NeteaseCloudMusicApiEnhanced/api-enhanced`：<https://github.com/NeteaseCloudMusicApiEnhanced/api-enhanced>
- 社区文档：<https://neteasecloudmusicapienhanced.js.org/>
- 原版 `Binaryify/NeteaseCloudMusicApi`：<https://github.com/Binaryify/NeteaseCloudMusicApi>（已归档）

### 仓库内

- `docs/音乐平台API调研报告.md`
- `crates/music-adapter/src/netease/README.md`
- `docs/API.md`
