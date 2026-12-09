# 咪咕音乐接口调研

> 调研日期：2026-12-07
>
> 本文只记录公开页面、网页版匿名请求、社区项目的公开文档与仓库模型，不记录
> Cookie、`pacmtoken`、设备指纹、请求加密密钥、盐值或任何绕过会员/付费的实现。
> 咪咕没有面向个人开发者的公开曲库 HTTP API；网页版接口属于未公开接口，时效性
> 和条款风险都高于官方开放平台。
>
> 结论先行：官方开放平台是商务/企业通道，个人 CLI 或桌面播放器无法据此获得
> 曲库；当前网页版可以匿名完成搜索、详情、免费标准音质取流、歌词、歌单、专辑、
> 歌手、榜单、评论和 MV 取流。适配时应以 `contentId` 为主键，只接明文 v1 取流
> 端点，把登录/VIP 音质留到真实账号实测后再做。

## 一、调研范围与方法

### 1.1 证据来源

| 来源 | 用途 | 标记 |
|---|---|---|
| 咪咕音乐开放平台 `open.migu.cn` | 官方定位、准入流程、合作类型、协议限制 | 【官方】 |
| 咪咕音乐网页版 `music.migu.cn/v5/` | 当前网页版入口、静态资源构建时间、页面路由 | 【官方】 |
| 网页版静态 JS 与页面请求 | 端点、参数、请求头字段、响应结构、`cannotCode` 枚举 | 【实测/页面】 |
| 2026-12-07 的匿名 HTTP 探测 | 搜索、详情、免费取流、歌词、歌单、榜单、评论、MV | 【实测】 |
| `jsososo/MiguMusicApi` | 社区路由、旧播放方案、字段命名 | 【社区】 |
| `Domdkw/miguMusic-api-enhanced` | 130+ 路由、v1/v2/v2.4 取流路线、登录与用户接口 | 【社区】 |
| 本仓库 `crates/music-core`、`docs/API.md` | `Platform` trait、`Track`、`PlayUrl`、`Availability` 等统一模型 | 【仓库】 |

### 1.2 标记约定

- 【官方】：来自咪咕官方页面或官方协议。
- 【实测】：本次在 2026-12-07 直接请求得到的可见行为。
- 【页面】：来自当前网页版静态资源或页面请求，未逐项做长期稳定性验证。
- 【社区】：来自第三方项目的文档、源码或 README，不代表官方授权。
- 【推断】：基于已确认事实的工程判断，落地前必须复核。
- 【未能确认】：需要登录、真实扫码、会员账号或更多样本才能确认。

### 1.3 调研限制

1. 本次只做匿名请求，没有使用任何真实账号、Cookie、会员权益或付费内容。
2. 没有逆向请求加密、响应解密、设备指纹生成或风控绕过。
3. 网页版是未公开接口，端点、字段和可用性随时可能变化；本文的“可用”只代表
   调研时点的匿名可见行为。
4. 社区项目的路由数量、更新时间和许可只用于判断方案活跃度，不作为官方依据。

## 二、结论摘要

1. **官方开放平台存在，但不是个人 HTTP API。** `open.migu.cn` 的流程是注册、
   企业资料审核、商务评审、签约、测试、上线；公开页面没有给出可直接调用的
   接口路径、参数或 SDK 下载。个人项目无法按官方流程获得曲库。【官方】
2. **当前网页版有可匿名使用的公开端点。** 搜索、详情、免费 `PQ` 取流、LRC
   歌词、歌单、专辑、歌手、榜单、评论和 MV 都能在无 Cookie 的情况下拿到数据。
   【实测】
3. **取流主路径应以明文 v1 为准。** `app.c.vip.migu.cn` 的
   `/MIGUM3.0/strategy/pc/listen/v1.0` 只需 `contentId`、`resourceType=2`、
   `toneFlag` 和 `Channel`；免费曲的 `PQ` 返回可播放 URL。【实测】
4. **VIP/会员曲不会返回完整 URL。** 匿名请求周杰伦《晴天》的 `PQ` 返回
   `cannotCode=440013`、`auditionsLength=60`，没有完整 `url`；免费曲请求
   `HQ/SQ/ZQ24` 返回 `cannotCode=440003`，同样没有 URL。【实测】
5. **当前网页 v5 的播放主路径已切到加密的 v2.0。** v2 使用请求体加密、
   `responseType=blob` 和签名响应；本仓库不应实现其解密，也不应把网页端的
   加密材料写进代码或文档。【页面/社区】
6. **歌曲主键用 `contentId`。** `songId` 不是所有接口通用，`copyrightId` 主要
   用于 MV 取流和部分版权判断；`Track.source_id` 应存 `contentId`。【实测/推断】
7. **匿名只稳定可用标准音质。** `PQ` 是 128 kbps MP3；`HQ`、`SQ`、`ZQ24` 等
   需要登录或会员。没有登录态时不要猜高音质可用性。【实测】
8. **统一音质模型不能硬套。** `ZQ32`、`Z3D`、`AV3A` 与仓库的
   `HiRes`、`ViperAtmos` 没有已确认的一一对应；`ViperClear`、`ViperTape`、
   `Dsd` 没有可靠映射。【推断】
9. **歌单、专辑、歌手都存在分页陷阱。** 歌单曲目 `pageSize` 最大 50 且没有
   `hasNext`；专辑曲目的 `hasNext` 可能不可靠；歌手接口返回的是 UI 树，不是
   普通数组。【实测】
10. **这是个人自用工具，不是内容分发服务。** 不共享账号、不转存音频、不对外
    提供直链、不绕过 VIP/付费；网页版接口的条款与法律风险必须单独评估。

## 三、官方开放平台

### 3.1 定位

【官方】`open.migu.cn` 的标题是“咪咕音乐_开放合作”，首页把平台描述为音乐
能力开放与合作入口，合作方向包括：

| 方向 | 官方描述 |
|---|---|
| 垂直领域合作 | 面向垂直业务接入音乐能力 |
| 渠道业务合作 | 渠道分发与业务合作 |
| IVR 业务合作 | 语音增值业务 |
| 智能硬件 | 智能音箱、智能家居等设备 |
| 车载音乐 | 车载场景 |
| 可穿戴设备 | 手表、手环等 |
| 儿童智能设备 | 儿歌曲库与儿童场景 |
| 数字音乐推广 | 会员、数字专辑、视频彩铃等推广销售 |
| 直播互动 | 在线语音直播互动 |
| 游戏互动 | 答题、竞猜、抽奖、投票、语音留言 |
| 智能语音 | 语音合成、识别、搜索、外呼 |
| 试听下载 | 彩铃试听下载、在线收听等 |

这些是商务合作方向，不是面向个人开发者的 REST API 目录。

### 3.2 准入流程

【官方】首页和新手引导给出的流程可以归纳为：

