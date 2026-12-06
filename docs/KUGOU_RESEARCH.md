# 酷狗音乐接口调研

> 调研日期：2026-12-05；概念版补充：2026-12-06
>
> 本文只记录接口事实、适配边界与仓库差异，不记录签名算法、密钥、盐值、设备指纹生成方式或任何绕过风控的实现。
> 项目默认已接入网易云网页版、酷狗公开接口与 QQ 社区 Web。酷狗默认使用
> `mobileservice.kugou.com` 公开移动端搜索、`m.kugou.com` 歌曲信息/免费取流与
> `lyrics.kugou.com` 歌词；同时提供两段网关签名材料时才自动切到社区网关。
> 签名细节只在代码内实现，本文不展开。

## 一、调研范围与方法

### 1.1 证据来源

| 来源 | 用途 | 标记 |
|---|---|---|
| 酷狗开放平台 `open.kugou.com` 文档中心 | 曲库开放组件、H5 播放器、酷狗小程序、IoT SDK、听歌识曲的准入与接口 | 【官方】 |
| 酷狗曲库开放计划页 `kugou.com/musiclibrary_openplan` | 产品定位、计费口径、接入形态 | 【官方】 |
| 酷狗概念版应用宝详情页 `sj.qq.com/appdetail/com.kugou.android.lite` | 概念版产品定位、包名、版本、官方功能说明 | 【官方】 |
| `MakcRe/KuGouMusicApi` 文档与 `module/` 源码 | 社区 Web/App 路由、参数、返回字段、已知坑 | 【社区】 |
| `KuGouMusicApi` 的概念版模块 `privilege_lite`、`song_url*`、`discovery_cards`、`ai_free_*`、`youth_*` | 概念版身份、权益、免费听、发现页、听歌排行与云同步协议 | 【社区】 |
| 3DM / 天极 2022 年概念版对比文章 | 早期 UI、频道/众乐、社交玩法的第三方描述（界面细节已过时） | 【第三方】 |
| `fcmfcm1999/mygo-music-kugou` | 2026-11 仍在直接调用酷狗接口的插件实现 | 【社区】 |
| `maotoumao/MusicFreePlugins`、`lyswhut/lx-music-desktop` | 播放器侧的音源外置模式与合规变化 | 【社区】 |
| 本仓库 `crates/music-adapter/src/kugou/` | 当前酷狗适配层实际使用的接口 | 【仓库】 |
| 本次对官方域名的最小 HTTP 探测 | 确认 `apiopen.kugou.com/gw` 与 `gateway.kugou.com` 的存在性 | 【实测】 |

### 1.2 官方文档的读取方式

`open.kugou.com` 的正文由 docsify 加载，直接抓页面只能拿到导航壳。正文是同一目录下的 Markdown：

```bash
# 曲库开放组件（新，原生 SDK）
curl -L 'https://open.kugou.com/docs/open-player/_sidebar.md'
curl -L 'https://open.kugou.com/docs/open-player/guid.md'
curl -L 'https://open.kugou.com/docs/open-player/android-sdk.md'
curl -L 'https://open.kugou.com/docs/open-player/question.md'

# 曲库开放组件（旧，H5 / 微信小程序）
curl -L 'https://open.kugou.com/docs/mini-player/h5.md'
curl -L 'https://open.kugou.com/docs/mini-player/ticket.md'

# IoT SDK
curl -L 'https://open.kugou.com/docs/iot-solution/SDK/README.md'
curl -L 'https://open.kugou.com/docs/iot-solution/SDK/功能列表/内容与推荐.md'

# 酷狗小程序
curl -L 'https://open.kugou.com/docs/mini-app/api/_sidebar.md'
```

这些地址只用于读取公开文档，不是业务 API。

### 1.3 结论摘要

1. **酷狗没有面向个人开发者的公开 HTTP 曲库 API。** 官方开放平台提供的是 Android/iOS SDK、H5 播放器、酷狗小程序运行时、IoT SDK 和听歌识曲 SDK。小程序运行时内部有搜索/歌单/播放器 API，但只能在酷狗 App 内使用。
2. **官方曲库组件只给「在线播放能力」，不给音频直链。** 新 SDK 只支持标准音质 128 kbps，禁止缓存、下载、修改音频或拦截请求。
3. **`gateway.kugou.com` 不是开放平台接口。** 它是酷狗客户端网关，社区项目通过 `x-router` 头把请求路由到搜索、取流、歌单、评论等后端；这属于逆向封装，不是官方授权接入。
4. **`openapi.kugou.com` 也不是开放平台域名。** 在社区实现里它是 KMR 内容服务的 `x-router` 目标，与 `open.kugou.com` 无关。
5. **目前找到的唯一官方 HTTP 业务入口是 `https://apiopen.kugou.com/gw`。** 它只用于给 H5 播放器签发 ticket，需要开放平台颁发的 appid/appkey，不返回歌曲数据。
6. **社区路由仍然是三家里最活跃的一套。** `KuGouMusicApi` 文档列 190 个接口，源码 `module/` 下 256 个 `.js`，2026-12-05 仍在更新；但接入需要设备标识、签名、可选 SSA 二次验证，且标准版与概念版 token 不通用。
7. **酷狗默认接入公开移动端接口。** 匿名可完成六类搜索、歌词与免费曲取流；
   付费/会员曲明确返回需账号。社区网关作为可选签名模式保留，匿名设备下可能被
   SSA 拦截。歌单读写、详情、MV、评论、榜单、推荐、电台、搜索建议、账号扩展
   与扩展登录均已接入；新增接口目前以离线 fixture 验证为主。
8. **概念版是独立客户端，不是标准版换皮。** 它有独立的包名、appid、clientver、
   搜索版本、取流页面参数、签名材料和 token；官方定位是“免费听歌产品”，
   但免费听主要覆盖标准音质，320/无损仍受概念版 VIP 限制，蝰蛇档位还需要
   超级 VIP。本仓库已有 `Edition::Lite` 的部分身份切换，但尚未打通完整的
   概念版登录、签名、会话隔离和音质降级链路。

---

## 二、官方开放平台

### 2.1 产品矩阵

| 产品 | 形态 | 能拿到什么 | 个人/CLI 可用性 |
|---|---|---|---|
| 曲库开放组件（`open-player`） | Android/iOS 原生 SDK | 搜索歌曲、按 `hash + album_audio_id` 在线播放、播放控制 | 基本不可用：需企业资料、APP 已上架、审核、充值 |
| 曲库开放组件（`mini-player`，旧） | H5 JS、微信小程序插件、Android/iOS SDK | 搜索挂件、在线播放、ticket 鉴权 | 需开放平台 appid/appkey；只提供 128 kbps 播放 |
| 酷狗小程序 | 酷狗 App 内的小程序运行时 | 页面、网络、媒体、登录，以及 `searchSource`、歌单、播放器等运行时 API | 不是通用服务端 API；只能运行在酷狗 App 内 |
| IoT SDK（`ultimatetv`） | Android AAR，面向车机/音箱/电视 | 内容、播放、音质、歌词、K 歌、下载等 SDK 能力 | 需商务申请 PID/PKEY，按设备型号授权 |
| 听歌识曲 | Android/iOS SDK | 音频指纹识别、歌曲信息 | 商务合作，非公开 HTTP API |
| 品牌主页 | 运营合作 | 品牌页、店铺 | 与播放器无关 |

### 2.2 曲库开放组件的准入

【官方】`open-player/guid.md` 给出的开通流程：

1. 用公司公共账户注册酷狗账户，避免人员变动导致账号迁移问题。
2. 提交资料，审批要求包括：资料正确、**接入的 APP 已上架应用市场且能下载安装**、**只使用在线背景音乐播放场景**。
3. 审批通过后，在控制台下载 SDK、查看颁发的 appid/appkey，并充值调试。
4. 开发完成后提交验收资料，审批通过才可上线。

这意味着它不适合：

- 本地 CLI / 桌面播放器；
- 未上架的个人项目；
- 换源、歌单迁移这类需要读取音频地址的场景。

### 2.3 新 SDK 的接口形态

【官方】Android 2.0.4 / iOS 2.0.1 文档的核心接口只有两组：

#### 搜索

```text
path   /gw
method shareplugin.searchsong
v      1
```

业务参数：

| 参数 | 必选 | 说明 |
|---|---|---|
| `fromMiniSdk` | 是 | 固定传 `1`，传其它值会异常 |
| `keyword` | 是 | 歌名、歌手，或“歌手 歌名” |
| `page` | 否 | 默认 1 |
| `pagesize` | 否 | 默认 20 |
| `tag` | 否 | 传 `em` 时关键词用 `<em>` 包裹 |
| `cover` | 否 | 默认 0；1 返回封面地址 |

限制：

- `page * pagesize > 60` 时只返回前 60 条；
- 每次返回条数可能少于 `pagesize`，部分结果会被屏蔽；
- 建议 `pagesize=20`，更容易命中缓存。

返回的关键字段：

| 字段 | 类型 | 说明 |
|---|---|---|
| `album_audio_id` | int | 播放必传 |
| `fileHash` | string | 播放必传 |
| `fileName` | string | 歌曲名 |
| `singerName` | string | 歌手名 |
| `privilegeType` | int | 1 普通歌曲，2 会员歌曲，0 无法播放 |
| `privilege` | int | 标准音质权限位，按位解析下载/播放的付费与禁止状态 |
| `duration` | int | 时长，秒 |
| `sizable_cover` | string | 封面模板，`{size}` 可替换为 64/120/400/480 |
| `subjecttype` | int | 影视/电视剧/电影/游戏/动画/综艺等主题标识 |

#### 播放

