# 网易云音乐 / 酷狗音乐 / QQ音乐 API 调研报告

> 目标：评估聚合三平台能力、自研音乐播放器的可行性、技术路径与风险边界。
> 调研方式：一手源码 + 官方文档 + 判例/新闻 + 项目元数据（GitHub API 实拉）。
> 证据标注：**〔已确认〕**＝读到原文/源码/官方页面；**〔推断〕**＝基于已确认事实的工程或法律推理；**〔未能确认〕**＝页面需登录或为前端渲染，抓不到，不作臆测。
> 检索时点：以本报告生成时的仓库元数据与实际抓取结果为准；接口类信息时效性极强，落地前必须实测。

---

## 0. 结论先行

1. **三家都没有面向个人开发者的「公开曲库播放 API」。** 网上流传的三套接口库全部是**对官方 Web/App 客户端接口的逆向封装**，不是官方授权接口。〔已确认〕
2. **网易云这条路已经实质性关闭。** 原版 `NeteaseCloudMusicApi`（3 万 star）于 2024-01 收到网易云法务函，仓库被清空，2024-04-16 归档只读。这是三家里唯一有**公开法律施压记录**的。〔已确认〕
3. **酷狗是唯一给出「合法第三方播放能力 + 公开计费口径」的官方路径**（open.kugou.com 的曲库开放组件：SDK 嵌入、无界面、仅在线播放、按千次有效播放计费）。QQ音乐走商务签约（OpenAPI / TME Connect / QPlay Auth），网易云走开放平台申请（移动应用 / IoT / 网页应用）。〔已确认〕
4. **技术上三家的取流都必须破解签名/加密**：网易云 weapi/eapi（AES+RSA）、酷狗 MD5 盐签名 + SSA 二次验证 + 设备指纹、QQ音乐 zzc 签名（JS 虚拟机字节码）。这直接命中《著作权法》第 49 条技术措施条款与《反不正当竞争法》（2025 修订）第 13 条第 2 款。〔已确认〕
5. **如果一定要做，正确形态是「本地播放器 + 外置音源脚本」**（LX Music / any-listen / YesPlayMusic v2 收敛到的答案）：主程序不含任何取流实现，元数据与取流分离，被封时只失效单个源。**公开分发内置三平台取流的聚合播放器，属于明确的高风险区。**〔已确认 + 推断〕

---

## 1. 三家平台可用接口与播放器能力矩阵

### 1.1 能力对照总表

| 播放器所需能力 | 网易云（NeteaseCloudMusicApi） | 酷狗（KuGouMusicApi） | QQ音乐（QQMusicApi / qq-music-api） |
|---|---|---|---|
| 搜索 | `/search`、`/cloudsearch`（更全）；type=1单曲/10专辑/100歌手/1000歌单/1004MV/1018综合 | `/v2/search/song`、`/v1/search/{album,author,special,lyric,mv}`，`platform=AndroidFilter` | `search`（含 `search/hot` 热搜、搜索建议） |
| 歌曲详情 | `/song/detail` | `audio`、`album_audio` 系列 | `song/detail`、专辑图片 |
| **播放地址** | `/song/url`（br 码率）、`/song/url/v1`（level） | `/v5/url`（`x-router: trackercdn.kugou.com`）、`song_url_new` | vkey.GetVkeyServer → `purl` |
| 音质档位 | standard/higher/exhigh/lossless/hires/jyeffect/sky/jymaster | 128/320/flac/flac24bit + 「魔法音乐」piano/acappella/subwoofer/ancient/dj | 128/320/flac/ape/hires（臻品母带） |
| 歌词 | `/lyric`（LRC）、`/lyric/new`（yrc 逐字） | `lyric`（KRC 需解码）、`search/lyric` | `lyric`（QRC 加密） |
| 封面 | 歌曲详情内含 | `images`、`images_audio` | 专辑 mid 拼图片 URL |
| 歌单 | `/playlist/detail`（**只返回前 10 首**）、`/playlist/track/all`（全量） | `playlist/detail`、`playlist/track/all`、`sheet_detail` | `playlist/detail`、分类歌单 |
| 收藏/我喜欢 | `/like`、`/playlist/tracks`（需登录） | `playlist_add`、`playlist_tracks_add` | 需 cookie，未做完整登录模块 |
| 登录 | `/login/cellphone`（密码/md5/captcha）、`/login`（邮箱）、二维码 | 手机验证码、二维码、微信、openplat | cookie 注入（`setCookie`）、`user/refresh` |
| 排行榜 | `/toplist`、`/top/list` | `rank_list`、`rank_audio`、`rank_top` | `toplist` |
| 评论 | 完整（单曲/专辑/歌单/MV/电台） | 完整（`comment_music`、`comment_album`、`comment_playlist`、楼层） | `comment`（cmd 语义未明） |
| 电台/FM | 完整（私人FM、电台节目） | `fm_songs`、`personal_fm`、`pc_diantai` | `radio` 列表 |
| MV/视频 | `/mv/url`、`/video/url` | `video_url`、`video_detail` | `mv`、`mv/url` |
| 云盘 | `/cloud`（上传/匹配/删除） | `user_cloud`、`user_cloud_url` | 数字专辑（非云盘） |
| 可用性检查 | `/check/music`（返回『暂无版权』） | `privilege_lite` | 返回码 + purl 为空 |
| 接口规模 | 200+ 〔已确认，文档站|据〕 | 130+ 个 module 〔已确认，源码目录|据〕 | 60+ 路由 〔已确认|推断〕 |

> 说明：上表的「接口路径」均来自各项目**自身文档/源码**，是这些**第三方项目**的路径，不是平台官方 API 名称。

### 1.2 网易云音乐