1. 注册开放平台账号；
2. 填写企业资料，提交公司资质；
3. 咪咕进行资料审核与综合评估；
4. 双方进行商务评审、保密协议和价格谈判；
5. 签署合同；
6. 开发、联调、测试；
7. 测试通过后分配代码、上线和商用。

公开页面强调的是“企业资料”“合作伙伴”“签约上线”，没有个人开发者入口，
也没有公开的 appid/appkey 申请页。

### 3.3 文档与协议限制

【官方】公开页面没有提供可直接阅读的接口路径、请求参数、返回字段或 SDK
文档；资料库和合作入口需要登录或商务身份。协议页则明确写明：

> 在未与中国移动音乐能力开放平台签署相关协议前，开放平台所有服务内容包括
> 但不限于接口、音乐内容、LOGO 等仅限于测试使用，不得以任何方式复制、传播
> 或以其他方式非法使用或者商用。

这意味着：

- 即使拿到测试接口，也不能把接口、曲库或返回内容直接复制到公开项目；
- 不能把“测试可用”当成“可以分发”；
- 个人项目无法通过官方开放平台获得稳定的曲库播放能力。

### 3.4 对个人播放器的判断

【推断】咪咕官方路线不适合本仓库当前形态：

- 没有面向个人开发者的公开 HTTP 曲库 API；
- 没有公开的播放 URL 或 SDK 授权流程；
- 商务准入以企业、签约、计费和内容合规为前提；
- 公开分发内置取流的客户端会直接碰到协议和版权边界。

因此，本仓库如果未来接入咪咕，只能按“网页版公开端点 + 用户自己的登录态 +
个人自用”的方式评估，不能声称是官方开放平台接入。

## 四、网页版接口总览

### 4.1 当前网页版与域名

【实测】`https://music.migu.cn/v5/` 当前返回的 HTML `Last-Modified` 为
`2026-12-03`，静态资源由 `static/js/main-*.js` 加载。页面本身是 SPA，业务
请求分散在多个子域：

| 域名 | 用途 |
|---|---|
| `app.u.nf.migu.cn` | PC 综合搜索、分类搜索、搜索建议、热搜 |
| `app.c.nf.migu.cn` | 歌曲/专辑/歌手/歌单详情、榜单、推荐、用户接口 |
| `app.c.vip.migu.cn` | 音频取流 v1、`can-listen` |
| `c.musicapp.migu.cn` | MV 详情/播放、登录 token 校验、部分旧接口 |
| `u.musicapp.migu.cn` | 评论 |
| `passport.migu.cn` | 登录、二维码、短信/密码/SIM 认证 |
| `d.musicapp.migu.cn` | 封面、歌词、MRC/TRC 等静态资源 |
| `freetyst.nf.migu.cn` | 音频 CDN |
| `freevod.nf.migu.cn` | MV HLS CDN |
| `pd.musicapp.migu.cn` | 旧搜索域名，仍可访问，等价于部分新域名 |
| `app.pd.nf.migu.cn` | 旧取流域名，`listenSong.do` 已不可用 |

注意：CDN 域名、路径和签名参数会变化，不能把任何 CDN URL 写入配置或数据库。

### 4.2 请求头

【实测/页面】网页版会携带一组客户端标识；不同接口的强制程度不同：

| Header/字段 | 说明 |
|---|---|
| `Channel` / `channel` | 网页主站为 `014X031`；MV/H5 为 `014021I` |
| `ua` | 网页 SDK 会带移动端 UA 标识；匿名搜索/详情通常不强制 |
| `version` | 网页客户端版本标识，随前端构建变化 |
| `platform` | 网页端通常为 `H5` |
| `activityId` | 网页活动标识，常见为 `MUSIC-WWW` |
| `pacmtoken` | 登录后的会话 token，可放 Cookie 或 Header |
| `deviceId` | 推荐、相似歌曲等接口需要；不要复用或伪造真实设备标识 |
| `IMEI` / `IMSI` | 网页端可能使用页面占位值；不写入日志 |

加密请求还会带签名/加密版本相关Header，本文不复述具体值，也不建议在适配器里
实现。

### 4.3 响应外壳

【实测】网页版至少有三类外壳：

| 形态 | 典型端点 | 说明 |
|---|---|---|
| `{code, info, data}` | 详情、歌单、榜单、评论 | 成功 `code="000000"` |
| `{code, info, resource}` | 旧 `resourceinfo.do` | 歌曲/MV 详情放在 `resource[]` |
| `{code, info, songResultData, ...}` | 综合搜索 | 结果分组直接挂在顶层 |

常见错误码：

| code | 含义 | 处理 |
|---|---|---|
| `000000` | 成功 | 继续解析 |
| `299999` | 参数校验失败 | 检查必填参数和 Header |
| `200205` | 手机号和 IMEI 不能同时为空 | 推荐类接口缺 `deviceId` |
| `290001` | 请先登录 | 用户接口 |
| `850001` / `850003` | 未登录 / token 无效 | 重新登录或刷新会话 |
| `444001` | 资源类型错误 | 检查 `resourceType` / `toneFlag` |

响应里的 `totalCount`、`musicNum`、`duration` 等有时是字符串，有时是数字；
反序列化时应使用能兼容两种类型的字段。

## 五、搜索

### 5.1 综合搜索

【实测】当前网页版综合搜索：

```text
GET https://app.u.nf.migu.cn/pc/v1.0/content/search_all.do
  ?text=<urlencoded keyword>
  &pageNo=1
  &pageSize=20
  &searchSwitch=<urlencoded json>
```

旧域名等价路径：

```text
GET https://pd.musicapp.migu.cn/MIGUM2.0/v1.0/content/search_all.do
```

`searchSwitch` 的常用字段：

```json
{"song":1,"album":0,"singer":0,"tagSong":0,"mvSong":0,"songlist":0,"bestShow":1}
```

实测行为：

- `code` 为 `000000`；
- `pageSize` 被忽略，传 `20` 或 `100` 都固定返回 20 条；
- `pageNo` 有效，翻页请求第 2 页会返回下一批；
- `songResultData.totalCount` 是字符串；
- 当前响应字段是 `songResultData.result[]`，不是社区旧文档常见的
  `resultList[]`；适配时应优先读 `result`，必要时兼容旧字段。

歌曲结果的关键字段：

| 字段 | 说明 |
|---|---|
| `contentId` | 曲目资源 ID，建议作为 `Track.source_id` |
| `copyrightId` | 版权 ID，MV 取流等接口会用到 |
| `id` | 媒体 id，通常等同于其他接口的 `songId` |
| `name` | 歌曲名；综合搜索不叫 `songName` |
| `singers[]` | `{id, name}` |
| `albums[]` | `{id, name, type}` |
| `imgItems[]` | 封面尺寸列表，通常可直接使用 |
| `lyricUrl` / `trcUrl` | LRC / 翻译歌词地址 |
| `newRateFormats` / `rateFormats` | 音质、格式、大小、VIP 标签 |
| `tags[]` | 标签，数量很多，不适合直接当稳定分类 |