SDK 不返回 URL，只按 `hash + album_audio_id` 播放：

```text
iOS:   playSongWithMusicHash:albumAudioId:
Android: playSingSong(album_audio_id, hash, callback)
```

【官方】常见问题明确：

- 只提供标准音质，码率 128；
- 不提供音频链接，不能缓存或下载；
- 只能通过酷狗 SDK 播放，不允许其它方式获取音频；
- 不允许监听或拦截酷狗数据请求；
- 没有伴奏、逐字歌词、音准等 K 歌接口；
- 调用播放 API 且播放达到 10 秒，算一次有效调用。

### 2.4 计费与限制

【官方】计费口径：

- 按**千次有效播放**计费；
- 普通歌曲与会员歌曲单价不同；
- 首次有效播放会预扣 1000 次，之后逐次递减；
- 单曲循环通过 seek 回到 0 秒不会重复扣费；
- 暂停、调整进度不重复扣费；
- SDK 不缓存，退出后重新播放同一首歌仍会再次扣费。

【官方】不支持的应用场景：

- K 歌、语聊房、直播间等需要录制或把音乐合入直播流的形式；
- 需要下载、缓存、二次分发的形式；
- 需要服务端直接取流的场景。

### 2.5 旧 H5 播放器与官方 ticket

【官方】`mini-player/h5.md` 与 `ticket.md` 描述的是旧版接入：

- H5 引入 `kgPlayerV2.min.js`；
- 初始化需要 `appid + ticket`；
- 支持搜索挂件、单曲/列表播放、播放控制、事件监听；
- 微信小程序走插件 `wx4f38007b839da9d3`；
- Android/iOS 走原生 SDK。

服务端 ticket 接口：

```text
POST https://apiopen.kugou.com/gw
Content-Type: application/x-www-form-urlencoded
```

参数包括：

```text
openappid, uuid, timestamp, nonce, signature,
method=shareplugin.minikugouapi, v=1,
user_openid, access_token, business_data
```

其中 `business_data.method=open_ticket`。返回：

```json
{
  "status": 1,
  "errcode": 0,
  "error": "",
  "timestamp": 1591880702,
  "data": { "ticket": "..." }
}
```

ticket 有效期 2 小时，官方建议服务端缓存。

【实测】不带参数请求 `https://apiopen.kugou.com/gw` 返回 HTTP 200：

```json
{"data":null,"status":0,"error_code":20010}
```

说明域名与路由存在，但只接受带开放平台签名的请求。签名算法不在本文记录范围。

### 2.6 IoT SDK：最接近「服务端 OpenAPI」的一条线

【官方】`iot-solution/SDK/README.md`：

- SDK 名 `ultimatetv`，文档基线 1.7.7（2026-10-30），适用 Android 车机、音箱、电视盒子；
- 需向酷狗商务申请 PID/PKEY，PID 关联具体设备型号；
- 能力覆盖账号、会员、内容与推荐、播放、音质与多声道、音效、歌词、视频、K 歌、收藏、下载；
- 内容侧入口包括 `UltimateSongApi`、`UltimateLongAudioApi`、`UltimateKtvApi`。

【官方】`内容与推荐.md` 列出了大量相对路径，例如：

| 能力 | SDK 内部路径 |
|---|---|
| 推荐歌单 | `playlist/awesome` |
| 每日推荐 | `awesome/everyday` |
| 歌单详情 | `playlist/info` |
| 歌单内歌曲 | `playlist/song` |
| 专辑信息 | `album/info` |
| 自建歌单列表 | `favorite/self/list` |
| 收藏歌单列表 | `favorite/other/list` |

但文档同时写明：

> 路径为相对路径，实际域名、签名和公共参数由 SDK 统一追加。

所以这些不是可直接调用的公开 HTTP 接口。IoT 文档侧栏还有一个「服务端 OpenAPI」入口，但当前 `SDK/OPENAPI/README.md` 返回 404；无法确认其是否已下线或仅对签约方开放。

### 2.7 酷狗小程序与听歌识曲

【官方】酷狗小程序文档的 API 目录是运行时能力：

```text
基础 / 路由 / 事件监听 / 界面 / 网络 / 数据缓存 /
媒体 / 资源 / 位置 / 设备 / 开放接口 / 参考信息
```

其中 `资源` 与 `媒体` 两章包含完整的音乐运行时 API：

| 能力 | 接口 |
|---|---|
| 综合搜索 | `searchSource({ type, keyword, page, pageSize })`，`type` 1 单曲 / 2 歌单 / 3 专辑 / 4 MV / 5 长音频 |
| 歌曲信息 | `getSongs({ album_audio_ids })` |
| 专辑 | `getAlbumsDetail`、`getAlbumSongs` |
| 歌单 | `getPlayListsDetail`、`getPlayListSongs`、`getCollectList`、`getCollectListSongs` |
| MV | `getMVsDetail` |
| 有声书 | `getAudioBookDetail`、`getAudioBookSongs` |
| BPM | `getBPM({ album_audio_id })` |
| 播放器 | `createMusicPlayer`、`setData`、`setDataUrl`、`insertData`、`getPlayList`、`playByIndex`、`play`、`pause`、`seek` |

但这不是外部程序可调用的 HTTP API：

- 代码运行在酷狗 App 的小程序沙箱里；
- 宿主负责登录态、鉴权和播放器生命周期；
- 这些接口返回歌曲元数据，不承诺返回音频直链；播放器按 `album_audio_id` 鉴权播放，或由调用方给 `setDataUrl` 传 URL；
- `MiniApp.request` 只能访问开发者自己的服务端；
- 不能把小程序 API 当成本地 CLI 的曲库接口。

登录通过 `listenOpenLogin` 获取酷狗用户信息。小程序是一条「在酷狗生态内做玩法」的路径，不是给第三方播放器取流的 OpenAPI。

【官方】听歌识曲页给出的能力：

- 平均识别 3～4 秒，准确率 93%；
- 4000 万正版曲库；
- Android/iOS SDK；
- 商务对接、报价、签约后提供 SDK；
- 不是公开 HTTP API。

---

## 三、社区 Web/App 路由

### 3.1 来源与维护状态

| 项目 | 事实 | 标记 |
|---|---|---|
| `MakcRe/KuGouMusicApi` | MIT；v1.6.3；1,138 star、731 fork；2026-12-05 仍在 push；文档列 190 个接口；`module/` 下 256 个 `.js` | 【社区】 |
| `fcmfcm1999/mygo-music-kugou` | MIT；2026-11-06 push；直接调用酷狗接口，不依赖外部 API 服务 | 【社区】 |
| `maotoumao/MusicFreePlugins` | 1,962 star；最后 push 2026-03-19；README 明确「收到告知函，不再提供国内音乐厂商的源」 | 【社区】 |
| `lyswhut/lx-music-desktop` | 56,009 star；软件本身不内置音源，靠外置脚本 | 【社区】 |

这组事实说明：

1. 社区路由仍可用，但维护成本高、变化快；
2. 播放器项目普遍把音源放到外置插件，避免主程序内置取流实现；
3. 平台发函后，项目会主动下架国内音源。把社区路由直接写进主程序，风险高于插件形态。

### 3.2 网关与 `x-router`

社区实现通常只连一个网关，再用 `x-router` 头选择后端：

| 域名 / 头 | 用途 | 标记 |
|---|---|---|
| `gateway.kugou.com` | 客户端 API 网关 | 【社区】 |
| `x-router: complexsearch.kugou.com` | 搜索 | 【社区】 |
| `x-router: trackercdn.kugou.com` | `/v5/url` 取流 | 【社区】 |
| `x-router: tracker.kugou.com` | `/v6/priv_url` 新取流 | 【社区】 |
| `x-router: media.store.kugou.com` | 权益查询 `/v2/get_res_privilege/lite` | 【社区】 |
| `x-router: kmr.service.kugou.com` | 歌曲详情 `/v1/audio/audio` | 【社区】 |
| `x-router: pubsongs.kugou.com` | 歌单详情 `/v3/get_list_info` | 【社区】 |
| `x-router: cloudlist.service.kugou.com` | 用户歌单增删改 | 【社区】 |
| `x-router: openapi.kugou.com` | KMR 专辑/歌手内容 | 【社区】 |
| `x-router: usercenter.kugou.com` | 用户详情 | 【社区】 |
| `x-router: everydayrec.service.kugou.com` | 每日推荐 | 【社区】 |
| `x-router: fm.service.kugou.com` | 电台 / 私人 FM | 【社区】 |
| `x-router: searchtip.kugou.com` | 搜索建议 | 【社区】 |
| `x-router: msearch.kugou.com` | 热搜 | 【社区】 |
| `x-router: sum.comment.service.kugou.com` | 评论数 | 【社区】 |
| `krcs.kugou.com` / `lyrics.kugou.com` | 歌词搜索 / 下载 | 【社区】 |
| `login-user.kugou.com` | 二维码登录 | 【社区】 |
| `expendablekmr.kugou.com` | 补充封面 | 【社区】 |

【实测】不带参数请求 `https://gateway.kugou.com/` 返回 403，响应头为 `kws`。这说明网关存在，但裸请求会被拒绝。

### 3.3 公共参数、设备标识与两套客户端

社区路由的公共参数通常包括：

```text
appid, clientver, clienttime,
dfid, mid, uuid,
signature
```

登录后还会带：

```text
token, userid, vip_token, vip_type
```

关键事实：

- `dfid` 可通过 `/register/dev` 获取；
- 搜索接口在缺少 cookie / `dfid` 时可能返回 `error_code: 152`；
- 设备字段参与签名，丢了会报签名错误；
- 部分响应带 `ssa-code`，表示触发二次验证；本项目不生成行为指纹，按
  `RiskControl` 返回；