**项目状态（关键）**
- `Binaryify/NeteaseCloudMusicApi`：30,211 star、16,007 fork、**archived: true**、最后 push **2024-02-28**，语言字段已为空（代码被清空）。〔已确认，[GitHub API](https://api.github.com/repos/Binaryify/NeteaseCloudMusicApi)〕
- README 仅剩一行：「**保护版权,此仓库不再维护**」〔已确认，[仓库页](https://github.com/Binaryify/NeteaseCloudMusicApi)〕
- 社区维护的继任者：`NeteaseCloudMusicApiEnhanced/api-enhanced`、`NeteaseCloudMusicApiBackup` 等 fork。〔已确认，[组织页](https://github.com/NeteaseCloudMusicApiEnhanced)〕

**请求通道**〔已确认〕
- Web 端使用 `weapi`，PC/Android 端使用 `eapi`，另有 `linuxapi` 与近明文的 `api` 通道。
- 这些通道都需要平台私有签名/Cookie，且会随平台更新变化。**本报告与仓库代码不记录、不实现社区 Web 路由的签名算法或密钥，也不接入官方 OpenAPI。**
- 仓库的网页版只调用 `music.163.com` 的公开网页接口（如 `/api/cloudsearch/pc`）并使用用户自己的 Cookie，不实现社区封装层的逆向签名，也不绕过付费/会员；公开发布或商用仍需官方授权。细节边界见 [docs/NETEASE_RESEARCH.md](docs/NETEASE_RESEARCH.md)。
- 落地进展：只使用网页版，覆盖匿名搜索、详情、歌词、免费曲取流、网页二维码 Cookie 登录与歌单读写。网页版端点与歌单管理见 [docs/NETEASE_RESEARCH.md](docs/NETEASE_RESEARCH.md) 第 5、6 节。

**业务限制**〔已确认，[官方文档镜像](https://binaryify.github.io/NeteaseCloudMusicApi/)〕
- 未登录或非会员 → `/song/url` **只返回试听片段**（响应里带被截取歌曲的起止时间）。
- `/playlist/detail` 因平台限制**只返回 10 首歌**，必须再用 `/playlist/track/all` 拉全量。
- Vercel 部署必须传 `realIP` 参数（如 `&realIP=116.25.146.177`），否则地区受限。
- 部分用户反馈取到的 URL 会 **403**；社区绕法是直接用 `music.163.com/song/media/outer/url?id=` 交给 `<audio src>`。

**官方开放平台**〔已确认，[developer.music.163.com](https://developer.music.163.com/st/developer/)〕
六类接入：移动应用（与云音乐移动端交互）、**IoT 设备**（音箱/电视/手表使用云音乐 api 能力）、网易云音认证（硬件厂商）、游戏联运、**网页应用**、活动接入（JS-SDK / URL 转发）。
文档正文已可匿名读取（目录接口返回全部正文）：OpenAPI 统一域名 `openapi.music.163.com`，公共参数含 `appId`、`signType=RSA_SHA256`、`sign`、`timestamp`、`bizContent`、`device`、`accessToken`；限流示例约 50，触发返回 `-444/-445/-446`。官方 FAQ 明确个人开发者暂不支持自行接入，个人场景只能使用 `ncm-cli`。具体端点、字段、登录 token 生命周期与社区 Web 路由的差异见 [docs/NETEASE_RESEARCH.md](docs/NETEASE_RESEARCH.md)。

### 1.3 酷狗音乐

**项目状态**：`MakcRe/KuGouMusicApi` v1.6.3，MIT，1,138 star、731 fork，**pushed 2026-12-05**（三家第三方项目中**唯一仍在活跃更新**的），Node 12+。〔已确认，[GitHub API](https://api.github.com/repos/MakcRe/KuGouMusicApi)〕

**接口面**：`module/` 下 **256 个 `.js`、文档列 190 个接口**，覆盖 login（cellphone/qr/wx/openplat）、search（song/album/author/special/lyric/mv/default/complex/suggest/hot）、song_url、song_url_new、lyric、playlist_*、sheet_*、rank_*、user_cloud（云盘）、video_*、fm_*、scene_*、youth_*（概念版）、comment_*、krm_audio（加密音频）、privilege_lite。〔已确认，源码目录树〕

**签名与风控**（三家里最值得细看，因为它把「反爬对抗」写进了代码）〔已确认，[util/helper.js](https://github.com/MakcRe/KuGouMusicApi/blob/main/util/helper.js)、[util/request.js](https://github.com/MakcRe/KuGouMusicApi/blob/main/util/request.js)〕
- 签名算法：`md5(salt + sorted(k=v) + body + salt)`，32 位小写 hex。
- 盐值分三套：Web、Android 标准版、概念版(lite)；具体值不在仓库记录，运行时由外部配置注入。
- 必带设备标识：`dfid`(DeviceID)、`mid`、`uuid`、`appid`、`clientver`、`clienttime`。
- 网关 `gateway.kugou.com` + **`x-router` 头**决定后端服务（`complexsearch.kugou.com` 搜索、`trackercdn.kugou.com` 取流）。
- **SSA 二次验证**：响应带 `ssa-code` 时需重试，并生成**模拟行为指纹**（`sid`/`edt`，见 `util/generate_simulate`）。
- 云歌单（cloudlist）用 **RSA 公钥加密**，标准版/lite 各一套公钥 + appkey。
- 取流 `/v5/url`，参数 `hash`/`album_audio_id`/`quality`，`IsFreePart` 控制是否只返回**试听部分**（仅部分歌曲）。
- **Auth 版本取流链**：`/v1/user_verify` → `/v1/authorization` → `/tracker/v5/url`，先用登录 token 换用户级 `auth`，再换歌曲 `auth` / `open_time`。2026-12 用真实 VIP token 实测，第一步 `/v1/user_verify` 返回 `35005 token invalid`，未走通。

**官方开放能力**〔已确认，[open.kugou.com](https://open.kugou.com/)〕
- **曲库开放组件（open-player）**：SDK 嵌入 App，「提供接口调用、**无界面显示、仅限在线播放**」，接入方需注明「酷狗提供技术支持」，**按歌曲千次有效播放计费**。〔[文档](https://open.kugou.com/docs/open-player/)〕
- **mini酷狗**：可嵌入 Android/iOS/H5/微信小程序的迷你播放器，含搜索 API，「酷狗音乐全曲库均可以通过 mini 酷狗播放」。〔[文档](https://open.kugou.com/docs/mini-player/)〕
- **酷狗小程序**：开放「4000 万正版曲库」+ 开发框架，需提交审核。〔[文档](https://open.kugou.com/docs/mini-app/)〕
- IoT 文档中心、听歌识曲、品牌主页；版权合作 `copyrights@kugou.com`。
- 〔未能确认〕曲库开放组件是否对个人/小团队开放、千次播放单价。

### 1.4 QQ音乐

> 官方 OpenAPI 与社区 Web 路由的逐项调研见 [docs/QQ_RESEARCH.md](docs/QQ_RESEARCH.md)。

**项目状态（两套并行，质量差异明显）**
| 项目 | 协议 | Star | 最后 push | 特征 |
|---|---|---|---|---|
| `jsososo/QQMusicApi` | **GPL-3.0** | 1,637 | 2024-06-25 | Express+Axios，110 commits，**67 个未关闭 issue**；npm `qq-music-api`；端口 3300 |
| `Rain120/qq-music-api` | **MIT** | 1,145 | 2026-11-03 | **已 TypeScript 化**（Koa2），内置 **API Explorer** 调试台（`:3200/explorer`），含测试 |
〔已确认，GitHub API + [文档站](https://jsososo.github.io/QQMusicApi/)、[文档站](https://rain120.github.io/qq-music-api/)〕

**签名机制（三家里最难逆向的）**
- `util/sign.js` 把算法包成 `__sign_hash_20200305` / `__getSecuritySign`，文件尾部是一大段 Base64→int 数组的**虚拟机字节码**，运行时由解释器执行。〔已确认，[源码](https://github.com/jsososo/QQMusicApi/blob/master/util/sign.js)〕
- 网页端签名演进：`zza`(2020.03) → `zzb`(2021.07) → **`zzc`(2024.07)**，输出形如 `zzcec1b555gzqzg7laztguyjl2bu20r6x1w50c55f60`，**长度不固定、同输入同输出**；同样基于 JS-VMP 虚拟化。〔已确认，[Jixun 分析](https://jixun.uk/posts/2024/qqmusic-zzc-sign/)〕
- 命中接口：`cgi-bin/musics.fcg` 与 `musicu.fcg`，`sign` 放 URL query；`g_tk = hash33(cookie 里的 skey, 5381) & 0x7FFFFFFF`。〔已确认，[技术文](https://www.xuanlove.cn/myworks/2104.html)〕
- 另有 `ag-1` 等附加校验参数。〔已确认，Jixun 同文〕

**取流**〔已确认，[Listen1 qq.js](https://github.com/listen1/listen1_chrome_extension/blob/master/js/provider/qq.js)〕
- vkey.GetVkeyServer → `req_1.data.midurlinfo[0].purl`；用 `purl` 前 4 位判断扩展名（`.m4a`/`.flac` 等）。
- **已知降级**：源码里有一行注释「server won't response with 320kbps request, downgrade to 128kbps」，直接把 `fileType` 写死 `'128'`。
- `128k/320k` 的 vkey 前缀是 `M500`/`M800`，实际是 **MP3**；AAC/M4A 走 `C400`。格式由实际返回的 `purl`/`filename` 前缀决定，播放器仍需支持 m4a/AAC 解码。

**官方接入**〔已确认，[y.qq.com/music_developer](https://y.qq.com/music_developer/)〕
- 三块能力：登录授权、**OpenAPI**、**TME Connect 协议**。
- 授权方式 **QPlay Auth**：通过微信 / QQ / QQ音乐 App 授权，授权后合作产品可获取音乐流并做控制，或配合基础音乐服务访问在线服务与个人权益。
- 五类终端：移动应用、网站/小程序、智能硬件、车载应用、公播盒子（`radio.y.qq.com`）。
- 商务：`qmopen@tencent.com`。
- 〔未能确认〕个人开发者准入、资质要求、审核标准、免费额度/报价——入口均跳转 `#/login`。

---

## 2. 接入方式、认证机制、调用限制与稳定性

### 2.1 接入方式对照

| 维度 | 网易云 | 酷狗 | QQ音乐 |
|---|---|---|---|
| 形态 | Node.js 服务（Express），可 npm/npx/Docker/Vercel/腾讯云部署 | Node.js 服务（Express），`npm run dev`，默认端口 3000 | jsososo：Express，3300；Rain120：Koa2，3200 |
| 认证核心 | `MUSIC_U` cookie + CSRF token | `token` + `userid` + `dfid`/`mid`/`uuid` | `uin` + `qqmusic_key`/`skey`（cookie 注入） |
| 匿名可用性 | 部分接口不需要登录（搜索、歌词、详情） | 多数接口带默认设备标识即可 | 多数公开接口可匿名，取流需 cookie |
| 登录方式 | 手机号+密码/验证码、邮箱、二维码 | 手机验证码、二维码、微信、openplat | 只做 cookie 注入（jsososo 明确「暂无登录模块」） |
| 服务端要求 | Node ≥ 12；Vercel 需 `realIP` | Node ≥ 12；支持 `KUGOU_API_PROXY` 代理 | Node ≥ 7.6（Rain120 已升级） |

### 2.2 调用限制
- **没有任何一家提供公开的 QPS/日调用额度**。三套第三方服务自身**不设限流**，真正的限制来自平台侧风控。〔已确认：三个项目文档/源码中均无限流实现；推断：限制体现为封禁〕
- 实际观测到的限制形态：

| 限制类型 | 网易云 | 酷狗 | QQ音乐 |
|---|---|---|---|
| 签名校验 | weapi/eapi 双加密 | MD5 盐签名（三套盐） | zzc 签名（VM 字节码） |
| 设备指纹 | deviceId/匿名 cookie | dfid/mid/uuid + 行为指纹 sid/edt | cookie 中的 uin/skey |
| 二次验证 | — | **SSA 验证码（ssa-code）** | ag-1 等附加参数 |
| 地区限制 | `realIP` 参数 | `area_code` | 视接口 |
| 版权/会员门槛 | 未登录/非会员→**试听片段** | `IsFreePart`→**试听部分** | purl 为空 / 音质**降级** |
| IP 限频 | 有〔推断〕 | 有〔推断〕 | 有〔推断〕 |

### 2.3 稳定性与维护情况（这是选型最硬的指标）

| 项目 | 最近更新 | 状态 | 风险判断 |
|---|---|---|---|
| NeteaseCloudMusicApi | 2024-02-28 | **已归档，代码清空** | 🔴 上游已死；只能靠 fork 续命，且随时可能再被施压 |
| KuGouMusicApi | **2026-12-05** | 活跃，仅 12 个 open issue | 🟢 三家中最健康，但反爬对抗成本会持续上升（SSA/行为指纹已出现） |
| jsososo/QQMusicApi | 2024-06-25 | 半停滞，**67 个 open issue** | 🟡 签名一变就大面积失效 |
| Rain120/qq-music-api | 2026-11-03 | 现代化改造（TS + Explorer） | 🟡 有维护意愿，但同样受制于签名 |
| Listen1 | 2025-06-17 | 持续修各平台播放 | 🟡 **2017 年已被 QQ音乐 DMCA Takedown 一次** |
| LX Music | 2026-12-01 | 转入维护模式，另起 any-listen | 🟡 因版权压力主动剥离在线能力 |

关键结论：**第三方接口的「稳定性」不由项目自身决定，而由平台是否改算法/加风控决定。** 唯一的护城河是「改动能快速跟进」，而这需要持续的人力。

### 2.4 登录态与会员权益：session 到底能做什么

**先纠正一个常见误解**：登录态**不"实现" VIP**，它只是让服务端**按该账号的真实权益签发取流凭据**。权益在账号上，客户端只是把通行证递过去。三家的源码都能证明这一点〔已确认〕：

- **酷狗** `song_url_new.js`（`/v6/priv_url`）把账号凭据直接编进签名：
  ```js
  viptoken: vip_token,           // 账号 VIP token
  vip: vip_type,                 // 账号 VIP 类型
  priv_vip_type: '6',
  key: cryptoMd5(`${hash}${salt}${appid}${MID}${userid}`)
  ```
  服务端据此决定返回 128 / 320 / flac / `viper_atmos` 中的哪一档，但该接口的返回音频加密，当前无法解码。
- **QQ音乐**（Listen1 `qq.js`）是最直接的证据：`uin = '0'` 匿名请求时 `loginflag: 1`，VIP 歌曲的 `purl` 返回空字符串，代码里直接 `if (purl === '') { // vip ` 然后失败。传真实 `uin` + cookie 才会签发。
- **网易云** `/song/url/v1` 文档原话：未登录或非会员**只返回试听片段**（响应带被截取歌曲的起止时间）。

**结论**：会员权益由服务端按账号签发，但“有会员权益”不等于社区接口能取到可播放直链。2026-12 实测：酷狗账号为 VIP、扫码登录与设备注册都成功，`/v5/url` 仍被 SSA 拦截，`/v6/priv_url` 返回加密音频，Auth 链在 `/v1/user_verify` 返回 `35005`。因此本项目不能用社区路径稳定播放 VIP 曲目；非会员账号更拿不到 VIP 音质；**篡改 `vip_token` / `priv_vip_type` 属于破解技术措施，不是“实现 VIP”**。

#### 需要持久化的字段（本地）

| 平台 | 核心凭据 | 辅助字段 | 用途 |
|---|---|---|---|
| 网易云 | `MUSIC_U` | `__csrf`、`NMTID` | 登录态 + CSRF token（`__csrf` 参与 weapi 请求） |
| 酷狗 | `token`、`userid` | `dfid`、`KUGOU_API_MID`、`KUGOU_API_GUID`、`KUGOU_API_MAC`、`KUGOU_API_DEV`、`vip_token`、`vip_type`、`t1` | 设备标识参与**签名**，缺失会导致签名错误 |
| QQ音乐 | `uin`、`skey` / `qqmusic_key` | `guid` | `g_tk = hash33(skey, 5381) & 0x7FFFFFFF` 由 cookie 计算〔推断，据技术文〕 |

> 注意：酷狗的设备字段（`dfid`/`mid`/`uuid`）**必须与签名一起持久化**，否则 token 还有效但签名对不上，接口直接报签名错误——这是最容易踩的坑。

#### 本地加密存储的正确实现（以 Electron 为例）

**⚠️ 时效性要点：`safeStorage.isEncryptionAvailable()` / `encryptString()` / `decryptString()` 同步方法已废弃，Electron 46 将移除**，应改用异步版本〔已确认，[Electron breaking-changes](https://github.com/electron/electron/blob/main/docs/breaking-changes.md)〕：

```js
// 废弃写法
if (safeStorage.isEncryptionAvailable()) {
  const enc = safeStorage.encryptString('secret');
}

// 正确写法
if (await safeStorage.isAsyncEncryptionAvailable()) {
  const enc = await safeStorage.encryptStringAsync('secret');
  const { result } = await safeStorage.decryptStringAsync(enc);
}
```

底层密钥库〔已确认，[safeStorage 文档](https://github.com/electron/electron/blob/main/docs/api/safe-storage.md)〕：
- **macOS**：Keychain。**必须代码签名**，否则每次更新 macOS 可能不认同一个应用，导致 Keychain 反复弹窗。
- **Windows**：DPAPI。只能防同机其他用户，**不防同用户空间的其他程序**。
- **Linux**：org.freedesktop.portal.Secret / Secret Service / KWallet。**如果没有可用密钥库，`safeStorage.getSelectedStorageBackend()` 会返回 `basic_text`，此时用硬编码明文口令加密 = 等于没保护**，必须检测并提示用户。

**存储设计四条**
1. **一账号一文件一密钥**，多账号隔离；不要把所有 cookie 拼成一个大 JSON。
2. **只存字段，不存整条原始 cookie 字符串**，减少泄露面。
3. **过期检测**：每次启动调一次各平台的登录状态接口（网易 `/login/status`、酷狗 `/v5/login_by_token`、QQ `user/refresh`），失效则标记并**降级到匿名**（只播非 VIP 曲目），不要让播放器崩掉。
4. **绝不写日志**：cookie/token 不进 console、不进崩溃上报、不进埋点。

#### 反面示例（不要学）

`jsososo/QQMusicApi` 的 `util/globalCookie.js` 直接 `jsonFile.readFileSync('data/cookie.json')` —— **明文 JSON 落盘**。〔已确认，[源码](https://github.com/jsososo/QQMusicApi/blob/master/util/globalCookie.js)〕这是最容易泄露的做法，自用或小范围跑没问题，一旦分发就是事故。

#### 叠加后的风险变化

加入登录态**没有消除风险，只是把重心挪了**：

| 新增风险 | 说明 |
|---|---|
| 账号凭据托管 | session ≡ 账号。存本地可控；一旦上传服务端或做"账号池"，你就成了凭据保管方 |
| 多设备/并发风控 | 酷狗的 `sid`/`edt` 行为指纹、QQ 的 `guid`、三家的 `dfid`，都是为识别"非官方客户端"准备的 |
| 直链签发后不再校验身份 | CDN 只认签名。拿到 VIP 直链即可转分享——**这正是平台最忌讳的点**，也是"session 池"必然触发风控的原因 |

协议层面被违反的条款也从"抓取数据"升级为"**以非授权第三方客户端登录**"：QQ音乐 3.6.4/(12)、酷狗 5.1.9(6) 均明文禁止"通过非官方授权的第三方软件登录或使用服务"。

**分界线**

| 做法 | 判断 |
|---|---|
| 用户登录**自己的**账号，按该账号权益播放 | 🟡 技术可行但违约；个人自用风险可控，**公开分发即进入平台打击范围** |
| 做"账号池/共享会员"，多人共用一个 session | 🔴 账号共享，明确违规，必然封号 |
| 伪造/篡改 `vip_token`、`vip_type` | 🔴 破解技术措施：著作权法第 49 条 + 反法第 13 条 2 款，与上海普陀案手法同构 |
| 把用户 session 上传到服务端统一保管 | 🔴 凭据托管责任，泄露即事故 |


---

## 3. 聚合播放器的主要技术难点与兼容性问题

### 3.1 数据模型根本无法统一

| 差异点 | 网易云 | 酷狗 | QQ音乐 |
|---|---|---|---|
| 歌曲主键 | 纯数字 `id` | 32 位 `FileHash` | `songmid`（字母数字串） |
| 歌手 | `ar` 数组 | `author_name` / `singer_name` | `singer` 数组 |
| 专辑 | `al` | `album_name`、`album_id` | `album`、`albummid` |
| 音质枚举 | standard…jymaster（8 档） | 128/320/flac/flac24bit + 5 种「魔法音乐」 | 128/320/flac/ape/hires |
| 歌词 | LRC + YRC（逐字，文本方案） | **KRC（二进制加密，需专用解码）** | **QRC（加密 JSON）** |
| 音频封装 | mp3 / flac | mp3 / flac | **mp3 / m4a(AAC) / flac / ape** |

→ 必须自建一层「统一曲库模型」：`Track { source, sourceId, title, artists[], album, duration, coverUrl, qualityLevels[] }`，以及 `quality` 的**归一化枚举**（如 `128k / 320k / flac / flac24bit / hires`）+ **各适配器内部映射表**。

### 3.2 跨平台「同一首歌」匹配
国内平台普遍不暴露 ISRC。业界可行做法（LX Music 源码实证）：
1. 用「歌名 + 歌手」去目标平台搜 25 条；
2. 归一化：去空格与标点、转小写；
3. 歌手串按 `、 & ; ； / ， |` 拆分后排序重组（解决「周杰伦/费玉清」与「费玉清/周杰伦」顺序问题）；
4. **时长容差 ≤ 5 秒**；
5. 分级匹配：歌名完全相同+歌手包含 → 歌手完全相同+歌名包含 → 专辑相同+歌手包含+歌名包含，再 9 条 fallback 兜底。
〔已确认，[LX musicSdk/index.js](https://github.com/lyswhut/lx-music-desktop/blob/master/src/renderer/utils/musicSdk/index.js)〕

### 3.3 播放直链的时效性（最容易踩的坑）
- QQ 音乐的 `vkey`、网易云的 url、酷狗的 CDN 地址都是**短时效签名直链**，不能持久化。
- 必须：**每次播放前实时取流**；缓存必须带 **TTL**；播放失败自动刷新重试；刷新失败自动换源。
- 真实案例：LX Music issue #1614「关于 URL 过期无法放歌的问题」，现象是「歌曲链接获取中…→ API is not found → 换源失败」。〔已确认，[issue #1614](https://github.com/lyswhut/lx-music-desktop/issues/1614)〕
- 防盗链：多数直链校验 **Referer/UA**，需伪装成官方客户端；HLS 分片（部分平台）需额外处理。

### 3.4 其他必须处理的问题
- **登录态是三家三套 cookie**：网易云 `MUSIC_U`、QQ `qqmusic_key`/`skey`、酷狗 `token`+`userid`+`dfid`。要支持多账号并存、隔离存储、过期检测。
- **音质「静默降级」**：请求 320k 实际返回 128k；UI 必须按**返回结果**渲染，而不是按请求参数。
- **歌单跨源不可直接打开**：LX 明确「不支持跨源打开歌单」，需按源切换；网易「我喜欢」需登录且依赖 `MUSIC_U`。〔已确认，[FAQ](https://github.com/lyswhut/lx-music-desktop/blob/master/FAQ.md)〕
- **接口返回结构常变**：QQ 音乐数据格式繁琐，jsososo 项目对部分接口做了加工，并保留 `raw=1` 取原始结构。
- **服务端部署成本**：自建 API 模式要求用户自己跑 Node 服务（或 Vercel），对普通用户门槛过高。
- **移动端/桌面端差异**：Electron 可直接发请求但受 CORS 与 UA 限制；浏览器扩展天然带 cookie 但有 MV3 限制；纯 Web 端会被 CORS 与 Referer 校验拦住（需自建代理）。

### 3.5 架构模式对比（含封禁时的「爆炸半径」）

| 模式 | 代表 | 部署复杂度 | 封禁爆炸半径 | 维护成本 |
|---|---|---|---|---|
| A. 内嵌 adapter 直连 | Listen1 | 最低，装完即用 | **全站不可用**，必须发版 | 极高，持续跟算法 |
| B. 音源脚本外置 | **LX Music / any-listen** | 低（导入 .js） | **单源失效**，用户自助换源 | 低（主程序不动） |
| C. 自建 API 代理 | NeteaseCloudMusicApi | 高（自部署） | 服务端失效即全量 | 中，但**上游已归档** |
| D. 插件化（沙箱） | MusicFree / YesPlayMusic v2 | 低 | 单插件失效 | 低 |
| E. 官方授权 | 酷狗 open-player / QQ OpenAPI / 网易云 IoT | 需商务/审核 | 不适用（合法） | 低（平台维护） |

**LX Music 的边界切法值得原样借鉴**〔已确认，源码〕：
- 主程序 `api-source-info.ts` 中内置源数组被**整体注释掉**，出厂 `sources: []`；
- `musicSdk/kg/index.js` 内置搜索、榜单、歌单、歌词、封面、评论，**唯独 `getMusicUrl()` 一行转交给 `apis('kg')`**；
- `apis()` 在 `apiSource` 匹配 `/^user_api/` 时直接返回**用户脚本**注册的实现。
- 作者自述（issue #1912）：因版权压力，新项目改为「软件本身只是一个可以播放本地歌曲的播放器，没有第三方在线资源功能」。〔已确认，[issue #1912](https://github.com/lyswhut/lx-music-desktop/issues/1912)〕

**音源脚本契约**（若采用 B 模式，这是要实现的接口）〔已确认，[官方文档](https://lxmusic.toside.cn/desktop/custom-source)〕：
- 宿主注入 `globalThis.lx`：`EVENT_NAMES / on / send / request / utils`；
- 脚本必须 `send(EVENT_NAMES.inited, { sources })` 声明能力，**初始化前任何异常＝加载失败**；
- source key：`kw/kg/tx/wy/mg/local`；actions 除 `local` 外固定 `['musicUrl']`；qualitys 枚举 `128k/320k/flac/flac24bit`；
- `on(EVENT_NAMES.request, ({source, action, info}) => Promise<url>)`；
- `lx.utils` 提供 `crypto.aesEncrypt/md5/rsaEncrypt`、`zlib`、`buffer` —— 这组 API 的存在本身就说明**解密平台签名是脚本的职责，不是主程序的**。

---

## 4. 合规、授权与使用风险

### 4.1 三家官方授权路径（唯一「可商用」通道）

| 平台 | 通道 | 形态 | 计费 | 开放对象 |
|---|---|---|---|---|
| 酷狗 | **曲库开放组件 open-player** | SDK 嵌入、无界面、仅在线播放 | **按千次有效播放计费** | 〔未能确认〕个人可否 |
| 酷狗 | mini酷狗 / 酷狗小程序 | 迷你播放器 / H5、小程序 | 〔未能确认〕 | 需审核 |
| QQ音乐/TME | OpenAPI + TME Connect + QPlay Auth | 授权式取流与控制 | 〔未能确认〕需商务 | 企业签约（推断） |
| 网易云 | 开放平台（移动应用/IoT/网页应用/活动） | 交互能力、IoT api | 〔未能确认〕 | 邀请制；个人仅 `ncm-cli` |

**⚠️ 酷狗「曲库开放计划」有一个容易误读的定位**〔已确认，[官方页](https://www.kugou.com/musiclibrary_openplan/?from=pcweb)〕：
- 它确实是**面向 Android/iOS 客户端 SDK** 的（"想让你的 APP 拥有千万级正版曲库吗"、"Android和IOS客户端SDK集成播放器功能"），形态是"SDK、无界面、仅在线播放、按调用次数计费、咨询客户经理"。
- 但它列出的**应用场景是「图文内容」「视频/相册/游戏」加背景音乐**，即"给你的 App 内嵌 BGM"——**没有列出「独立音乐播放器」这一形态**。
- 因此：这是"只做客户端"唯一的干净通道，但**能否批给纯播放器，必须向客户经理确认**。〔推断：场景定位带有明确导向，纯播放器大概率需要单独谈〕

### 4.2 非官方接口的法律定性（要点与已纠错的条号）

**著作权法**〔已确认，[法条原文](https://zh.wikisource.org/zh-hant/中华人民共和国著作权法_(2020年))〕
- 复制权＝第 10 条第（五）项；信息网络传播权＝第 10 条第（十二）项。
- **技术措施**：禁止性规定在**第 49 条**（「未经权利人许可，任何组织或者个人不得故意避开或者破坏技术措施」）；**第 53 条**是法律责任条款，其第（六）项把「故意避开或破坏技术措施」列为可行政处罚、可追刑责。
- ⚠️ 注意：常见误引「第 53 条即技术措施条款」不准确，应为「第 49 条禁止 + 第 53 条第（六）项担责」。

**反不正当竞争法（条号已因 2025 修订变化，务必更新）**〔已确认，[权威转载](https://www.csrc.gov.cn/beijing/c105536/c7582544/content.shtml)〕
- 2025-06-27 第二次修订、**2025-10-15 施行**后，**互联网专条是第 13 条**（原 2019 版第 12 条），**现行第 12 条已变为商业诋毁**；一般条款仍是第 2 条。
- 第 13 条第 2 款新增直接命中本场景的表述：不得「以欺诈、胁迫、**避开或者破坏技术管理措施**等不正当方式，**获取、使用其他经营者合法持有的数据**」。

**判例**〔已确认〕
- **咪咕 v. 淘宝/阿里（虾米）**，(2021)川知民终 2116 号，四川高院：虾米以设链方式向自身 App 用户免费提供咪咕曲库歌曲，**二审撤销一审、改判构成不正当竞争**（反法第 2 条）。〔[评析](https://law.asia/milestone-unfair-competition-ruling-migu-v-taobao-alibaba/)〕
- **腾讯 v. 易联伟达（聚合盗链）**，(2016)京 73 民终 143 号，北京知产法院：采「服务器标准」，**深层链接不构成信息网络传播**，撤销一审；但明确——若有**破坏技术措施**行为，权利人仍可依技术措施条款主张，二者是不同性质的侵权。〔[评析](https://www.ciplawyer.cn/articles/122636.html)〕
- **音著协 v. 小米科技（小米音乐 App）**，北京知识产权法院终审：小米 App 内提供涉案歌曲在线播放/下载，侵害词曲作者信息网络传播权，判赔经济损失 20,000 元 + 合理开支 10,000 元。小米抗辩「App 由小米移动公司运营、歌曲由爱听公司提供、自己仅提供搜索链接服务」，**法院不予支持**，理由是其「既未提供充分证据证明涉案作品自涉案 App 跳转至第三方网站进行播放，又未提交充分证据足以证明涉案作品置于第三方网站」。〔[报道](https://tech.ifeng.com/c/7t4Mxgefpu8)〕

> **本案对"只做客户端"的定位极其关键**：它确立了一个事实审查标准——**内容是否在你的界面内直接播放**。判例说明，"我只是个客户端 / 我只是展示 / 我声称是链接服务"**不构成抗辩**，举证责任在主张方。若取流是从平台 CDN 拿到直链、在自己的播放器界面内播放，事实结构与小米案几乎一致；反之，若做成真正的"跳转唤起官方 App 播放"，才有「服务器标准」判例可援引。

**这两条合起来给出关键边界**：单纯深链未必侵权；但**破解签名/加密/设备校验**本身即违法。而三套第三方 API 库的核心功能恰恰就是破解。

**平台协议原文**〔已确认〕
- QQ音乐《用户服务协议》3.6.4 禁止「使用插件、外挂或非腾讯经授权的第三方工具/服务接入本软件和相关系统」；（10）禁止「机器人软件、蜘蛛软件、爬虫软件等任何自动程序、脚本」获取服务/内容/数据；（13）禁止「规避、破坏…安全保护等技术措施」。〔[原文](http://y.qq.com/y/static/tips/service_tips.html)〕
- 酷狗《用户协议》5.1.9（6）禁止第三方工具「登录或使用软件及服务，或者进行自动化操作」；（7）禁止「规避、破坏…安全保护等技术措施」；（10）禁止「复制、读取、采集…信息内容」。〔[原文](https://www.kugou.com/about/protocol.html)〕
- 网易云服务条款〔未能确认〕（前端渲染页，Wayback 亦为空壳）。
- robots.txt：网易云 `music.163.com/robots.txt` 对 `User-agent: *` 几乎全放行（只封 GPTBot/CCBot/ClaudeBot 等训练爬虫）；QQ音乐 `y.qq.com/robots.txt` Disallow `player`、`search`、`playlist_edit` 等。〔已确认〕
  → **注意**：robots 允许 ≠ 授权商业使用；决定性的是用户协议与反法。

**刑事边界**〔已确认〕
- 上海普陀法院案例：开发者以「破解 API 加密算法、批量获取设备身份指纹」绕过防护获取数据，获利 60 余万，构成**提供侵入计算机信息系统程序罪**，判三缓三、罚金 8 万；法院并列明破解验证码/绕过防火墙可能构成**非法获取计算机信息系统数据罪**，过量请求可构成破坏计算机信息系统罪。〔[上海法院发布](https://www.hshfy.sh.cn/shfy/web/xxnr.jsp?pa=aaWQ9MTAyMDQxNTExMCZ4aD0xJmxtZG09bG01MTkPdcssz)〕
- 该案认定「未经授权」的重要事实基础之一，正是目标 App 在**用户协议与 robots 中明确禁止抓取**。
- ⚠️ 音乐接口逆向的手法（签名算法、设备指纹、加密参数）与该案**高度同构**；差别只在是否售卖工具、是否规模化、是否牟利。

**网易云的公开施压记录**〔已确认〕
- 2024-01 网易云音乐向 Binaryify 发法律通知，称其「未经授权，通过技术手段破解绕开限制直接提供…音乐作品内容」，侵犯版权且「非法攫取用户流量构成不正当竞争」，并称「涉嫌构成侵犯著作权罪，破坏/非法入侵计算机信息系统罪及/或提供破坏/非法入侵计算机信息系统工具罪」，要求「立即下线盗链方法及内容」。项目随后清空并归档。〔[通知原文转载](https://www.landiannews.com/archives/101953.html)、[IT之家](https://www.ithome.com/0/746/942.htm)〕
- 此前 Listen1 已于 2017-11 遭 QQ音乐 DMCA Takedown。〔[DMCA 存档](https://github.com/github/dmca/blob/master/2017/2017-11-17-Listen1.md)〕

### 4.3 风险分层（对个人开发者最实用的一张表）

| 做法 | 风险等级 | 依据 |
|---|---|---|
| 只播放**自己本地**的音频文件 | 🟢 最低 | 不涉及他人作品传播 |
| 仅展示元数据（歌名/歌手）+ 用户手动粘贴歌单 | 🟡 中低 | 著作权风险低，但仍违反协议，落入反法 13 条 2 款「获取数据」射程 |
| 深链跳转官方 App 播放（不内嵌音频） | 🟡 中低 | 有「服务器标准」判例支撑；须避免商标性使用与 UI 混淆 |
| 直接取音频流在自己播放器内播放 | 🔴 高 | 协议明确禁止 + 反法 13/2 + 破解签名触技术措施条款 |
| 转存/缓存音频后对外提供 | 🔴 最高 | 直接落入信息网络传播权 |
| 售卖会员、绕过付费墙、分发破解工具 | 🔴 刑事风险区 | 对标上海普陀案 |

**合规结论**
- 🟢 **可商用**：酷狗曲库开放组件 / mini酷狗；QQ音乐 OpenAPI 签约；网易云开放平台 IoT/移动应用；纯本地播放器 + 深链。
- 🟡 **仅个人学习**：调用非官方接口做本地实验客户端；不发版、不开源分发、不商业化、不缓存音频。注意「个人学习」不是抗辩理由，只是降低被追责概率。
- 🔴 **不可做**：公开分发的三平台聚合播放器直接取流；破解签名/设备指纹；转存后对外提供；分发破解工具或教程。

---

## 5. 技术方案对比与推荐

### 5.1 方案打分（1–5，5 最好）

| 方案 | 上手难度(低=5) | 长期可维护 | 法律风险(低=5) | 用户体验 | 综合 |
|---|---|---|---|---|---|
| A 内嵌 adapter（Listen1 式） | 4 | **1** | **1** | 5 | 2.6 ❌ |
| B 音源脚本外置（LX 式） | 3 | 4 | 3 | 4 | **3.5** ✅ |
| C 自建 API 代理 | 2 | 2（网易云上游已死） | 2 | 3 | 2.3 |
| D 插件化沙箱 | 3 | 4 | 3 | 4 | **3.5** ✅ |
| E 官方授权 | 2 | 5 | 5 | 3 | **3.75** ✅（唯一可商用） |

### 5.2 推荐结论（按目标分三档）

**① 个人自用 / 学习 / 技术验证 → 推荐 B（音源脚本外置）**
- 主程序只做**播放器内核 + 本地曲库 + 统一数据模型**，不含任何平台取流代码；
- 在线能力通过「脚本注册表」接入，脚本契约照 LX（`inited` 声明能力 / `request` 返回 `musicUrl`）；
- 自带三件事：**换源**（一首歌源不可用时自动去其他源匹配）、**熔断**（连续失败的源摘除音质档）、**直链 TTL + 失败重取**；
- 好处：被封只挂一个源，主程序不用发版；且**责任边界清晰**（这是 any-listen / YesPlayMusic v2 / MusicFree 共同收敛到的形态）。

**② 要发布、要长期、要口碑 → 推荐「本地优先 + 官方通路」**
- 以**本地音乐库播放器**为产品定位（播放用户自己的文件），元数据来自开放数据源或用户手填；
- 联网能力只保留两件低风险事：**歌单文本导入/导出**、**深链唤起官方 App**；
- 若必须内置在线曲库：**谈酷狗曲库开放组件**（唯一有公开计费口径的合法通路），QQ音乐走 OpenAPI 商务，网易云走 IoT/移动应用开放平台；
- 明确不要：内置三平台取流实现、破解签名、转存音频。

**③ 不建议的任何形态**
- 公开分发的「三平台聚合直接播放」客户端（对标 Listen1 的 DMCA 与 NeteaseCloudMusicApi 的法务函）；
- 以「接口文档站」形式传播签名算法；
- 售卖会员/绕过付费墙。

### 5.3 若坚持技术验证，最小可行架构建议
```
app/
├─ core/            # 播放器内核（Web Audio / AVPlayer / ExoPlayer 抽象）
├─ library/         # 本地曲库（SQLite）+ 统一 Track 模型
├─ adapter/         # 平台适配层：只做「元数据」，不碰取流
│   ├─ netease.ts   # search / lyric / playlist（元数据）
│   ├─ kugou.ts
│   └─ qq.ts
├─ resolver/        # 取流注册表：apis(source) → 由外部脚本注入
├─ matcher/         # 跨平台同一首歌匹配（归一化标题+歌手排序+时长±5s）
└─ health/          # 每源成功率、熔断、直链 TTL
```
关键约束：`adapter/` 里**不允许出现** `song/url`、`/v5/url`、`vkey` 这类取流调用；取流只能经 `resolver/` 的注入点。

---

## 6. 信息源清单

**项目与源码（一手）**
- [Binaryify/NeteaseCloudMusicApi](https://github.com/Binaryify/NeteaseCloudMusicApi)（已归档，README 仅「保护版权」）· [文档站镜像](https://binaryify.github.io/NeteaseCloudMusicApi/)
- [MakcRe/KuGouMusicApi](https://github.com/MakcRe/KuGouMusicApi) · [文档](https://makcre.github.io/KuGouMusicApi/) · [util/helper.js](https://github.com/MakcRe/KuGouMusicApi/blob/main/util/helper.js) · [util/request.js](https://github.com/MakcRe/KuGouMusicApi/blob/main/util/request.js)
- [jsososo/QQMusicApi](https://github.com/jsososo/QQMusicApi) · [util/sign.js](https://github.com/jsososo/QQMusicApi/blob/master/util/sign.js) · [文档](https://jsososo.github.io/QQMusicApi/)
- [Rain120/qq-music-api](https://github.com/Rain120/qq-music-api) · [文档](https://rain120.github.io/qq-music-api/)
- [listen1/listen1_chrome_extension](https://github.com/listen1/listen1_chrome_extension) · [netease.js](https://github.com/listen1/listen1_chrome_extension/blob/master/js/provider/netease.js) · [qq.js](https://github.com/listen1/listen1_chrome_extension/blob/master/js/provider/qq.js)
- [lyswhut/lx-music-desktop](https://github.com/lyswhut/lx-music-desktop) · [自定义音源文档](https://lxmusic.toside.cn/desktop/custom-source) · [issue #1912](https://github.com/lyswhut/lx-music-desktop/issues/1912) · [issue #1614](https://github.com/lyswhut/lx-music-desktop/issues/1614)

**官方平台**
- [网易云开放平台](https://developer.music.163.com/st/developer/) · [QQ音乐开发者平台](https://y.qq.com/music_developer/) · [酷狗开放平台](https://open.kugou.com/) · [酷狗曲库开放组件](https://open.kugou.com/docs/open-player/) · [mini酷狗](https://open.kugou.com/docs/mini-player/)

**技术分析（第三方，用于佐证算法原理）**
- [网易云 weapi/eapi 加密分析](https://humingk.github.io/python-netease_music/)
- [QQ音乐 zzc 签名逆向](https://jixun.uk/posts/2024/qqmusic-zzc-sign/)

**法律**
- [著作权法（2020）原文](https://zh.wikisource.org/zh-hant/中华人民共和国著作权法_(2020年))
- [反不正当竞争法 2025 修订（权威转载）](https://www.csrc.gov.cn/beijing/c105536/c7582544/content.shtml)
- [咪咕 v. 淘宝/虾米 案评析](https://law.asia/milestone-unfair-competition-ruling-migu-v-taobao-alibaba/)
- [腾讯 v. 易联伟达 案评析](https://www.ciplawyer.cn/articles/122636.html)
- [上海普陀法院「提供侵入计算机信息系统程序罪」案](https://www.hshfy.sh.cn/shfy/web/xxnr.jsp?pa=aaWQ9MTAyMDQxNTExMCZ4aD0xJmxtZG09bG01MTkPdcssz)
- [QQ音乐用户服务协议](http://y.qq.com/y/static/tips/service_tips.html) · [酷狗用户协议](https://www.kugou.com/about/protocol.html)
- [网易云法律通知原文转载](https://www.landiannews.com/archives/101953.html) · [IT之家报道](https://www.ithome.com/0/746/942.htm) · [Listen1 DMCA 存档](https://github.com/github/dmca/blob/master/2017/2017-11-17-Listen1.md)

---

## 7. 明确「未能确认」清单（不作臆测）

1. 网易云开放平台的资质门槛、是否对个人开放、定价；公开 API 清单已整理到 [docs/NETEASE_RESEARCH.md](docs/NETEASE_RESEARCH.md)，但审核与商务口径仍未确认。
2. 网易云音乐《服务条款》原文（前端渲染 + Wayback 空壳）。
3. QQ音乐 OpenAPI 的接口能力边界、企业资质要求、审核标准、免费额度/报价。
4. 酷狗曲库开放组件的开通主体资格（个人可否）、千次播放单价。
5. 酷狗 robots.txt 原文。
6. 三家平台**当前的**具体 QPS/IP 限频阈值（属风控内部参数，无公开信息）。
7. 三套第三方项目**此刻**的实际可用性（签名与风控持续变化，必须自行实测）。