综合搜索的歌曲结果**没有 `duration`，也没有名为 `songId` 的字段**；需要
`songId` 时可读顶层 `id`，需要时长、`audioFormats` 时应走分类搜索或详情接口。

### 5.2 分类搜索

【实测/页面】分类搜索统一在 `app.c.nf.migu.cn/bmw/search/` 下：

| 分类 | 路径 | 主要参数 |
|---|---|---|
| 单曲 | `/bmw/search/song/v1.0` | `text`、`pageNo` |
| 专辑 | `/bmw/search/album/v1.0` | `text`、`pageNo`、`typeOrder=0` |
| 歌手 | `/bmw/search/singer/v2.0` | `text`、`pageNo` |
| 歌单 | `/bmw/search/music-list/v1.0` | `text`、`pageNo`、`typeOrder=0` |
| MV | `/bmw/search/video/v1.0` | `text`、`pageNo`、`typeOrder=0` |
| 歌词 | `/bmw/search/lrc/v1.0` | `text`、`pageNo` |

响应外壳为：

```json
{"code":"000000","data":{"items":[...],"hasNext":true,"seq":"..."}}
```

单曲分类的 `data.items[].song` 字段比综合搜索完整：

| 字段 | 说明 |
|---|---|
| `contentId` / `songId` / `copyrightId` | 曲目、媒体、版权 ID |
| `songName` | 歌曲名 |
| `duration` | 秒 |
| `singerList[]` | `{id,name,img,nameSpelling}` |
| `album` / `albumId` | 专辑名与专辑 ID |
| `audioFormats[]` | `formatType`、`resourceType`、`isize`、`asize`、`showTagsNew` |
| `lrcUrl` / `mrcUrl` / `trcUrl` | 歌词资源 |

其他分类的 `items[]` 子对象名不统一，可能是 `album`、`singer`、`musicList`、
`video` 等；接入前应按实际响应逐项确认，不能只按单曲的结构泛化。

### 5.3 搜索建议与热搜

【实测】

```text
GET https://app.c.nf.migu.cn/bmw/search/suggest/v1.0?text=<keyword>
GET https://app.u.nf.migu.cn/bmw/hot-search/search-rank-list/v1.0
```

搜索建议返回 `data.items[].text.text`；热搜返回一个数组，每个元素含
`tabName` 和 `searchRankList[]`，榜单项字段包括 `word`、`resourceType`、
`resourceId`、`rank`、`note` 等。

### 5.4 搜索结果到 Track 的注意事项

- `search_all` 没有时长，不能直接构造完整的 `Track`；
- 分类搜索的单曲项有 `duration` 和 `singerList`，更适合构造 `Track`；
- 封面可能是相对路径，需拼 `https://d.musicapp.migu.cn`；
- `lyricUrl` 是 LRC，`mrcUrl` 不是普通 JSON，首版不要把它当 LRC；
- `audioFormats` 里的 `showTagsNew` 可能包含 `vip`、`tl-vip`，只能作为提示，
  不能替代实际取流判断。

## 六、歌曲详情

### 6.1 当前详情接口

【实测】首选：

```text
GET https://app.c.nf.migu.cn/resource/song/by-contentids/v2.0
  ?contentId=<id1>|<id2>|...
```

多个 ID 用 `|` 分隔。响应：

```json
{"code":"000000","info":"操作成功","data":[{"contentId":"...","songName":"..."}]}
```

关键字段：

| 字段 | 说明 |
|---|---|
| `contentId` | 曲目资源 ID，稳定主键 |
| `songId` | 媒体 ID；部分接口使用，但不建议作为主键 |
| `copyrightId` | 版权 ID |
| `songName` | 歌曲名 |
| `duration` | 秒 |
| `album` / `albumId` | 专辑名/ID |
| `singerList[]` | `{id,name,img,nameSpelling}` |
| `img1` / `img2` / `img3` | 封面；可能是相对路径 |
| `audioFormats[]` | 格式、大小、VIP 标签 |
| `lrcUrl` | 标准 LRC |
| `mrcUrl` | 逐字歌词密文资源 |
| `trcUrl` | 翻译歌词，可能为空 |

### 6.2 旧详情接口

【实测】仍可用的旧接口：

```text
GET https://app.c.nf.migu.cn/MIGUM2.0/v1.0/content/resourceinfo.do
  ?resourceId=<id1>|<id2>
  &resourceType=2
```

它的外壳是 `resource[]`，不是 `data[]`。字段差异：

- `length` 是 `"00:04:30"` 这样的字符串；
- 封面可能在 `albumImgs[]`；
- `songName`、`singer`、`singerId` 是扁平字段；
- MV 也使用同一个 `resourceinfo.do`，但 `resourceType=D`。

首版适配建议只用 `by-contentids/v2.0` 取歌曲详情；旧接口只作为兼容或 MV
详情入口。

## 七、播放取流

### 7.1 明文 v1 端点

【实测】当前匿名可用、结构最清楚的取流接口：

```text
GET https://app.c.vip.migu.cn/MIGUM3.0/strategy/pc/listen/v1.0
  ?contentId=<contentId>
  &resourceType=2
  &toneFlag=<PQ|HQ|SQ|ZQ24|ZQ32|Z3D|...>
Header: Channel: 014X031
```

实测要求：

- `contentId` 或 `songId` 至少给一个；`contentId` 更通用；
- `copyrightId` 可以不传；
- `resourceType=2` 表示歌曲资源；
- `Channel` 必须存在，缺失返回：
  `{"code":"299999","info":"channel不能为空"}`；
- `toneFlag` 必须是接口允许的枚举，非法值会返回参数校验错误。

免费曲 `PQ` 的成功响应：

```json
{
  "code": "000000",
  "data": {
    "audioFormatType": "PQ",
    "url": "https://freetyst.nf.migu.cn/...mp3?...",
    "lrcUrl": "https://d.musicapp.migu.cn/...",
    "song": {
      "contentId": "...",
      "songName": "...",
      "duration": 264
    }
  }
}
```

`data.url` 是一次性/CDN 签名 URL，不能持久化；`data.song` 可用来补全标题、
时长和封面。

### 7.2 匿名可用性实测

以周杰伦《晴天》`contentId=600902000006889366` 为例：

| `toneFlag` | 匿名结果 |
|---|---|
| `PQ` | `000000`，`cannotCode=440013`，`auditionsLength=60`，无完整 URL |
| `HQ` | `000000`，`cannotCode=440022`，无 URL |
| `SQ` | `000000`，`cannotCode=440022`，无 URL |
| `ZQ24` | `000000`，`cannotCode=440022`，无 URL |

免费曲（例如张信哲《晴天》`contentId=600929000006956112`）：

| `toneFlag` | 匿名结果 |
|---|---|
| `PQ` | `000000`，返回完整 MP3 URL |
| `HQ` / `SQ` / `ZQ24` | `000000`，`cannotCode=440003`，无 URL |