- 部分歌曲会要求设备验证，未通过时取流可能返回 `20006` 或
  `20028`「本次请求需要验证」（MyGo 插件明确不支持这类验证）；
  搜索场景的签名失败也可能返回 `20006`，需结合 `error_msg`（如 `err signature`）判断。

【社区】酷狗有标准版与概念版（lite）两套客户端：

- 两套 appid 不同；
- 同一账号的 token 不通用；
- 概念版搜索会带不同的 `clientver`；
- 概念版有单独的会员与免费听逻辑。

包名、appid、clientver/versionCode 与页面参数属于客户端协议常量，下文按需
记录；盐值、签名串、密钥和设备指纹生成方式不记录。

### 3.4 搜索

| 能力 | 方法 | 路径 | 关键参数 | 备注 |
|---|---|---|---|---|
| 单曲 | GET | `/v2/search/song` | `keyword`、`page`、`pagesize`、`platform=AndroidFilter` | 还需 `iscorrection`、`privilegefilter`、`area_code`、`dopicfull` |
| 专辑 | GET | `/v1/search/album` | 同上，加 `category`、`sorttype`、`searchsong` | `sorttype` 0 全部 / 1 最新 |
| 歌手 | GET | `/v1/search/author` | `keyword`、`page`、`pagesize`、`platform` | |
| 歌单 | GET | `/v1/search/special` | 同上 | |
| MV | GET | `/v1/search/mv` | 同上 | |
| 歌词条目 | GET | `/v1/search/lyric` | 同上 | 返回歌词条目，不是歌词正文 |
| 综合搜索 | GET | `/v6/search/complex` | `keyword`、`page`、`pagesize`、`cursor` | baseURL 为 `complexsearch.kugou.com` |
| 搜索建议 | GET | `/v2/getSearchTip` | `keyword`、各类 `*TipCount` | `x-router: searchtip.kugou.com` |
| 热搜 | GET | `/api/v3/search/hot_tab` | `navid=1`、`plat=2` | `x-router: msearch.kugou.com` |
| 歌词搜索 | GET | `https://lyrics.kugou.com/v1/search` | `hash` 或 `keyword`、`duration`、`album_audio_id` | 独立域名，不经网关 |

搜索返回中与统一模型相关的字段：

| 酷狗字段 | 含义 |
|---|---|
| `hash` / `FileHash` | 32 位歌曲主键 |
| `songname` / `FileName` / `audio_name` | 歌曲名 |
| `singername` / `author_name` / `authors` | 歌手 |
| `album_id` / `AlbumID` | 专辑 id |
| `album_audio_id` / `mixsongid` | 专辑音频 id / 混排 id |
| `duration` / `timelen` | 时长，注意秒与毫秒的差异 |
| `privilege` / `privilege_type` | 可播与会员标记 |
| `trans_param` | 封面、音质、OGG 版本等附加信息 |

### 3.5 详情

| 能力 | 方法 | 路径 | `x-router` | 关键参数 |
|---|---|---|---|---|
| 歌曲详情 | POST | `/v1/audio/audio` | `kmr.service.kugou.com` | body `data: [{hash, audio_id: 0}]` |
| 批量专辑信息 | POST | `/v1/album` | `kmr.service.kugou.com` | `data: [{album_id, album_name, author_name}]` |
| 专辑详情 | POST | `/kmr/v2/albums` | `openapi.kugou.com` | `data: [{album_id}]`、`fields` |
| 专辑歌曲 | POST | `/v1/album_audio/lite` | `openapi.kugou.com` | `album_id`、`page`、`pagesize` |
| 歌手详情 | POST | `/kmr/v3/author` | `openapi.kugou.com` | `author_id` |
| 歌手单曲 | POST | `/kmr/v1/audio_group/author` | `openapi.kugou.com` | `author_id`、`page`、`pagesize`、`sort` |
| 权益查询 | POST | `/v2/get_res_privilege/lite` | `media.store.kugou.com` | `hash`、`album_id`、`qualities` |

注意：

- `kmr.service.kugou.com` 的歌曲详情使用 `http://`，不是 https；
- 专辑/歌手内容走 `openapi.kugou.com` 这个路由目标，不要和开放平台 `open.kugou.com` 混淆；
- 权益查询的社区包装路由是 `/privilege/lite`，上游路径是 `/v2/get_res_privilege/lite`。

### 3.6 取流与音质

主取流接口：

```text
GET https://gateway.kugou.com/v5/url
x-router: trackercdn.kugou.com
```

关键参数：

| 参数 | 说明 |
|---|---|
| `hash` | 歌曲 hash，转小写 |
| `album_id` | 专辑 id，可为 0 |
| `album_audio_id` | 专辑音频 id，可为 0 |
| `quality` | 音质档位 |
| `behavior` | `play` |
| `cmd` | `26` |
| `IsFreePart` | 1 返回试听片段，0 请求完整 |
| `ssa_flag` | `is_fromtrack` |
| `key` | 与歌曲、设备、账号相关的取流 key |

返回中常见字段：

- `url`：主地址；
- `backup_url`：备用地址；
- `ext`：`mp3` / `flac` / `ogg` 等；
- `bitrate`：码率；
- `fileSize`：文件大小；
- 空 `url`：不可播或权限不足，不能当作成功。

【社区】`quality` 支持：

| quality | 含义 | 备注 |
|---|---|---|
| `128` | 128 kbps MP3 | |
| `320` | 320 kbps MP3 | |
| `flac` | FLAC 无损 | |
| `high` | 无损档 | 社区文档有时与 `flac` 混用 |
| `viper_atmos` | 蝰蛇全景声 | 仅部分歌曲；通常需要超级 VIP |
| `viper_clear` | 蝰蛇超清 | 通常需要超级 VIP |
| `viper_tape` | 蝰蛇母带 | 需要转码，社区实现未完全解决 |
| `super` | DSD | 支持曲目很少 |
| `magic_piano` / `magic_acappella` / `magic_subwoofer` / `magic_ancient` / `magic_dj` | 魔法音乐 | 仅部分歌曲；`acappella` 可能返回多音轨 MKV |

新取流接口：

```text
POST https://gateway.kugou.com/v6/priv_url
x-router: tracker.kugou.com
```

它一次返回多个音质，但社区文档明确提示返回音频存在加密，当前无法可靠解码。真实接入应优先 `/v5/url`，不要依赖 `/v6/priv_url`。

社区还保留一条 Auth 版本取流链，入口是 `/song/url/auth`：

```text
GET /v1/user_verify          x-router: trackercdngz.kugou.com
GET /v1/authorization        x-router: trackercdngz.kugou.com
GET /tracker/v5/url          （带 auth / open_time）
```

它先用登录 token 换用户级 `auth`，再按歌曲换 `auth` + `open_time`。
2026-12 用本项目 VIP 扫码 token 实测：`/v1/user_verify` 返回
`35005 token invalid`，`/user/detail` 返回 `20018`，没有取得用户级 `auth`，
后续两步无法进行。该链路在当前登录态下不可用。

### 3.7 歌词

歌词分两步：

1. 搜索歌词条目：

```text
GET https://lyrics.kugou.com/v1/search
params: hash 或 keyword, duration, album_audio_id, man=no, lrctxt=1
```

返回候选歌词的 `id` 与 `accesskey`。

2. 下载歌词：

```text
GET https://lyrics.kugou.com/download
params: ver=1, client=android, id, accesskey, fmt=lrc|krc, charset=utf8
```

返回 `content` 为 Base64：

- `fmt=lrc`：Base64 解码后是普通 LRC；
- `fmt=krc`：Base64 解码后是 KRC 二进制，需按 `contenttype` 判断是否还要解密；
- KRC 是逐字歌词格式，解密属于平台私有逻辑，应留在 `kugou/lyric.rs`，不要放进 `utils/`。

`krcs.kugou.com/search` 是社区实现里另一条歌词搜索入口，参数与 `lyrics.kugou.com/v1/search` 类似。

### 3.8 歌单

公开歌单：

```text
POST /v3/get_list_info
x-router: pubsongs.kugou.com
body: { data: [{ global_collection_id }], userid, token }
```

歌单曲目：

```text
GET /pubsongs/v2/get_other_list_file_nofilt
params: global_collection_id, begin_idx, pagesize, plat=1, type=1, mode=1
```

与网易云不同，酷狗没有「详情只返回 10 首」的限制；分页由 `begin_idx + pagesize` 控制。

用户歌单：

| 能力 | 方法 | 路径 | `x-router` |
|---|---|---|---|
| 我的歌单 | POST | `/v7/get_all_list` | `cloudlist.service.kugou.com` |
| 新建/收藏歌单 | POST | `/cloudlist.service/v5/add_list` | — |
| 删除/取消收藏 | POST | `/v2/delete_list` | `cloudlist.service.kugou.com` |
| 添加歌曲 | POST | `/cloudlist.service/v6/add_song` | — |
| 删除歌曲 | POST | `/v4/delete_songs` | `cloudlist.service.kugou.com` |
| 用户歌单曲目（App 当前版） | POST | `/v4/get_list_all_file_v3` | `cloudlist.service.kugou.com` |
| 我的歌单曲目（新版） | GET | `/playlist/track/all/new` | — |

关键差异：

- 公开歌单用 `global_collection_id`；
- 用户歌单用 `listid`；
- `/v4/get_list_all_file_v3` 使用 `listid`、`userid`、`token`、`page`、
  `pagesize`、`area_code=1`、`allplatform=1`、`show_cover=1`；