`LQ` 对歌曲资源返回：
```json
{"code":"444001","info":"资源类型错误"}
```

因此适配器必须显式判断“`code=000000` 但没有 `url`”的情况，不能把 HTTP 200
或 `code=000000` 直接当成可播放。

### 7.3 `can-listen`

【实测】批量检查是否可听：

```text
POST https://app.c.vip.migu.cn/strategy/pc/can-listen/v1.0
Content-Type: application/json
channel: 014X031

{"contentIds":"600929000006956112,600902000006889366"}
```

响应：

```json
{
  "code": "000000",
  "data": {
    "canListenRespItemList": [
      {"contentId": "600929000006956112", "canListen": true, "limitLength": false},
      {"contentId": "600902000006889366", "canListen": false, "limitLength": true}
    ]
  }
}
```

`canListen=false` 且 `limitLength=true` 常见于 VIP 曲；它和 v1 返回的
`cannotCode` 应交叉校验，不能只看一个接口。

### 7.4 加密 v2 与旧接口

【页面/社区】当前网页 v5 的播放主路径已经切到：

```text
GET https://app.c.nf.migu.cn/strategy/pc/listen/v2.0
```

该路径使用请求体加密、`responseType=blob` 和签名响应；响应二进制以 `abcd`
开头，需要网页端的密钥材料才能解密。具体密钥、盐值和算法不在本文记录，也不
建议在适配器中实现。

【实测】旧接口：

```text
GET https://app.pd.nf.migu.cn/MIGUM2.0/v1.0/content/sub/listenSong.do
```

当前 HEAD 返回 `305 Use Proxy` 且没有有效 `Location`，不能作为稳定依赖。

适配建议：

1. 优先使用明文 v1；
2. v1 失败时显式返回 `Unavailable` / `NeedsAccount`，不要静默切换到 v2；
3. 不要把 v2 的加密/解密逻辑写进仓库；
4. 如果未来 v1 下线，应重新评估接入边界，而不是复制网页端加密材料。

## 八、可用性与音质映射

### 8.1 `cannotCode`

以下枚举来自网页 JS 与社区实现的交叉整理；含义按枚举名前缀推断，接入时仍应
以实际响应和真实账号测试为准。

| code | 枚举名/含义 | 建议映射 |
|---|---|---|
| `440001` | `FOREIGN_COPYRIGHT`，海外版权 | `Unavailable` |
| `440003` | `COMMON_LOGIN_LISTEN`，普通音质需登录 | `NeedsAccount` |
| `440004` | `PAY_LOGIN_LISTEN` | `NeedsAccount` |
| `440005` | `NEED_PAY` | `Unavailable` / 需付费 |
| `440006` | `VIP_LOGIN_LISTEN` | `NeedsAccount` |
| `440007` | `ORDER_VIP_LISTEN` | `NeedsAccount` |
| `440008` | `HIGH_VIP_LISTEN` | `NeedsAccount` |
| `440009` | `HIGH_BUY_LISTEN` | `Unavailable` / 需购买 |
| `440010` | `HIGH_CANNOT_LISTEN` | `Unavailable` |
| `440011` | `DOWNLOAD_LISTEN` | `Unavailable` / 仅下载权限 |
| `440012` | `PAY_FOR_COMPLETE` | `Unavailable` / 需付费 |
| `440013` | `VIP_FOR_COMPLETE`，VIP 曲可试听 | `Preview`（有 `auditionsLength` 时） |
| `440014` | `ALBUM_LOGIN_LISTEN` | `NeedsAccount` |
| `440015` | `ALBUM_LISTEN` | `Unavailable` |
| `440016` | `ALBUM_HIGH_LISTEN` | `Unavailable` |
| `440017` | `IS_COMING_SOON_LISTEN` | `Unavailable` |
| `440018` | `FORMAT_NOT_SUPPORT` | `Unavailable` |
| `440019` | `ALL_VIP_OR_PAY` | `NeedsAccount` |
| `440021` | `HIGH_PAY_LOGIN_LISTEN` / `HIGH_VIP_LOGIN_LISTEN` | `NeedsAccount` |
| `440022` | `VIP_HIGH_LOGIN_LISTEN` | `NeedsAccount` |
| `0` | `ALL_SONGS_UNAVAILABLE` | `Unavailable` |

补充：

- `440013` 带 `auditionsLength` 时，可以标成
  `Availability::Preview { seconds }`，同时由 UI 显示“登录/会员可听完整版”；
- `440003`、`440006`、`440022` 等是登录/会员门槛，不应标成“无版权”；
- 未知 `cannotCode` 不要猜成 `Playable`；至少要保留 code 并标记不可用；
- `url` 为空字符串或缺失，一律不能当成成功。

### 8.2 `toneFlag` 与仓库 `Quality`

【实测/社区】v1 参数校验允许的 `toneFlag` 包括：

```text
LQ | PQ | HQ | SQ | ZQ | Z3D | ZQ24 | ZQ32 | AV3A
```

社区质量表通常这样对应：

| `toneFlag` | 上游格式/描述 | 仓库映射 | 备注 |
|---|---|---|---|
| `LQ` | 64 kbps MP3 | 无 | 歌曲 v1 实测返回 `444001` |
| `PQ` | 128 kbps MP3 | `Quality::Low128` | 匿名稳定可用 |
| `HQ` | 320 kbps MP3 | `Quality::High320` | 通常需登录/会员 |
| `SQ` | 16 bit FLAC | `Quality::Flac` | 通常需登录/会员 |
| `ZQ24` | 24 bit FLAC | `Quality::Flac24Bit` | 通常需会员 |
| `ZQ32` | 32 bit WAV | `Quality::HiRes`（待确认） | 产品语义需确认 |
| `Z3D` | 3D WAV | `Quality::ViperAtmos`（待确认） | 与“臻品音质”是否等价未确认 |
| `AV3A` | 推测为 Audio Vivid/菁彩声 | `Quality::ViperAtmos`（待确认） | 未确认 |
| `ZQ` | 社区表中存在，但 v1 文档未给出明确档位 | 无 | 接入前实测 |
| `I3D` | iOS 3D ALAC | 无 | v1 参数校验不列出 |

结论：

- `Quality::Low128`、`High320`、`Flac`、`Flac24Bit` 的映射相对明确；
- `HiRes`、`ViperAtmos` 需要产品定义和真实账号实测，不能仅凭名字硬编码；
- `ViperClear`、`ViperTape`、`Dsd` 没有可靠对应，建议返回
  `NotImplemented` 或降级，不要伪装成 `Flac`。

### 8.3 匿名/登录态行为

| 场景 | 可见行为 |
|---|---|
| 匿名，免费曲 `PQ` | 返回完整 URL |
| 匿名，免费曲 `HQ/SQ/ZQ24` | `440003`，无 URL |
| 匿名，VIP 曲 `PQ` | `440013`，可试听片段，无完整 URL |
| 匿名，VIP 曲高音质 | `440022`，无 URL |
| 登录但非会员 | 需实测；不能假设高音质一定可用 |
| 登录会员 | 需实测；不同档位可能仍有单独限制 |