- 公开歌单曲目接口返回 `name`（可能是“歌手 - 歌名”）、`timelen`（毫秒）、
  `singerinfo[].name`、`albuminfo.name`、`cover`，与搜索接口字段不同；
- 公开曲目列表可能混入 `shield=1` 且没有 `hash` 的下架占位行。这类行无法
  取流，映射层会跳过；分页必须按上游原始行数推进 `begin_idx`，不能把
  “映射后少于 `pagesize`”当作末页。实测 `147` 标注、`143` 可加载，
  其余 `4` 行为下架占位；从 `offset=118` 继续读取仍能得到末尾 `27` 首，
  且与全量结果衔接；
- `/playlist/track/all/new` 只支持用户创建或收藏的歌单；
- 添加歌曲的 `data` 格式为 `歌曲名|hash|album_id|mixsongid`，最少要歌名和 hash，但部分歌曲必须给全四个字段；
- 云歌单的增删改使用额外的 AES/RSA 封装，属于平台私有逻辑，本文不记录细节。

### 3.9 榜单、推荐、电台、评论、用户

| 能力 | 方法 | 路径 | `x-router` | 关键参数 |
|---|---|---|---|---|
| 榜单列表 | GET | `/ocean/v6/rank/list` | — | `plat=2`、`withsong=1`、`parentid=0` |
| 榜单推荐 | GET | `/mobileservice/api/v5/rank/rec_rank_list` | — | — |
| 榜单信息 | GET | `/ocean/v6/rank/info` | — | `rankid`、`rank_cid`、`album_img`、`zone` |
| 榜单往期 | GET | `/ocean/v6/rank/vol` | — | `rankid`、`rank_cid`、`ranktype=1` |
| 榜单歌曲 | POST | `/openapi/kmr/v2/rank/audio` | — | `rank_id`、`rank_cid`、`page`、`pagesize`、`type=1` |
| 每日推荐 | POST | `/everyday_song_recommend` | `everydayrec.service.kugou.com` | `platform=ios/android` |
| 历史推荐 | POST | `/everyday/api/v1/get_history` | `everydayrec.service.kugou.com` | `mode=list/song`、`history_name`、`date` |
| 风格推荐 | POST | `/everydayrec.service/everyday_style_recommend` | — | `tagids` |
| 私人 FM | POST | `/v1/app_song_list_offset` | `fm.service.kugou.com` | `fmid`、`fmtype`、`offset`、`size` |
| FM 分类 | POST | `/v1/class_fm_song` | `fm.service.kugou.com` | `platform=android` |
| FM 推荐 | POST | `/v1/rcmd_list` | `fm.service.kugou.com` | `area_code=1` |
| FM 图片 | POST | `/v1/fm_info` | `fm.service.kugou.com` | `fmid` |
| 歌曲评论 | POST | `/mcomment/v1/cmtlist` | — | `mixsongid`、`p`、`pagesize` |
| 评论分类 | POST | `/mcomment/v1/cmt_classify_list` | — | `mixsongid`、`type_id`、`sort` |
| 评论热词 | POST | `/mcomment/v1/get_hot_word` | — | `mixsongid`、`hot_word` |
| 评论数 | GET | `/index.php` | `sum.comment.service.kugou.com` | `hash` 或 `special_id` |
| 用户详情 | POST | `/v3/get_my_info` | `usercenter.kugou.com` | `userid`、`p` |
| 用户会员 | GET | `https://kugouvip.kugou.com/v1/get_union_vip` | — | `busi_type=concept` |
| 听歌排行 | POST | `/playhistory/v1/get_songs` | — | `userid`、`token` |
| 继续播放 | POST | `/playque/devque/v1/get_latest_songs` | — | `userid`、`token`、`sources` |

评论的关键点：

- 酷狗歌曲评论用 `mixsongid`，不是 `hash`；
- 专辑评论用 `childrenid`，歌单评论有独立评论池；
- 评论读取不需要登录，发送评论需要登录，且可能触发手机号验证或内容审核。

### 3.10 登录

二维码登录三步：

| 步骤 | 方法 | 路径 | 关键参数 |
|---|---|---|---|
| 取 key | GET | `https://login-user.kugou.com/v2/qrcode` | `appid`、`type=1`、`plat=4`、`qrcode_txt` |
| 生成二维码 | — | `https://h5.kugou.com/apps/loginQRCode/html/index.html?qrcode=<key>` | 本地渲染或转 base64 |
| 轮询状态 | GET | `https://login-user.kugou.com/v2/get_userinfo_qrcode` | `plat=4`、`appid`、`srcappid`、`qrcode` |

状态：

| 状态 | 含义 |
|---|---|
| `0` | 二维码过期 |
| `1` | 等待扫码 |
| `2` | 待确认 |
| `4` | 授权成功，返回 `token` 与 `userid` |

其他登录方式：

- 手机验证码：`/v7/login_by_verifycode`；
- 刷新登录：`/v5/login_by_token`；
- 微信开放登录：`/login/openplat`；
- QQ 授权登录：`/login/qq`；
- 微信扫码、QQ 扫码各有独立的 create/check 流程。

刷新登录、手机登录的请求体有平台私有加密；本文不记录密钥与算法。

当前仓库已实现 App 二维码、手机验证码、微信扫码、`kugou-token.json` 会话导入与
`music refresh kugou` token 刷新，以及删除本地会话的登出入口
`music logout kugou`（`music login kugou --clear-session` 仍作为兼容别名）；
后者不调用服务端吊销，
只清除本机凭据。微信扫码需要外部注入 `KUGOU_WX_APPID` / `KUGOU_WX_SECRET`；
QQ 授权仍标记为 `Planned`。

### 3.11 概念版（lite / youth）

#### 产品定位

| 事实 | 内容 | 标记 |
|---|---|---|
| 包名 / 版本 | `com.kugou.android.lite`；应用宝 2026-11-24 的版本为 `5.3.3` | 【官方】 |
| 官方定位 | 腾讯音乐旗下「免费听歌产品」；天天签到领会员；强调玻璃拟态 UI 与一起听/打卡/自习室/众乐房 | 【官方】 |
| 免费听的含义 | 官方宣传「免费 VIP 听歌」；社区协议显示免费听主要覆盖 128k 标准音质，320/无损仍要概念版 VIP | 【官方】【社区】 |
| 早期第三方描述 | 无广告、拟物/拟态 UI、频道与众乐，账号数据与标准版共用；界面细节已过时 | 【第三方】 |
| 与标准版关系 | 独立客户端，不是换皮；同一酷狗账号可登录两版，但 appid、clientver、token 与部分云接口按客户端隔离 | 【社区】 |

概念版不是「标准版加一个皮肤」。它的发现页、AI 免费听、听歌排行、听歌历史
云同步和会员结构都有独立的 `youth` / `concepts` 端点族；免费听也只是标准
音质层面的免费，不是所有音质和会员权益都免费。

#### 客户端身份

| 参数 | 标准版 | 概念版 | 说明 |
|---|---|---|---|
| appid | `1005` | `3116` | 二维码 key 仍用登录 appid `1001`；轮询用平台 appid |
| clientver | `20489` | `11440` | 概念版发现页/AI 抓包版本（versionCode `11621`）用 `11621` |
| 搜索 clientver | 默认 | `201` | 概念版搜索单独覆盖 |
| 取流 `page_id` | `151369488` | `967177915` | `/v5/url` |
| 取流 `pid` | `2` | `411` | |
| 取流 `ppage_id` | `463467626,350369493,788954147` | `356753938,823673182,967485191` | |
| 取流 clientver | `11430` | `11430` | Auth 链的 `song_auth` / `tracker/v5/url` 用 `11561` |

这些是客户端协议常量，不是密钥。签名盐、AES/RSA 私钥材料、设备指纹生成
方式不在本文记录，也不应写进代码或测试。

#### 登录与会话

二维码登录与标准版共用同一套三步流程，但有两处关键差异：

1. `/v2/qrcode` 生成 key 时仍用登录 `appid=1001`、`type=1`、`plat=4`；
   二维码内容为 `https://h5.kugou.com/apps/loginQRCode/html/index.html?qrcode=<key>`。
2. `/v2/get_userinfo_qrcode` 轮询必须用平台 appid：标准版 `1005`，概念版
   `3116`；`srcappid=2919`。用 `1001` 轮询会拿到无法读取云歌单的 token。

概念版的 token 刷新 `/v5/login_by_token` 与标准版也不是同一套请求体：

- `p3` 加密 `clienttime + token`；
- 概念版额外带 `t1`、`t2`、`dev`；`t1`/`t2` 是设备与时间信息的 AES 密文，
  `dev` 是设备标识；
- `t1`、`t2`、`p3` 使用概念版自己的 AES 材料，不能用标准版材料替代；
- 这些材料只从配置或环境注入，不落盘明文、不进日志、不进测试。

同一账号的收藏、歌单等资产属于同一酷狗账号，但 token 按客户端签发。
不要把一个版本拿到的 token 直接用于另一个版本的云接口；概念版接口应使用
概念版 appid 登录/刷新得到的会话。

**会员是否共用**：账号数据互通，但 VIP 权益不互通。标准版 VIP 记在主站
`main_vip`，概念版 VIP 记在 `busi_vip[]`（`busi_type=concept`，`product_type`
为 `svip` / `tvip` / `wvip`）。普通/豪华标准版 VIP 不会自动转成概念版 VIP；
概念版签到或活动领到的 VIP 也不等于标准版 VIP。只有套餐或活动明确同时赠送
两端时，账号才会同时拥有两种权益。主站超级 VIP 在概念版的部分音质判断中会
按 `vip_type=6` 识别（例如蝰蛇三档），但这是跨端识别，不等于普通标准版 VIP
通用，也不等于自动获得概念版 VIP 的全部权益。注意概念版的 `product_type=svip`
是「概念版主会员」，与主站 `vip_type=6` 的「超级 VIP」不是同一个概念；
`tvip` 是随概念版 `svip` 附赠的副会员，也不是标准版 VIP。