## 九、歌词

### 9.1 LRC

【实测】详情和搜索返回的 `lrcUrl` 可以直接 GET：

```text
https://d.musicapp.migu.cn/data/oss/resource/...
```

内容是标准 `[mm:ss.xx]` 文本，例如：

```text
[00:01.00]歌曲名 晴天
[00:02.00]歌手名 周杰伦
[00:32.15]故事的小黄花
```

可以直接映射为 `LyricKind::Line`。

### 9.2 MRC / TRC

- `mrcUrl` 是逐字歌词资源，社区项目有解密实现；本次没有解密，也不建议在
  首版接入。
- `trcUrl` 是翻译歌词，很多歌曲为空。
- `music.migu.cn/v3/api/music/audioPlayer/getLyric` 已重定向到 `/v5/`，
  不应作为稳定端点。

首版只接 LRC：`Lyric.lines` 有值，`translated` / `romanized` 留空。

### 9.3 歌词搜索

【页面】分类搜索：

```text
GET https://app.c.nf.migu.cn/bmw/search/lrc/v1.0?pageNo=1&text=<keyword>
```

返回值可映射为 `LyricHit`；`snippet` 取搜索结果里的歌词片段，没有就留空。

## 十、歌单、专辑与歌手

### 10.1 歌单详情

【实测】

```text
GET https://app.c.nf.migu.cn/resource/playlist/v2.0?playlistId=<id>
```

关键字段：

| 字段 | 说明 |
|---|---|
| `title` | 歌单标题 |
| `musicListId` | 歌单 ID |
| `summary` | 简介 |
| `imgItem.img` | 封面 |
| `ownerId` / `ownerName` | 创建者 |
| `musicNum` | 曲目数 |
| `opNumItem.playNum` | 播放数 |
| `opNumItem.keepNum` | 收藏数 |
| `tags[].tagName` | 标签 |
| `publishTime` | `YYYYMMDDHHmmss` 字符串 |
| `type` | 歌单类型 |

歌单详情**不返回完整 trackIds**，只有统计信息和元数据。

### 10.2 歌单曲目

【实测】

```text
GET https://app.c.nf.migu.cn/MIGUM3.0/resource/playlist/song/v2.0
  ?pageNo=1
  &pageSize=50
  &playlistId=<id>
```

行为：

- `pageSize` 最大 50；传 100/200/500 仍只返回 50；
- 响应有 `data.totalCount` 和 `data.songList[]`；
- 没有 `hasNext`；
- 翻页要靠 `pageNo`，直到累计数量达到 `totalCount` 或本页不足 50；
- `songList[]` 元素是较完整的歌曲对象，含 `contentId`、`copyrightId`、
  `duration`、`audioFormats`、`lrcUrl` 等。

`PlaylistDetail.track_ids` 可以由 `songList[].contentId` 填充；`tracks` 可以先放
当前页或全量结果，取决于上层是否愿意一次拉完。不要在详情接口里等一个不存在的
`trackIds`。

### 10.3 用户歌单（需登录）

【社区】以下接口来自社区实现，本次没有用真实账号验证：

```text
GET  /user/h5/my-music-list/v1.0?queryType=0&pageNo=1&pageSize=20
POST /pc/open/api/music-list/add/v2.0
POST /pc/user/api/add-music-list-song/v1.0
POST /pc/user/h5-import-musiclist/v1.0
GET  /pc/v1.0/user/deleteMusicList.do?channel=23&id=<playlistId>
GET  /user/h5/user/collection/v1.0?pageNo=1&type=1&OPType=03&pageSize=20&resourceType=2021
```

它们需要 `pacmtoken`，且写操作可能还有 `__csrf` 类参数。没有完成二维码/短信
登录与写操作实测前，`PlatformCapabilities::playlist_write` 应保持 `false`。

### 10.4 专辑

【实测】

```text
GET https://app.c.nf.migu.cn/MIGUM3.0/resource/album/v2.0?albumId=<id>
GET https://app.c.nf.migu.cn/MIGUM3.0/resource/album/song/v2.0?albumId=<id>&pageNo=1
```

专辑详情字段：

| 字段 | 说明 |
|---|---|
| `title` | 专辑名 |
| `singer` / `singerId` | 歌手 |
| `summary` | 简介 |
| `totalCount` | 曲目数 |
| `publishTime` | 日期字符串 |
| `publishCorp` | 发行公司 |
| `imgItems[]` | 封面 |
| `tags[]` | 标签 |
| `albumAliasName` | 别名 |
| `albumClass` | 专辑类型 |
| `language` | 语言 |

专辑曲目接口每页 50 首。**`hasNext` 不能完全信任**：历史上见过 84 首专辑第 1
页 `hasNext=false` 但第 2 页仍有 34 首的情况；本次 11 首样本则正常。适配时应
以 `totalCount` 和本页长度判断，而不是只看 `hasNext`。

`AlbumDetail.publish_time_ms` 需要把 `publishTime` 按 `Asia/Shanghai` 的零点转成
毫秒；没有日期时保持 `None`。

### 10.5 歌手

【实测】歌手信息是 UI 树，不是普通对象：

```text
GET https://app.c.nf.migu.cn/bmw/singer/info/v1.1?singerId=<id>
```

结构：

- `ZJ-SingerDetail-Item`：`txt` 名字、`txt4` 歌曲数、`txt5` 专辑数、`img` 头像；
- `ZJ-Tab-Scroll`：主页/歌曲/视频/专辑数量；
- `data.header.nextPageUrl`：下一页地址。

歌手歌曲：

```text
GET https://app.c.nf.migu.cn/bmw/singer/song/v1.0?pageNo=1&singerId=<id>&type=1
```

- 每页 50 首；
- `ZJ-Singer-Song-Item` 内通常有完整 `songItem`；
- `songItem` 含 `contentId`、`songId`、`copyrightId`、`songName`、`duration`；
- `nextPageUrl` 可能返回 `http://`，接入时改成 `https://`。

歌手专辑：

```text
GET https://app.c.nf.migu.cn/bmw/singer/album/v1.0?singerId=<id>&pageNo=1
```

- 专辑项在 UI 树里，字段常见为 `resId`、`txt`、`txt2`、`txt3`、`img`；
- `header.nextPageUrl` 可判断是否有下一页。

## 十一、榜单、推荐、评论与 MV

### 11.1 榜单

【实测】榜单首页：

```text
GET https://app.c.nf.migu.cn/pc/bmw/rank/rank-index/v1.0
```

当前可见 9 个榜：

| 分组 | 榜单 | rankId |
|---|---|---|
| 咪咕特色榜 | 全网热歌榜 | `83048887` |
| 咪咕特色榜 | 抖音热歌榜 | `83049014` |
| 咪咕特色榜 | 免费热歌榜 | `83048867` |
| 咪咕特色榜 | 收藏人气榜 | `83049056` |
| 咪咕特色榜 | 会员臻爱榜 | `76557745` |
| 咪咕尖叫榜 | 国风热歌榜 | `83176390` |
| 咪咕尖叫榜 | 新歌榜 | `27553319` |
| 咪咕尖叫榜 | 热歌榜 | `27186466` |
| 咪咕尖叫榜 | 原创榜 | `27553408` |

榜单详情：

```text
GET https://app.c.nf.migu.cn/bmw/rank/rank-info/v1.0?pageNo=1&rankId=<rankId>
```

实测：

- 第 1 页返回 50 条，第 2 页 0 条；
- 有 `data.hasNextPage`、`data.totalCount`、`data.updateTime`；
- `data.contents[]` 是 UI 树条目；
- 每个条目有 `resId`、`txt`、`txt2`、`txt3`、`copyrightId`、`songId`、
  `songData`；
- `songData` 是 JSON **字符串**，需要二次解析。

不要假设 `contents` 直接是 `Track[]`；先按 `resId` / `songData` 还原。

### 11.2 推荐与电台

【实测】

```text
GET https://app.c.nf.migu.cn/pc/resource-dataloader/recommend-song/v1.0
  ?scene=TODAY_RECOMMEND&action=1&size=10
Header: deviceId: <opaque device id>
```

私人 FM：

```text
GET .../recommend-song/v1.0?scene=PRIVATE_FM&algorithm=v1&action=1
Header: deviceId: <opaque device id>
```

- 无 `deviceId` 返回 `{"code":"200205","info":"手机号和IMEI不能同时为空"}`；
- 有 `deviceId` 时返回 `songItemList[]`，不是 `songList[]`；
- 不要把设备 ID 写死、复用或写进日志。

推荐歌单：

```text
GET https://app.c.nf.migu.cn/bmw/index-show/recommend-playlist/v3.0
```

相似歌曲：

```text
GET https://app.c.nf.migu.cn/bmw/recommend-song/similar/v1.0?contentId=<id>
Header: deviceId, recommendstatus: 1
```

返回的是 UI 树；部分歌曲 `contents` 为空，不能假设每首都有相似结果。

电台：

```text
GET https://app.c.nf.migu.cn/pc/bmw/music-radio/category/list/v1.0
GET https://app.c.nf.migu.cn/pc/bmw/page-data/music-radio/v1.0?templateVersion=1
```

电台页同样是 UI 树，适配成本高于普通歌单。

### 11.3 评论

【实测】

```text
GET https://u.musicapp.migu.cn/MIGUM3.0/user/comment/stack/v1.0
  ?resourceId=<id>
  &resourceType=2
  &pageSize=20
  &hotCommentStart=0
  &platformType=1
  &commentId=0
  &queryType=1
```

`resourceType`：

| 值 | 对象 |
|---|---|
| `2` | 歌曲 |
| `D` | MV |
| `2021` | 歌单 |
| `2003` | 专辑 |
| `3002` | 评论 |

`queryType`：

- `1`：最新评论 + `hotComments`；
- `2`：只返回 `hotComments`。

分页：

- `pageSize` 生效，但热门评论和最新评论是两个列表；
- 最新评论用 `commentId` 游标：把上一页最后一条的 `commentId` 传进去，取更早
  的评论；
- `hotCommentStart` 本次没有观察到稳定的翻页效果，不能依赖。

字段：

| 字段 | 说明 |
|---|---|
| `commentId` | 评论 ID |
| `commentTime` | `"YYYY-MM-DD HH:mm"`，不是毫秒 |
| `commentInfo` | 正文 |
| `user.nickName` | 昵称 |
| `user.bigIcon` / `smallIcon` | 头像 |
| `opNumItem.thumbNum` | 点赞数 |
| `replyComments[]` / `replyTotalCount` | 回复 |
| `targetResourceId` / `targetResourceType` | 所属对象 |

映射到 `Comment.time_ms` 时，要按 `Asia/Shanghai` 解析；不要用 UTC 直接当本地
时间。

### 11.4 MV

【实测】MV 详情：

```text
GET https://c.musicapp.migu.cn/MIGUM2.0/v1.0/content/resourceinfo.do
  ?resourceId=<mvContentId>
  &resourceType=D
  &needSimple=01
```

响应在 `resource[]` 中，关键字段：

- `contentId` / `copyrightId` / `songName` / `singer` / `singerId`；
- `imgs[]`；
- `opNumItem`；
- `rateFormats[]`：`formatType`、`format`、`url`、`size`、`fileType`。

实测格式：

| `formatType` | `format` | 文件类型 |
|---|---|---|
| `PQ` | `050019` | mp4 |
| `HQ` | `050018` | mp4 |
| `UHD` | `050022` | mp4 |

`rateFormats[].url` 是相对路径，不是最终播放地址。

MV 播放：

```text
GET https://c.musicapp.migu.cn/MIGUM2.0/v1.0/content/mvplayinfo.do
  ?format=<050019|050018|050022>
  &mvContentId=<contentId>
  &mvCopyrightId=<copyrightId>
  &needHttps=true
  &size=<rateFormats.size>
  &url=<rateFormats.url>
Header: Channel: 014021I
```

成功返回：

```json
{"code":"000000","playUrl":"https://freevod.nf.migu.cn/hls/v2/.../index.m3u8?...","bizcode":"..."}
```

实测：

- `PQ` 和 `HQ` 可以匿名返回 HLS master；
- `UHD`/`050022` 返回“您正在点播超清品质视频资源，先登录哦”，没有 `playUrl`；
- 返回的是 HLS，不是普通 mp4 直链，播放器必须支持 HLS。

`MvQuality.br` 的 240/480/720/1080 与咪咕 `formatType` 没有直接对应关系。
首版建议只暴露 `PQ`/`HQ`，`br` 用适配器内经过实测的映射；在确认分辨率前不要
硬编码成“PQ=480、HQ=720”。

## 十二、登录与凭据

### 12.1 二维码登录

【实测】登录页：

```text
https://passport.migu.cn/login?sourceid=220029&forceAuthn=true&hideRegister=1&hideForgetPass=1&callbackURL=PostToken
```

二维码创建：

```text
GET https://passport.migu.cn/api/qrcWeb/qrcLogin?sourceid=220029
```

返回：

```json
{
  "status": 2000,
  "result": {
    "qrcUrl": "data:image/jpeg;base64,...",
    "qrcWebtype": "1",
    "qrc_sessionid": "..."
  }
}
```

二维码轮询：

```text
GET/POST https://passport.migu.cn/api/qrcWeb/qrcquery
  ?sourceid=220029
  &qrc_sessionid=<sessionid>
```

本次观察到：

| status | 含义 |
|---|---|
| `4074` | 未扫码 |
| `4072` | 二维码超时/无效 |