| 会员 | 归属与字段 | 主要权益 | 在概念版中的表现 |
|---|---|---|---|
| 豪华 VIP | 主站 `main_vip`；常见 `user_type=13`（普通/豪华档），年费另看 `user_y_type` | 标准版付费会员权益，通常覆盖高品质/无损，具体以主站会员页为准 | 不自动等于概念版 VIP；概念版 320/无损仍看 `busi_vip` 的 concept 记录 |
| 超级 VIP | 主站 `main_vip` 高档；`vip_type=6`，`su_vip_list[]` 为有效段 | 蝰蛇母带/超清/全景声等 `suvip` 档 | 概念版会按 `vip_type=6` 识别这部分；不等于自动拥有概念版 VIP 的全部权益 |
| 概念版 VIP | 概念版 `busi_vip`，`busi_type=concept`，`product_type=svip` | 概念版 320/无损；128 免费听另算 | 不能解锁蝰蛇三档；也不等于标准版 VIP |

`tvip` 是概念版 `svip` 附赠的副会员，`wvip` 是随心畅听包；两者都不是标准版
豪华/超级 VIP。`product_type=svip` 里的 `svip` 是概念版主会员，不要和主站
`vip_type=6` 的超级 VIP 混用。

#### 免费听与会员

权益接口按「音质」返回 `relate_goods`，每个音质一条记录：

| 字段 | 含义 |
|---|---|
| `level` | `1`/`2`=128（OGG/MP3）、`4`=320、`5`=FLAC、`6`=Hi-Res、`7`=DSD；蝰蛇等特殊档位为 `0` |
| `privilege` | `0` 免费；非 `0` 表示需要会员/付费（付费曲常见 `10`） |
| `status` | `1` 可播，`0` 不可播 |
| `pay_type` | 付费类型；`3` 常见于付费曲 |
| `fail_process` | 上游失败原因码 |

概念版的免费听规则：

| 档位 | 匿名 / 非会员 | 概念版 VIP | 超级 VIP |
|---|---|---|---|
| 128k 标准音质 | 付费/会员曲也可取 128k「免费听」 | 可 | 可 |
| 320k 高品质 | 免费歌曲可；付费/会员曲不可 | 可 | 可 |
| FLAC / Hi-Res | 免费歌曲可；付费/会员曲不可 | 可 | 可 |
| `viper_tape` / `viper_clear` / `viper_atmos` | 不可 | 不可 | 可 |
| DSD / `super` | 视资源与账号权益 | 视资源与账号权益 | 视资源与账号权益 |

注意：

- 「免费听」拿到的是 128k 标准音质，不能据此推断 320/无损也可播；
- 概念版 128k/320k 的实际播放资源常是 OGG，hash 在
  `trans_param.ogg_128_hash` / `ogg_320_hash`，请求带 `need_ogg=1`；
- 实际音质以响应 `ext` / `bitrate` 为准，不能把请求档位直接写回结果；
- 概念版 VIP、标准版 VIP、电视 VIP 与超级 VIP 不是同一权益集合；
- 官方「签到领会员」是产品运营权益，不等于可以绕过付费或设备验证。

#### 概念版端点族

| 能力 | 方法 | 端点 | `x-router` / 域名 | 备注 |
|---|---|---|---|---|
| 权益查询 | POST | `/v2/get_res_privilege/lite` | `media.store.kugou.com` | 返回每个音质的 `relate_goods` |
| 普通取流 | GET | `/v5/url` | `trackercdn.kugou.com` | 概念版 `page_id=967177915`、`pid=411` |
| 取 Auth | GET | `/v1/user_verify` | `trackercdngz.kugou.com` | 登录后取用户级 `auth` |
| 音乐授权 | GET | `/v1/authorization` | `trackercdngz.kugou.com` | 用 `auth` 换 `auth`/`open_time` |
| Auth 取流 | GET | `/tracker/v5/url` | `gateway.kugou.com` | 带 `need_ogg=1`，用于免费听/AI 曲目 |
| 发现页批量卡片 | POST | `/card/v1/pxy/youth_recommend`、`/card/v1/pxy/listen` | `gateway.kugou.com` | 首次最多 3 张，后续按 `listen` 补拉 |
| 发现页单卡片 | POST/GET | `/youth/v1/song/single_card_recommend` 等 | `gateway.kugou.com` | 卡片 `3001`–`3107` |
| AI 免费听 | GET/POST | `/concepts/v1/ai/recommend_song`、`/concepts/v1/ai/free_tab_config` | `gateway.kugou.com` | 游客可调用；列表不含播放地址 |
| AI 免费听场景 | POST | `/concepts/v1/scene/concept_scene_song` | `gateway.kugou.com` | 场景标识用数字 `tagid` |
| AI 免费听 Radio | POST | `/persnfm.service/v2/personal_recommend` | `gateway.kugou.com` | 红心/小众 Radio，复用私人 FM |
| 听歌排行 | POST | `https://listenservice.kugou.com/v3/get_list` | — | 需要登录；周榜 `list_type=0`、总榜 `1`；`body.p` 为 RSA 密文 |
| 听歌总数 | POST | `https://listenservice.kugou.com/v3/get_listen_total` | — | 需要登录；返回总次数与三张封面 |
| 听歌历史云同步 | GET/POST | `/playhistory/youth/v1/get_songs`、`/upload_songs` | `gateway.kugou.com` | 需要登录；与旧 `/playhistory/v1/get_songs` 不同 |
| 概念版会员 | GET | `https://kugouvip.kugou.com/v1/get_union_vip` | — | `busi_type=concept` |
| 批量会员结构 | POST | `/kugouvip/v1/batch_union_vipinfo` | `gateway.kugou.com` | 含 `svip_level` / `svip_score` |
| 首页刷歌 | POST | `/homediscoverrec/v1/client/home_discover_rec` | `gateway.kugou.com` | 该路由使用 `clientver=20809`；低于版本阈值会静默返回空列表，必须覆盖概念版 `11440` |

发现页卡片 ID 中，`3001`/`3004`/`3005`/`3006`/`3007`/`3014`/`3032` 是通用
推荐卡；`3101` 概念 er 新推、`3102` 标签推荐、`3103` 曲风盲盒、`3104` 频道
推荐、`3105` 长音频、`3106` 概念实验室、`3107` AI 免费听是概念版专属。
`3104` 需要登录态，匿名会返回 `error_code=51002`。

#### 本仓库现状

`Edition::Lite` 已经完成身份层切换，但还不是完整的概念版支持：

| 能力 | 状态 | 位置 |
|---|---|---|
| `KUGOU_EDITION=lite` / `concept` / `youth` | **已接入** | `live/config.rs` |
| 概念版 appid / clientver / page_id / pid / ppage_id | **已接入** | `live/config.rs` |
| 概念版搜索 `clientver=201` | **已接入** | `live/config.rs` |
| 二维码轮询使用平台 appid `3116` | **已接入** | `live/login.rs` |
| 128k 付费曲按免费听判为可播 | **部分接入**；仅 `status=1` 的 128k 付费条目；`status=0` 仍判需账号 | `live/map.rs` |
| `39901` 会员/付费拦截 | **已映射** | `live/client.rs` |
| 概念版独立签名盐 / `youth`/`concepts` 签名上下文 | **未建模**；仍用单一 `KUGOU_SIGN_SALT` 网关材料 | `live/config.rs`、`live/client.rs` |
| 概念版 token 刷新 `t1`/`t2`/`dev` | **未接**；刷新体仍发送 `t1=0`、`t2=0`，且不带 `dev` | `live/login.rs` |
| 概念版 OGG 资源与 Auth 取流链 | **未接**；仍走普通 `/v5/url` | `live/load.rs` |
| 超级 VIP / 蝰蛇档位细分 | **未建模**；只按统一 VIP 字段处理 | `live/config.rs`、`live/map.rs` |
| 发现页卡片 / AI 免费听 / 场景 Radio | **未接** | — |
| 概念版听歌排行 / 历史云同步 | **未接**；仍用标准版历史接口 | `live/user.rs` |
| 概念版专属 fixture | **未接**；现有测试以标准版为主 | `live/tests.rs` |

因此当前只能用 `KUGOU_EDITION=lite` 验证「概念版身份、公开接口、二维码登录
以及部分 128k 免费听判断」这一层；不能宣称概念版 VIP 取流、AI 免费听或
概念版云同步已经打通。真实签名网关是否返回概念版数据也尚未单独复测，公开
接口回退可能掩盖签名失败。

若继续实现，建议顺序是：

1. 概念版登录态与会话隔离（`t1`/`t2`/`dev`、独立 AES 材料）；
2. OGG 资源选择与 `/v1/authorization` → `/tracker/v5/url` Auth 链；
3. 超级 VIP / 蝰蛇档位与 128k 免费听的准确可播性；
4. 发现页卡片、AI 免费听、概念版排行/历史；
5. 用固定响应 fixture 覆盖以上分支，再做真实账号复测。

合规边界不变：只使用用户自己的账号，不绕过 SSA、设备验证或付费；不把
免费听解释成破解会员；签名材料只从环境变量或系统钥匙串读取。

---

## 四、与统一模型的映射

### 4.1 `Track` 字段

| 统一字段 | 酷狗来源 | 备注 |
|---|---|---|
| `source` | 固定 `PlatformId::Kugou` | |
| `source_id` | `hash` / `FileHash`，转小写 | 32 位，不是数字 id |
| `title` | `songname` / `FileName` / `audio_name` | |
| `artists` | `singername` / `author_name` / `authors` | 多歌手要拆分 |
| `album` | `album_name` | |
| `duration_secs` | `duration` / `timelen` | 注意秒与毫秒 |
| `cover_url` | `sizable_cover` / `album_img` | `{size}` 替换为 400 |

### 4.2 统一模型缺的字段

酷狗真实接入至少还需要：

| 字段 | 用途 | 当前 `Track` 是否有 |
|---|---|---|
| `album_id` | 取流、加歌单、专辑页 | 否 |
| `album_audio_id` | 官方 SDK 播放、取流、加歌单 | 否 |
| `mixsongid` | 评论、加歌单、部分详情 | 否 |
| `privilege` / `privilege_type` | 可播性判断 | 否 |
| `trans_param` | 封面、OGG 版本、音质信息 | 否 |

这会影响：

- 换源后想把歌曲写回酷狗歌单：没有 `album_id` / `mixsongid` 就无法可靠调用 `/cloudlist.service/v6/add_song`；
- 高音质取流：没有 `album_audio_id` 只能传 0，部分歌曲会降级或失败；
- 评论：没有 `mixsongid` 无法查询评论。

可选方案：

1. 在 `Track` 增加 `source_extra: Option<...>`，只存平台私有字段；
2. 在 `music-adapter` 内维护 `hash -> KugouMeta` 的会话缓存，上层仍只依赖 `Platform` trait；
3. 对需要写回的能力，先调用一次详情接口补齐字段，再执行写操作。

方案 2 不污染统一模型，但需要缓存生命周期与失效策略；方案 1 更直接，但会让 `Track` 变成平台字段的容器。无论选哪种，都不应把酷狗字段塞进 `title` / `album` 字符串里。

---

## 五、本仓库的落地边界

### 5.1 当前实现分层

【仓库】`crates/music-adapter/src/kugou/` 现在只保留 live 实现：

- 默认走公开移动端接口：搜索、歌曲信息、免费曲取流与歌词正文；
- 同时配置两段网关签名材料时，`KugouLivePlatform` 自动切换到
  `gateway.kugou.com` + `x-router`，使用权益探测与签名取流；
- 平台默认注册，CLI/TUI 无需额外开关；
- `live/` 已覆盖 App 扫码、手机验证码、微信扫码登录、token 刷新、歌单读写、
  详情、MV、评论、相似歌曲、榜单、推荐、电台/长音频、搜索建议与账号扩展；
- 顶层 `detail` / `recommend` / `comment` / `rank` / `suggest` / `radio` /
  `mv` / `lyric` / `playlist` / `user` 仍是只有文档注释和 TODO 的规划骨架，
  实际能力全部由 `live/` 内同名模块实现。

公开接口与社区网关都不是官方 SDK。

### 5.2 调研发现的代码偏差与处理

| 位置 | 调研时写法 | 社区事实 | 当前状态 |
|---|---|---|---|
| `load.rs` 的 `ENDPOINT_PRIVILEGE` | `/v1/privilege/lite` | 上游是 `/v2/get_res_privilege/lite`，`x-router: media.store.kugou.com`；社区包装路由才是 `/privilege/lite` | **已修正**为上游路径与路由 |
| `load.rs` 的 `quality_param` | `Flac24Bit -> flac24bit` | 当前社区 `/v5/url` 文档没有 `flac24bit`，无损档用 `flac` 或 `high` | **已修正**为 `flac` |
| `load.rs` 的 `quality_param` | `HiRes -> viper_atmos` | `viper_atmos` 是蝰蛇全景声，通常需要超级 VIP | **已修正**为 `high`；新增独立 `ViperAtmos` / `ViperClear` / `ViperTape` / `Dsd` 档位后，只有用户显式选择才映射到 `viper_*` / `super` |
| `load.rs` 的 `build_url_params` | 只有 `hash`、`quality`、`behavior`、`cmd` | 社区还传 `album_id`、`album_audio_id`、`ssa_flag`、`version`、`page_id`、`pid`、`pidversion`、`IsFreePart` | **已补齐**；`key` 由 live 客户端按当前配置生成 |
| `search.rs` 的 `build_params` | 带 `type` 查询参数 | 上游用路径区分类型 | **已移除** `type`，按端点区分 |
| `search.rs` 的 `build_params` | 缺 `iscorrection`、`privilegefilter`、`area_code`、`dopicfull` | 社区单曲搜索默认带这些 | **已补齐**；专辑与其余分类也按社区参数补齐 |
| `search.rs` 的歌词分类 | `/v1/search/lyric` | 这是「搜歌词条目」；取歌词正文走 `lyrics.kugou.com/v1/search` + `/download` | 保持为条目搜索；`Platform::lyric` 已接入公开歌词搜索 + KRC/LRC 下载 |
| 统一 `Track` | 只有 `source_id` | 酷狗还需要 `album_id`、`album_audio_id`、`mixsongid` | **部分解决**；`SongMeta` 返回隐式 id，写歌单前会即时查详情补齐；`Track` 本身仍不持久化平台私有字段 |

### 5.3 真实接入路径与当前进度

真实接入按以下顺序推进；第 1、2、3 步的主体能力均已接入：

1. **只读**：搜索、歌词正文、歌单读取、详情、MV、评论、相似歌曲、榜单、
   推荐、搜索建议、电台/长音频均已接入；
2. **探测与取流**：已接入 `/v2/get_res_privilege/lite` + `/v5/url`，
   并按空 URL、SSA、试听片段做显式判断；
3. **账号能力**：App 扫码、手机验证码、微信扫码登录、我的歌单与账号概要已接入；
   用户资料、听歌历史、云盘、关注/粉丝与全部歌单写操作已接入；歌单迁移尚未做；
4. 签名、设备指纹、SSA、KRC 解密全部留在 `kugou/` 目录；
5. 直链缓存必须带 TTL，且不持久化；
6. 凭据不进日志、不进错误信息、不进 CLI 输出。

真实接入无法使用官方 SDK：

- 官方 SDK 是 Android/iOS 原生库，Rust CLI 无法调用；
- 官方没有服务端取流 API；
- 官方 H5 ticket 只给酷狗自己的 `kgPlayerV2` 使用；
- 官方明确禁止获取音频链接、缓存、拦截请求。

### 5.4 已完成与后续

已完成：

1. 修正 `ENDPOINT_PRIVILEGE`、路由头与取流参数；
2. 实现搜索 6 类、权益探测、取流与试听片段判断；
3. 明确 `Flac24Bit -> flac`、`HiRes -> high`；
4. 补齐 `152` / `20006` / `20028` / `20030` / 空 URL / SSA 的显式错误分支；
5. 补入真实大写字段 `AuthorId` / `AuthorName` / `MvID` / `MvName` / `Duration` /
   `SingerName`，修正歌手、MV、时长、专辑歌手/封面与歌词歌手映射；
6. 取流按响应 `ext` / `bitrate` 回传实际音质；`freeTrail` 作为标志位，缺省试听 30 秒；
7. 酷狗已默认注册；`--kugou-live` / `KUGOU_LIVE=1` 仅作兼容开关；
8. 扫码登录已接入 `live/login.rs`：`/v2/qrcode` + `/v2/get_userinfo_qrcode`，
   CLI `music login kugou`，TUI 按 `l` 后选酷狗；会话写入用户配置目录（0600）。
9. 歌单读取已接入 `live/playlist.rs`：公开歌单详情/曲目、我的歌单、
   用户歌单曲目；公开曲目的 `name` / `albuminfo.name` / `cover` / `timelen`
   已映射，歌名会拆掉与歌手匹配的前缀。
10. 账号概要已接入 `live/user.rs`：本地会话提供昵称/userid，会员接口在线
    刷新；`20017` / `20018` 不再让账号页失败，会员状态标记为未知。歌单数来自
    “我的歌单”，其中「我喜欢」的曲目数用作收藏歌曲数。会员解析以顶层
    `is_vip` / `vip_type` / `user_type` 为准，已过期的 `busi_vip[]` 不会覆盖
    当前主会员状态。
11. 设备注册已接入 `live/register.rs`：调用
    `/risk/v3/r_register_dev`，AES 加密设备信息、RSA 加密 `aes`/`uid`/`token`，
    解密响应后把 `dfid` 合并写回会话；CLI 入口为
    `music kugou-device register` / `status`。注册成功不会伪造 SSA 结果。
12. 详情已接入 `live/detail.rs`：歌曲、专辑与歌手详情，专辑曲目、歌手热门歌曲
    与专辑；返回 `SongMeta` 供评论/相似歌曲/歌单写入复用。
13. MV 已接入 `live/mv.rs`：详情、清晰度列表与播放直链；能力表的
    `mv_detail` 已打开，TUI 可以进入 MV 详情。
14. 评论、相似歌曲与官方榜单已接入；榜单统一映射为 `rank:<id>` 歌单，
    避免与用户歌单 id 冲突。
15. 歌单广场与全部写操作已接入 `live/playlist_write.rs`：新建、改名、描述、
    标签、加歌、删歌、删除、收藏/取消收藏。
16. 推荐与搜索辅助已接入：每日推荐、私人 FM、推荐歌单、场景音乐、搜索建议、
    热搜与默认搜索词。场景音乐从 `/scene/v1/scene/list` 自动解析
    `module_id` / `tag_id`；搜索建议读 `RecordDatas[].HintInfo`，默认搜索词
    读 `data.fallback`（当前账号上游返回 `null`）。