成功态需要真实扫码才能确认，本文不臆测。

### 12.2 登录成功后的 token

【社区/页面】网页 SDK 的路线是：

1. passport 登录成功后回跳 `PostToken`；
2. 用回调里的 `token` 调用：

```text
GET https://c.musicapp.migu.cn/user/h5/token-validate/v3.0
  ?token=<token>
  &type=2
  &sourceId=220029
  &activityId=MUSIC-WWW
```

3. 响应的 `Set-Cookie` 写入 `pacmtoken`；
4. 后续请求带 Cookie `pacmtoken` 或 Header `pacmtoken`。

`token` 和 `pacmtoken` 都是凭据，不能进日志、错误信息、埋点或文档。

### 12.3 登录态检查

【实测】

```text
GET https://c.musicapp.migu.cn/mgateway/api/checkPacMtoken
Header: pacmtoken: <token>
```

- 无 token：`850001 未登录`；
- 无效 token：社区观察到 `850003`；
- 用户资料：`GET /user/h5/user-info/v1.0`，无 token 返回
  `290001 请先登录`。

用户接口响应可能返回新的 `pacmtoken`，收到后要更新内存/凭据存储。凭据文件
应使用最小权限，建议 Unix `0600`；不要把 Cookie 放进 URL 或共享配置。

### 12.4 其他登录方式

【社区】网页还提供短信、密码、SIM 和通行证登录：

- 短信：`GET /login/dynamicpassword` 取验证码，`POST /authn/dynamicpassword`
  登录；
- 密码：`POST /authn`；
- SIM：`POST /api/simauth/send`、`POST /api/simauth/query`；
- 手机号/验证码会用 RSA 公钥加密，公钥来自
  `https://passport.migu.cn/password/publickey`。

这些流程涉及验证码、密码和更多账号操作，首版不建议接入。若接入，必须放在
平台目录内，并且不记录任何明文凭据。

## 十三、社区方案对照

### 13.1 `jsososo/MiguMusicApi`

【社区】Node/TypeScript 项目，路由覆盖：

```text
/search  /song/url  /song  /album  /playlist  /lyric
/singer  /recommend  /comment  /rank  /mv  /radio
```

价值：

- 路由命名、参数映射和字段整理比较完整；
- 早期播放方案使用 `resourceinfo.do` 的 `androidUrl` / `url`，以及
  `getPlayInfo` 的加密流程；
- 2026 年这些字段不再直接返回，旧取流实现不能照搬。

### 13.2 `Domdkw/miguMusic-api-enhanced`

【社区】版本 `2.28.4`，MIT，模块覆盖：

```text
search album playlist singer url v1/v2/v2.4
login(user/password/one-click/SIM)
user comment rank recommend MV radio cloud activity
```

价值：

- `url_v1.ts` 对应本文推荐的明文 v1；
- `url_v2.ts` 使用 `strategy/pc/listen/v2.0`，带设备、时间戳、签名和
  `responseType=arraybuffer`，需要解密；
- `url_h5v2.4.ts` 使用 `strategy/listen-url/h5/v2.4`，响应是 `abcd` 开头的
  密文。

它证明了三件事：v1 仍可用、v2 已加密、社区正在维护多条降级路线。但它不是
官方文档，也不能把其加密实现复制进本仓库。

### 13.3 其他项目

【社区】还可见：

- `JumpAlang/MiguMusicApi`
- `bigzjk/miguMusic-api`
- `Domdkw/MusicFree-migu`

它们大多复用同一批网页接口；差异主要在登录方式、取流版本和 MusicFree
插件封装。选择时看维护时间、许可证和是否包含真实设备/密钥，而不是看路由数量。

## 十四、与统一模型的适配差异

### 14.1 `PlatformId`

【仓库】当前 `PlatformId` 只有 `Netease`、`Kugou`、`QQ`、`Local`，没有咪咕。
如果未来接入，需要同时处理：

- 新增枚举值与 `as_str` / `display_name` / `FromStr`；
- `PlatformId::all()` 的网络平台数组；
- CLI 的 `--from`、登录、刷新、退出、TUI 平台过滤；
- `docs/API.md` 和平台 README；
- 三个现有平台目录的同构约束不能被破坏。

本次只做调研，没有新增 `PlatformId`，也没有写适配器。

### 14.2 `Track`

建议映射：

| `Track` 字段 | 咪咕字段 |
|---|---|
| `source` | 新平台枚举 |
| `source_id` | `contentId` |
| `title` | `songName` 或综合搜索的 `name` |
| `artists` | `singerList[]` / `singers[]` |
| `album` / `album_id` | `album` / `albumId` |
| `duration_secs` | 分类搜索或详情的 `duration` |
| `cover_url` | `img1`、`imgItems[]` 或 `albumImgs[]` |
| `credits` | 暂无稳定来源，留空 |

不要用 `songId` 当主键：同一首歌在不同接口的 `songId` 可能变化，`contentId`
才是取流和详情共同需要的那一个。

### 14.3 `PlayUrl` 与 `Availability`

`PlayUrl`：

| 字段 | 建议 |
|---|---|
| `url` | v1 的 `data.url` |
| `quality` | 按 `toneFlag` 映射 |
| `expires_in` | 上游未给，先 `None`；不要假设 CDN `Tim` 参数一定等于 TTL |
| `referer` | 可设 `https://music.migu.cn/` |
| `user_agent` | 使用实际请求的网页 UA |

`Availability`：

| 条件 | 映射 |
|---|---|
| 有 `url` 且没有阻断 code | `Playable` |
| `440013` + `auditionsLength` | `Preview { seconds }` |
| `440003/440004/440006/440021/440022` | `NeedsAccount` |
| `440001/440005/440009/440010/440012/440015/440016/440017/440018/0` | `Unavailable` |
| 未知 code 或空 `url` | `Unavailable`，保留 code 供诊断 |

### 14.4 `Quality`

见第 8.2 节。核心原则：

- 能明确对应的四个档位先接；
- `HiRes` / `ViperAtmos` 需要产品确认；
- `ViperClear` / `ViperTape` / `Dsd` 不做假映射；
- 不支持时返回 `NotImplemented`，不要静默降级后还报高音质。

### 14.5 `PlaylistDetail`

| 字段 | 咪咕映射 |
|---|---|
| `playlist` | `musicListId`、`title`、`ownerName`、`imgItem`、`musicNum` |
| `description` | `summary` |
| `tags` | `tags[].tagName` |
| `subscribed` | 未确认，先 `false` |
| `is_private` | 未确认，先 `false` |
| `creator_id` | `ownerId` |
| `play_count` | `opNumItem.playNum` |
| `track_ids` | 分页曲目的 `contentId` |
| `tracks` | 分页曲目对象 |

### 14.6 `AlbumDetail` / `ArtistDetail`