17. 电台/长音频与账号扩展已接入：FM 电台、长音频专辑/曲目、用户资料、
    听歌历史、云盘、关注歌手与粉丝。FM 列表在 `data.class_list[].fmlist[]`，
    FM 曲目在 `data[].songs[]`，长音频列表在 `data.data_list[]`，长音频曲目
    请求带 `kg-tid: 78`。
18. 登录扩展已接入：手机验证码、微信扫码、token 刷新；KRC 逐字歌词优先下载，
    解码或解析失败时回退 LRC。
19. 音质枚举已扩展为 `ViperAtmos` / `ViperClear` / `ViperTape` / `Dsd`，
    酷狗映射到 `viper_atmos` / `viper_clear` / `viper_tape` / `super`。
20. 公开/用户歌单分页改为按上游原始行数推进，`shield` 占位行不再导致提前
    终止，官方榜单曲目同样按原始行数判断末页；歌单广场 `--cat` 增加网易云
    风格分类别名（`华语` → `categoryid=84`，另含流行、古风、民谣、摇滚、
    电子、说唱、轻音乐、粤语、日语、韩语等）。

后续：

1. 设备注册已实测成功刷新 `dfid`，但真实取流仍被 SSA 拦截；需要在不绕过
   SSA 的前提下等待可用的官方验证流程；
2. 本轮新增详情/评论/榜单/推荐/电台/账号扩展/歌单写操作只用 wiremock 固定
   响应验证契约；2026-12-06 已对其中的详情、MV、评论、相似歌曲、榜单、
   歌单广场、每日推荐、私人 FM、场景音乐、电台/长音频、搜索建议/热搜、
   听歌历史/关注歌手做了真实联网复测。歌单写操作仍未对真实账号执行；
3. 微信、手机验证码与 token 刷新依赖外部凭据；缺少时只能报配置错误，
   不内置真实材料；
4. QQ 与网易云的对应扩展不在酷狗本轮范围；
5. 根 `README.md`、`docs/API.md`、`docs/STRUCTURE.md` 的入口需由文档收尾
   同步；本轮只更新本文件与酷狗 README，避免覆盖并行改动。

### 5.5 live 实现状态

【仓库】2026-12-06 的 live 接入范围（含新增离线 fixture 验证）：

| 能力 | 状态 | 端点 | `x-router` |
|---|---|---|---|
| 搜索单曲/专辑/歌手/歌单/MV | **默认实测可用** | `/api/v3/search/{song,album,singer,special,mv}` | `mobileservice.kugou.com` |
| 歌词搜索 / 正文 | **默认实测可用** | `/search` + `/download` | `lyrics.kugou.com` |
| 免费曲探测 / 取流 | **默认实测可用** | `/app/i/getSongInfo.php` | `m.kugou.com` |
| 权益 / 可播性（签名模式） | **接口已接入；匿名随机设备可能触发 SSA** | `/v2/get_res_privilege/lite` | `media.store.kugou.com` |
| 取流 / 音质（签名模式） | **实现完成；匿名随机设备可能触发 SSA** | `/v5/url` | `trackercdn.kugou.com` |
| 扫码登录 | **实测通过**；登录签名材料可存 macOS Keychain | `/v2/qrcode` + `/v2/get_userinfo_qrcode` | `login-user.kugou.com` |
| 设备注册 | **实测通过**；刷新 `dfid` 并写回会话，但不等于 SSA 通过 | `/risk/v3/r_register_dev` | `userservice.kugou.com` |
| 公开歌单详情 / 曲目 | **实测可用**；匿名只读 | `/v3/get_list_info`、`/pubsongs/v2/get_other_list_file_nofilt` | `pubsongs.kugou.com` |
| 我的歌单 / 用户歌单曲目 | **实测可用**（2026-12-05 扫码登录后）；需要有效登录态 | `/v7/get_all_list`、`/v4/get_list_all_file_v3` | `cloudlist.service.kugou.com` |
| 账号概要 / 会员 | **接口已接入**；顶层 `is_vip=1` / `user_type=13` / `vip_type=6` 已实测识别为 VIP | `https://kugouvip.kugou.com/v1/get_union_vip` | — |
| 歌曲 / 专辑 / 歌手详情 | **实测可用**（2026-12-06）；专辑 11 首、歌手 1892 首/49 专辑/2846 MV、热门歌曲与专辑正常 | `/v1/audio/audio`、`/kmr/v2/albums`、`/kmr/v1/album_audio/lite`、`/kmr/v3/author`、`/kmr/v1/audio_group/author`、`/kmr/v1/author/albums` | `kmr.service.kugou.com`、`openapi.kugou.com` |
| MV 详情 / 播放 | **实测可用**；240/480/720/1080 清晰度，720p 直链正常 | `/v1/video`、`/v2/interface/index` | `kmr.service.kugou.com`、`trackermv.kugou.com` |
| 评论 / 相似歌曲 | **实测可用**；评论使用真实 `MixSongID`，相似歌曲过滤原曲 | `/mcomment/v1/cmtlist`、`/v3/album_audio/related` | — / `openapi.kugou.com` |
| 歌单广场 / 官方榜单 | **实测可用**；支持 `华语` 等分类别名，榜单映射为 `rank:` 歌单 | `/v2/special_recommend`、`/ocean/v6/rank/*` | `specialrec.service.kugou.com`、`openapi.kugou.com` |
| 每日推荐 / 私人 FM / 场景音乐 | **实测可用**；需要登录态；FM 曲目在 `data[].rcmdlist[]`，场景自动解析模块/标签 | `/everyday_song_recommend`、`/v1/rcmd_list`、`/scene/v1/scene/list`、`/scene/v1/scene/audio_list` | `everydayrec.service.kugou.com`、`fm.service.kugou.com` |
| 搜索建议 / 热搜 / 默认词 | **实测可用**；建议读 `RecordDatas[].HintInfo`，默认词当前账号上游返回 `null` | `/v2/getSearchTip`、`/api/v3/search/hot_tab`、`/searchnofocus/v1/search_no_focus_word` | `searchtip.kugou.com`、`msearch.kugou.com` |
| 电台 / 长音频 | **实测可用**；FM 列表在 `data.class_list[].fmlist[]`，长音频列表在 `data.data_list[]`，长音频曲目带 `kg-tid: 78` | `/v1/class_fm_song`、`/v1/app_song_list_offset`、`/longaudio/v1/album/list`、`/longaudio/v2/album_audios` | `fm.service.kugou.com`、`openapi.kugou.com` |
| 用户资料 / 历史 / 云盘 / 关注 / 粉丝 | **实测可用**；历史歌曲在 `data.songs[].info`，关注歌手数已补齐；云盘接口可解密，当前账号为空 | `/v3/get_my_info`、`/playhistory/v1/get_songs`、`/v1/get_list`、`/v4/follow_list`、`/v2/fans_list` | `usercenter.kugou.com`、`mcloudservice.kugou.com`、`relationuser.kugou.com` |
| 歌单写入与收藏 | **已接入**；需要登录态与网关签名材料 | `/cloudlist.service/v5/add_list`、`/v6/add_song`、`/v4/delete_songs`、`/v2/delete_list`、`/v1/modify_list` | `cloudlist.service.kugou.com` |
| 手机验证码 / 微信登录 / token 刷新 | **已接入**；材料只从外部注入 | `/v7/send_mobile_code`、`/v7/login_by_verifycode`、`/v5/login_by_token`、微信 OAuth | `login-user.kugou.com` 等 |
| KRC 逐字歌词 | **已接入**；解码失败回退 LRC | `/search` + `/download` | `lyrics.kugou.com` |
| 蝰蛇 / DSD 音质 | **档位已映射**；实际可播取决于账号权益 | `/v5/url` | `trackercdn.kugou.com` |

2026-12-06 真实联网复测（已登录 VIP 账号，未执行任何歌单写操作）：

- `album 叶惠美` 返回 11 首曲目与发行信息，`artist 周杰伦` 返回
  1892 首歌曲、49 张专辑、2846 个 MV；歌曲/专辑/歌手详情字段正常。
- `mv 晴天` 返回 240/480/720/1080 清晰度，720p 直链可取。
- `song 晴天 --comments 2 --similar 2` 均返回真实结果；评论目标使用真实
  `MixSongID`，相似歌曲已过滤原曲。
- `playlist square` 返回 20 条真实歌单；`playlist toplist` 返回官方榜单，
  TOP500 曲目数为 500，详情可加载 30 首。
- `recommend daily`、`recommend fm`、`recommend scene 1` 均返回真实曲目；
  私人 FM 的 `歌手 - 歌名` 前缀已拆分，时长与封面正常。
- `radio list` 返回 FM 分类（散步/安静/民谣等）；`radio tracks 344` 返回
  真实歌曲；`radio long-audio` 返回有声书专辑，`longaudio:<id>` 可加载章节。
- `suggest 晴天` 返回 10 条建议；`suggest --default` 接口正常但当前账号
  上游 `data.fallback` 为 `null`。热搜已可用。
- `account kugou --history 3 --follows 3` 返回真实听歌历史与 6 位关注歌手；
  关注歌手数不再显示未知。云盘接口可正常解密，当前账号为空；粉丝为 0。
- 歌单写操作（新建、改名、描述、标签、加歌、删歌、删除、收藏/取消收藏）
  只做离线 fixture 与参数校验，未改动真实账号。

复测结果：公开接口六类搜索均返回真实结果，歌词搜索与 base64 LRC 下载正常；
免费曲 `getSongInfo.php` 返回可读直链，付费曲返回空 URL 且映射为需账号。
公开歌单搜索、详情和曲目均返回真实结果；公开曲目的标题、歌手、专辑、时长
和封面字段已按真实响应映射。扫码登录后 `playlist mine` 返回真实歌单，
`account kugou` 返回昵称、userid、歌单数与我喜欢的曲目数。扫码 token 被上游
判定失效时返回 `20017`，映射为 `Unauthorized`，没有绕过验证或伪造结果；
账号页仍会展示本地昵称/userid，并把会员状态标为未知。
扫码轮询的 `appid` 必须与 token 所属平台一致（标准版 `1005`、概念版 `3116`）；
用二维码 key 的登录 `appid=1001` 轮询会得到无法读取云歌单的 token，表现为 `20017`。
签名模式下的权益探测与取流仍可能被 SSA 拦截，代码按 `RiskControl` 显式报错，
未尝试绕过设备验证。
公开歌单 `collection_3_520032980_9_0` 复测：详情标注 147 首，全量读取
143 首（4 行下架占位），`--offset 118` 继续读取 27 首；修复前全量只有
118 首，原因是短页被误判为末页。`playlist square --cat 华语` 也返回真实
歌单。
VIP 账号实测：会员接口返回 VIP，设备注册也成功刷新 `dfid`；但
`/v2/get_res_privilege/lite` 仍按资源返回 `status=0` / `privilege=10` /
`pay_type=3`，`/v5/url` 返回空。社区参考实现用同一 token 返回
`status=2` / `errcode=20028`「本次请求需要验证」。因此剩余阻塞是设备/SSA
二次验证，不是会员状态、设备注册或权益字段的优先级；注册只刷新 `dfid`，
不能替代 SSA。
社区实现处理 20028 的路径有两条：一是模拟浏览器交互生成风控凭证，二是
完成人工验证码。前者属于绕过行为检测，与本仓库合规红线冲突，且本地用
真实 token 复测同样未通过；后者无法在无人值守的 CLI 中自动完成。因此
本项目只做到「注册设备 + 如实报错 + 公开接口回退」，不接入社区的风控
凭证生成逻辑。
随后又核对 v1.6.3 的三条取流路径：`/v5/url` 需要 `dfid` 且仍被 SSA 拦截；
`/v6/priv_url` 返回加密音频，仓库文档明确写无法解码；Auth 链
`/v1/user_verify` → `/v1/authorization` → `/tracker/v5/url` 用本项目 VIP
token 实测在第一步返回 `35005`，未能取得用户级 `auth`。因此没有发现
不绕过 SSA 且能稳定播放 VIP 曲目的路径。

行为约定：

- 酷狗默认注册；公开接口不要求签名材料，签名材料齐全时才走社区网关；
- 三项签名材料（登录/网关/取流 key）默认按环境变量 → macOS Keychain
  解析；普通搜索/播放不联网补材料，缺材料时使用公开接口；
- `music login kugou` 缺登录材料时会自动同步三项，失败则回退手动输入；
- `music kugou-salt sync` 可显式同步，`status` 只查看是否配置，
  `KUGOU_SALT_AUTO=0` 可关闭自动同步；
- `music kugou-device register` 刷新 `dfid`，`status` 只查看设备标识是否完整；
  注册成功不代表 SSA 通过，代码不生成模拟行为指纹；
- live 失败直接返回 `PlatformError`，不伪造播放结果；
- 权益查询按 `status` / `privilege` 判断可播、需账号、不可播；
- 扫码登录 `data.status`：`0` 过期、`1` 等待、`2` 已扫码、`4` 成功；
  成功后 token/userid 写入用户配置目录，环境变量优先；
- 歌单读取的 `20017` / `20018` 映射为 `Unauthorized`；账号页的会员刷新失败
  不阻断本地账号信息展示；
- `status=0` 且 `pay_type>0` 视为需账号/付费，随后尝试试听，而不是直接判为不可播；
- 付费歌曲会额外用 `IsFreePart=1` 探测试听片段，能取到 URL 时返回
  `Preview { seconds }`；
- `freeTrail` 按标志位处理，没有 `timeLength` 时默认试听 30 秒；
- 取流首次为空时重试一次 `IsFreePart=1`；空 URL 一律按不可播处理；
- 取流按响应 `ext` / `bitrate` 回传实际音质；无法区分 24bit 时回传 `Flac`；
- 响应头 `ssa-code`、响应体 `ssaCode` 或取流 `status=2` 命中时返回
  `RiskControl`，不尝试绕过设备验证；
- 直链若带 `Expires` 查询参数，解析为 `PlayUrl.expires_in`，不持久化。

环境变量只从进程环境读取，不进日志、不进测试；扫码登录成功后的 token
写入用户配置目录（Unix 0600）供后续会话复用。签名材料按
环境变量 → macOS Keychain 的顺序解析，可用 `music kugou-salt sync`
一次写入；Keychain 属于本机用户，不随仓库同步，换电脑后首次运行会自动
同步，离线时再手动执行。下载优先用 HTTP 客户端，失败时回退系统 `curl`，
因此会复用常见代理配置。
变量名与用途见 `crates/music-adapter/src/kugou/README.md`。
签名材料不写进代码或文档，设备标识由本地生成或会话提供，代码不内置
真实盐值、设备指纹或
`kg-*` 指纹头。

---

## 六、合规与风险

【官方】曲库开放组件的条款与 FAQ 明确禁止：

- 通过其它任何方式获取音频内容播放；
- 客户端或服务端缓存音乐文件或内容；
- 修改、剪辑、加工音频；
- 监听或拦截酷狗数据请求；
- 把音频链接提供给开发者下载。

这与本项目的「单曲换源」存在直接冲突：换源需要拿到可播放直链，而官方 SDK 只给播放能力，不给链接。社区路由能拿到链接，但它是逆向封装，不是官方授权。

【社区】风险信号：

- `MusicFreePlugins` 收到告知函后，停止提供国内音乐厂商的源；
- 播放器项目普遍改为「主程序不含音源，用户自行导入脚本」；
- `KuGouMusicApi` 虽然仍在更新，但 README 明确「仅供学习」「禁止商业使用」「24 小时内清除版权数据」。

本项目的红线不变：

- 不分发账号凭据、不做账号池、不共享会员；
- 不把音频转存/缓存后对外提供；
- 不在公开文档或代码里传播签名算法、密钥、盐值、设备指纹生成方式；
- 真实接入前先确认平台条款与当地法律边界。

---

## 七、参考资料

### 官方

- 酷狗开放平台：<https://open.kugou.com>
- 酷狗概念版应用宝详情页：<https://sj.qq.com/appdetail/com.kugou.android.lite>
- 酷狗概念版官方介绍页：<https://activity.kugou.com/download/v-a23b0cf0/index.html>
- 酷狗概念版 Microsoft Store 页面：<https://apps.microsoft.com/detail/xpddrbq9dkxlr3>
- 曲库开放组件（新）：<https://open.kugou.com/docs/open-player>
- 曲库开放组件接入指引：<https://open.kugou.com/docs/open-player/guid.md>
- 曲库开放组件 Android 文档：<https://open.kugou.com/docs/open-player/android-sdk.md>
- 曲库开放组件常见问题：<https://open.kugou.com/docs/open-player/question.md>
- 曲库开放组件（旧 H5）：<https://open.kugou.com/docs/mini-player/h5.md>
- 官方 ticket 接口：<https://open.kugou.com/docs/mini-player/ticket.md>
- IoT SDK：<https://open.kugou.com/docs/iot-solution/SDK/README.md>
- IoT 内容与推荐：<https://open.kugou.com/docs/iot-solution/SDK/功能列表/内容与推荐.md>
- 酷狗小程序 API：<https://open.kugou.com/docs/mini-app/api/_sidebar.md>
- 酷狗听歌识曲：<https://www.kugou.com/music_recognition/>
- 曲库开放计划：<https://www.kugou.com/musiclibrary_openplan>

### 社区

- `MakcRe/KuGouMusicApi`：<https://github.com/MakcRe/KuGouMusicApi>
- 社区接口文档：<https://github.com/MakcRe/KuGouMusicApi/blob/main/docs/README.md>
- 社区错误码表：<https://github.com/MakcRe/KuGouMusicApi/blob/main/docs/ERRORCODES.md>
- 概念版权益模块（`privilege_lite`）：<https://github.com/MakcRe/KuGouMusicApi/blob/main/module/privilege_lite.js>
- 概念版发现页卡片（`discovery_cards`）：<https://github.com/MakcRe/KuGouMusicApi/blob/main/util/discovery_cards.js>
- 概念版听歌排行（`youth_listen_rank`）：<https://github.com/MakcRe/KuGouMusicApi/blob/main/module/youth_listen_rank.js>
- 概念版听歌历史（`youth_playhistory_get`）：<https://github.com/MakcRe/KuGouMusicApi/blob/main/module/youth_playhistory_get.js>
- `fcmfcm1999/mygo-music-kugou`：<https://github.com/fcmfcm1999/mygo-music-kugou>
- `maotoumao/MusicFreePlugins`：<https://github.com/maotoumao/MusicFreePlugins>
- `lyswhut/lx-music-desktop`：<https://github.com/lyswhut/lx-music-desktop>
- `MoeKoeMusic` API 文档：<https://music.moekoe.cn/api-docs.html>

### 第三方

- 3DM 概念版介绍：<https://app.3dmgame.com/android/294270.html>
- 天极概念版下载页：<https://mydown.yesky.com/sjsoft/725776113.html>

### 仓库内

- 当前适配层：`crates/music-adapter/src/kugou/`
- 酷狗适配说明：`crates/music-adapter/src/kugou/README.md`
- 统一模型：`crates/music-core/src/model/track.rs`
- 平台 trait：`crates/music-core/src/platform.rs`