- `AlbumDetail.aliases` ← `albumAliasName`；
- `publish_time_ms` ← `publishTime` 解析；
- `company` ← `publishCorp`；
- `tracks` ← 专辑曲目分页；
- `ArtistDetail.music_count` ← `ZJ-SingerDetail-Item.txt4`；
- `album_count` ← `txt5`；
- `mv_count` ← `ZJ-Tab-Scroll` 里的视频数量；
- `hot_songs` ← 歌手歌曲第一页（最多 50）；
- `hot_songs_more` / `albums_more` ← `nextPageUrl` 是否存在。

### 14.7 `MvDetail` / `MvPlayUrl`

咪咕 MV 的 `mv_id` 用 `contentId`。但播放还需要：

- `copyrightId`；
- `rateFormats[].format`；
- `rateFormats[].size`；
- `rateFormats[].url`。

因此 `MvItem` 本身不足以播放，必须先查 `MvDetail`。`MvPlayUrl.url` 是 HLS
master；`br` 需要适配器内映射，首版只接 `PQ`/`HQ`。

### 14.8 `Comment`

| `Comment` 字段 | 咪咕字段 |
|---|---|
| `comment_id` | `commentId` |
| `target_id` | 请求的 `resourceId` |
| `user_name` | `user.nickName` |
| `avatar_url` | `user.bigIcon` / `smallIcon` |
| `content` | `commentInfo` |
| `liked_count` | `opNumItem.thumbNum` |
| `time_ms` | `commentTime` 按 Asia/Shanghai 解析 |
| `reply_to` | `replyComments[]` 里的目标用户 |
| `attached` | 暂不映射 |

### 14.9 `PlatformCapabilities`

匿名首版可以声明为：

| 能力 | 建议 |
|---|---|
| `playlist_search` | true |
| `playlist_square` | true（如歌单推荐/分类可用） |
| `my_playlists` | false（需登录） |
| `toplist` | true |
| `playlist_write` | false |
| `album_detail` | true |
| `artist_detail` | true |
| `mv_detail` | true |
| `daily_recommendations` | true（需 deviceId） |
| `liked_songs` / `liked_write` | false |
| `listening_history` | false |
| `cloud_tracks` | false |
| `followed_artists` | false |

登录和写操作完成实测前，不要把“规划中”能力标成可用。

## 十五、落地建议

### 阶段一：只读匿名能力

优先做：

- 综合/分类搜索；
- 歌曲详情；
- 免费曲 `PQ` 取流；
- LRC 歌词；
- 歌单详情与分页曲目；
- 专辑详情与曲目；
- 歌手信息、歌曲、专辑；
- 榜单；
- 评论只读；
- MV 详情与 `PQ`/`HQ` HLS。

这个阶段不需要登录，但必须：

- 空 URL 判为不可播；
- `cannotCode` 显式映射；
- 不持久化直链；
- 对分页做 `totalCount` 校验；
- 对未知结构返回 `BadResponse`，不要猜字段。

### 阶段二：二维码登录与用户数据

在真实扫码跑通后，再做：

- `pacmtoken` 存储、刷新、过期处理；
- 我的歌单、收藏歌单；
- 用户资料与会员状态；
- 登录后的音质探测；
- 歌单写操作（另做权限和 CSRF 验证）。

### 阶段三：高音质与 MV 高清

只有拿到真实会员账号并逐档实测后，才考虑：

- `HQ` / `SQ` / `ZQ24` / `ZQ32`；
- `Z3D` / `AV3A`；
- MV `UHD`；
- `HiRes` / `ViperAtmos` 的产品映射。

### 不做

- 不实现 v2 请求加密/响应解密；
- 不内置网页端密钥、盐值或设备指纹；
- 不绕过 VIP、付费、地区或试听限制；
- 不缓存/转存音频后对外提供；
- 不共享账号、Cookie 或会员权益；
- 不把 CDN 直链写入持久化存储。

## 十六、合规与风险

### 16.1 官方协议

【官方】未签约前，开放平台的接口、音乐内容、LOGO 等只限测试，不得复制、
传播或商用。即使通过商务渠道获得测试权限，也不能把测试接口直接放进公开
仓库。

### 16.2 网页版接口

网页版接口没有公开开发者协议，属于未公开接口。个人自用也需要自行评估：

- 平台服务条款是否允许；
- 请求频率是否会造成负担；
- 是否触及技术措施或反不正当竞争风险；
- 是否会把受版权保护的内容转存、再分发或对外提供。

本仓库的《音乐平台API调研报告》第 4 节记录了咪咕与淘宝/虾米相关的判例，
说明“提供接口/内容访问能力”本身可能带来法律风险。具体适用仍需专业法律意见，
本文不构成法律结论。

### 16.3 本仓库边界

如果未来接入咪咕，建议坚持：

- 只使用用户自己的登录态；
- 只做个人自用的播放与迁移；
- 不共享凭据、不做账号池；
- 不提供音频下载、转存或公开播放服务；
- 不绕过会员/付费/地区限制；
- 直链只在内存中使用，缓存必须带 TTL；
- 错误信息只记录 `code` 和平台，不记录 URL 中的签名参数或 Cookie；
- 不在公开文档、日志或测试 fixture 中写入真实凭据或设备标识。

## 十七、待确认清单

以下问题需要在实现前用真实账号或更多样本确认：

1. 二维码登录成功态的 `status` 值和回调参数；
2. `pacmtoken` 的有效期、刷新方式、是否随用户接口轮换；
3. 登录非会员/会员在 `HQ`、`SQ`、`ZQ24`、`ZQ32` 上的实际返回；
4. `ZQ32` 是否应映射 `Quality::HiRes`；
5. `Z3D` / `AV3A` 是否应映射 `Quality::ViperAtmos`；
6. `mrcUrl` 的逐字格式与是否值得接入；
7. 大专辑 `hasNext` 的真实规律；
8. 歌单写操作需要的完整参数、CSRF 和权限；
9. 匿名请求的限流阈值和重试策略；
10. MV `formatType` 与实际分辨率的稳定映射；
11. `canListen` 与 `cannotCode` 在登录态下的组合语义；
12. 不同地区/海外网络下的 `440001` 行为。

## 十八、参考资料

- 官方开放平台：<https://open.migu.cn/>
- 官方新手引导：<https://open.migu.cn/order/miguBlack/nguide/>
- 官方资料库：<https://open.migu.cn/order/miguBlack/data/>
- 官方协议页：<https://open.migu.cn/portal/view/base/protocol.do>
- 咪咕音乐网页版：<https://music.migu.cn/v5/>
- 咪咕登录页：<https://passport.migu.cn/login?sourceid=220029>
- 社区 `jsososo/MiguMusicApi`：<https://github.com/jsososo/MiguMusicApi>
- 社区 `Domdkw/miguMusic-api-enhanced`：
  <https://github.com/Domdkw/miguMusic-api-enhanced>
- 社区文档：<https://domdkw.github.io/miguMusic-api-enhanced/>
- 本仓库合规报告：`docs/音乐平台API调研报告.md` 第 4 节
