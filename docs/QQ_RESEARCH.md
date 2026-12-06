# QQ音乐接口调研

> 调研日期：2026-12-05
>
> 本文只记录接口事实、适配边界与仓库差异，不记录签名算法、密钥、抓包参数或任何绕过平台限制的实现。
> 项目默认已启用 QQ 社区 Web 的搜索、详情、取流、播放校验、歌词、评论、相似歌曲、
> 歌单读写、红心、榜单、个人账号资料、手机 QQ / 微信扫码与票据续期，
> 但不实现 `zzc` / `ag-1` 签名。

## 一、调研范围与方法

### 1.1 证据来源

| 来源 | 用途 | 标记 |
|---|---|---|
| QQ音乐开发者平台 OpenAPI 文档 `developer.y.qq.com/docs/openapi` | 官方准入、公共参数、登录、命令字、字段与错误码 | 【官方】 |
| 官方示例工程 `QQMusic_Innovation_QPlay_OpenAPI_Demo` | 官方请求封装与参数形态 | 【官方】 |
| `L-1124/QQMusicApi`（Python，2026-11 仍在更新） | 社区 Web/App 路由、参数、返回结构、近期实测结论 | 【社区】 |
| `Rain120/qq-music-api`（TypeScript，2026 年仍在更新） | 社区路由与旧接口实现 | 【社区】 |
| `sansenjian/QQMusicApi`（TypeScript，2026 年仍在更新） | 社区路由、vkey 与凭据字段 | 【社区】 |
| `jsososo/QQMusicApi`（Node.js，2022 停更） | 旧接口与 vkey 文件名历史写法 | 【社区】 |
| `Listen1/listen1_chrome_extension`（2025-06） | 播放器侧最小可用实现与降级行为 | 【社区】 |
| `Yyyangshenghao/simple-music` 的 QQ 接口记录 | 2026-08/10 的真实请求验证与失败分类 | 【社区】 |
| 本仓库 `crates/music-adapter/src/qq/` | 当前 QQ 适配层的实现状态 | 【仓库】 |

### 1.2 官方文档的读取方式

官方文档站是 SPA，直接抓页面只能拿到导航壳。正文是同一目录下的静态 Markdown，可匿名读取：

```bash
curl -L 'https://developer.y.qq.com/static/docs/OpenAPI/_sidebar.md'
curl -L 'https://developer.y.qq.com/static/docs/OpenAPI/overview.md'
curl -L 'https://developer.y.qq.com/static/docs/OpenAPI/convention.md'
curl -L 'https://developer.y.qq.com/static/docs/OpenAPI/login.md'
curl -L 'https://developer.y.qq.com/static/docs/OpenAPI/feature/song.md'
curl -L 'https://developer.y.qq.com/static/docs/OpenAPI/feature/search.md'
curl -L 'https://developer.y.qq.com/static/docs/OpenAPI/feature/playlist.md'
```

文档入口：<https://developer.y.qq.com/docs/openapi>

这些地址只用于读取公开文档，不是业务 API。

### 1.3 调研路径

1. 从 QQ音乐开发者平台入口找到 OpenAPI 文档，确认它不是普通 REST 文档，而是按命令字组织的 RPC 文档。
2. 从 SPA 的静态目录拉取 `_sidebar.md`，再按目录逐篇读取 `overview`、`convention`、`login` 和 `feature/*`。
3. 提取每篇文档的命令字、公共参数、返回码、音质字段和限制，形成官方能力清单。
4. 用社区仓库对照 Web/App 路由、搜索分类码、vkey 文件名、凭据字段和近期实测结论。
5. 最后对照本仓库 `crates/music-adapter/src/qq/`，记录调研与真实实现的差异。

### 1.4 结论摘要

1. **QQ音乐存在两套完全不同的接口体系。**
   - 官方 OpenAPI：面向商务合作方，域名 `qplaycloud.y.qq.com`，使用 `app_id`、`app_key`、登录票据和 `X-QYOPI-Sign`。
   - 社区 Web/App 路由：第三方项目对网页端/客户端接口的封装，走 `u.y.qq.com/cgi-bin/musicu.fcg`，依赖 Cookie 登录态。
2. **官方 OpenAPI 暂不支持个人开发者申请接入。** 官方原文要求联系 Q 音商务、注册企业开发者账号、创建 OpenAPI 应用并审核。个人自用场景实际上只能走社区路由，或只做本地文件播放。
3. **搜索有三套互不兼容的分类码。** 官方 `fcg_music_custom_search.fcg`、旧 Web 族 `client_search_cp`、新 Web 族 `SearchCgiService/DoSearchForQQMusicDesktop` 的 `t/search_type` 含义不同，不能混用。
4. **vkey 文件名不是永远重复 songmid。** 无 `media_mid` 时是 `M500{songmid}{songmid}.mp3`；有 `media_mid` 时社区新实现使用 `M500{media_mid}.mp3`。旧实现还有 `M500{songmid}{media_mid}.mp3` 的写法，接入前必须实测。
5. **`purl` 为空表示无权限，不是错误码。** VIP、无版权、未登录、地区限制都可能表现为空字符串；必须显式判断，再决定换源或提示登录。
6. **128k/320k 不是一律 AAC。** `M500` 是 128k MP3，`M800` 是 320k MP3，`C400` 才是 AAC/M4A。实际格式应按返回的 `purl`/`filename` 前缀判断；请求 320k 还可能被静默降级为 128k。
7. **官方不提供评论、弹幕、歌词海报等 UGC。** 评论只能走社区 H5/`musicu.fcg` 路由，且写操作需要登录态，部分还要求签名通道。
8. **官方播放链接有效期为 24 小时，且禁止服务端缓存链接和播放文件。** 社区 vkey 链接同样是短时效签名，不能持久化。
9. **社区签名已从 `zza` 演进到 `zzb`、`zzc`，部分写接口还叠加 `ag-1` 加密通道。** 本项目不实现、不记录、不分发这些签名逻辑。
10. **仓库对外分类码沿用新族，live 搜索走综合通道。**
    `search.rs` 保留 `search_type=0/1/2/3/4/7` 作为能力展示与参数映射；
    `live/search.rs` 使用 `music.adaptor.SearchAdaptor/do_search_v2`
    一次取回各分类 section，再按 `item_song / singer / item_album /
    item_songlist / item_mv` 归类，不再混用旧族 `client_search_cp`。

---

## 二、官方 OpenAPI

### 2.1 准入与产品定位

【官方】`overview.md` 的接入流程：

1. 联系 Q 音商务获取申请链接；
2. 注册开发者账号并创建【OpenAPI】应用；
3. 应用审核通过后获取 `app_id` 和 `app_key`；
4. 开发完成后联系 Q 音侧验收。

官方原文明确：**“暂不支持个人开发者申请接入。”**

官方 OpenAPI 面向车机、音箱、电视、合作 App 等场景，能力包括搜索、歌曲详情与播放、歌单、榜单、专辑、歌手、推荐、MV、电台、长音频、最近播放、热词和监控上报。

### 2.2 域名与请求形态

【官方】正式域名以 `convention.md` 为准：

| 区域 | 域名 |
|---|---|
| 主域名 | `https://qplaycloud.y.qq.com/rpc_proxy/fcgi-bin/music_open_api.fcg` |
| 深圳中心 | `https://opensz.music.qq.com/rpc_proxy/fcgi-bin/music_open_api.fcg` |
| 上海中心 | `https://opensh.music.qq.com/rpc_proxy/fcgi-bin/music_open_api.fcg` |

文档里的示例仍会出现 `openrpc.music.qq.com` 和把 `app_key`、`sign` 直接放 URL 的旧写法。实际接入应以 `convention.md` 的正式域名、公共参数和 Header 签名为准。

所有请求均为 JSON，支持 HTTP GET 与 POST。公共参数：

| 参数 | 含义 |
|---|---|
| `app_id` | 平台分配的应用标识 |
| `timestamp` | 秒级 Unix 时间戳，服务端校验有效性 |
| `device_id` | 设备 ID，同一设备保持不变 |
| `client_ip` | 真实客户端 IP，获取歌曲信息时需要 |
| 登录参数 | 需登录的接口携带 `login_type` 与用户票据 |

【官方】签名约定：

- GET 对请求 URL 中的参数串拼接 cookie 后计算签名；POST 对原始 JSON body 拼接 cookie 后计算。
- 使用 `app_key` 作为密钥做 HMAC-SHA256，结果转小写十六进制，放入请求头 `X-QYOPI-Sign`。
- `app_key` 不得公开，不能固定写死在客户端，必须支持替换。

本仓库不落地官方签名实现；以上只用于说明接入边界。

### 2.3 公共返回码

| 返回码 | 说明 |
|---|---|
| `0` | 成功 |
| `10101` | 接口输入参数不合法 |
| `10200` | 无访问接口权限 |
| `10201` | 访问接口的 IP 受限 |
| `10202` | 请求鉴权服务出错 |
| `10203` | 请求鉴权签名不合法 |
| `10204` | 请求频率限制 |
| `10700` | 登录方式不支持 |
| `10701` | 该接口必须登录后才能使用 |
| `10800` | 获取 OPI 付费会员信息失败 |
| `11100` | 联合登录下，用户登录方式不支持 |
| `11101` | 联合登录下，设备登录方式不支持 |
| `11102` | 联合登录下，用户登录校验失败 |
| `11103` | 联合登录下，用户互联登录校验失败 |
| `11104` | 联合登录下，微信用户互联登录校验失败 |
| `11105` | 联合登录下，设备登录校验失败 |
| `11106` | 联合登录下，设备或用户需要有登录 |
| `11107` | 联合登录下，接口不支持仅设备登录 |
| `11108` | 联合登录下，QQ音乐登录票据校验失败 |
| `11109` | QQ音乐登录票据已过期，需刷新票据或重新登录 |

### 2.4 登录与票据

【官方】`login_type` 取值：

| 值 | 含义 |
|---|---|
| `5` | 用户与硬件联合登录 |
| `6` | 用户使用 QQ音乐登录态登录 |
| `7` | 第三方登录态登录 |

`login_type=6` 需要：

| 参数 | 含义 |
|---|---|
| `qqmusic_open_appid` | 接入方业务标识，通常与 `app_id` 相同 |
| `qqmusic_open_id` | 已登录用户身份标识 |
| `qqmusic_access_token` | 用户接入令牌 |

扫码授权流程：

1. `fcg_music_custom_sdk_get_qr_code.fcg` 获取二维码字符串；
2. 用户用 QQ音乐 / QQ / 微信扫码并授权；
3. `fcg_music_custom_qrcode_auth_poll.fcg` 轮询授权结果；
4. `fcg_music_oauth_get_accesstoken.fcg` 用 Code 换取用户票据。

有效期：

- 二维码默认 10 分钟；
- `access_token` 固定 24 小时；
- `refresh_token` 默认 30 天，最大 365 天；
- 音乐票据 `music_key` 为 1 天，`opi_device_key` 为 30 天。

### 2.5 官方功能与命令字

#### 搜索

| 能力 | 命令字 |
|---|---|
| 歌曲 / 歌单 / 专辑 / MV / 电台搜索 | `fcg_music_custom_search.fcg` |
| 搜索提示 | `fcg_music_custom_get_smartbox.fcg` |
| 歌单搜索 | `fcg_songlist_search.fcg` |
| 歌词搜索 | `fcg_lyric_search.fcg` |
| 歌手搜索 / 歌手列表 | `fcg_music_custom_query_singer_list.fcg` |

官方搜索 `t`：

| `t` | 类型 |
|---|---|
| `0` | 单曲 |
| `3` | 歌单 |
| `8` | 专辑 |
| `12` | MV |
| `15` | 电台 |

**歌手没有搜索类型码**，必须走独立的歌手接口。

#### 歌曲

| 能力 | 命令字 |
|---|---|
| 批量歌曲详情 / 播放地址 | `fcg_music_custom_get_song_info_batch.fcg` |
| 新歌 | `fcg_music_custom_get_new_track.fcg` |
| 歌词 | `fcg_music_custom_get_lyric.fcg` |
| 其他版本歌曲 | `fcg_music_get_other_version_songs.fcg` |
| 歌曲 MIR 详情 | `fcg_music_custom_get_mir_detail.fcg` |

批量详情限制：

- `song_mid` 与 `song_id` 必传其一；
- 多个值用英文逗号分隔；
- 单次上限 50。

播放字段：

| 字段 | 品质 |
|---|---|
| `song_play_url` | 流畅 |
| `song_play_url_standard` | 标准 |
| `song_play_url_hq` | 高品质 |
| `song_play_url_sq` | 无损 |
| `song_play_url_dolby` | 杜比 |
| `song_play_url_xq` | Hi-Res |
| `song_play_url_pq` | 臻品全景声 |
| `song_play_url_accom` | 伴唱 |

【官方】播放链接有效期为 24 小时；播放 URL 必须支持 302 重定向；不允许在服务端缓存播放链接和播放文件；客户端除必要缓存外也不能下载。

#### 歌单

| 能力 | 命令字 |
|---|---|
| 创建 / 删除歌单 | `fcg_music_custom_oper_songlist.fcg` |
| 歌单歌曲列表 | `fcg_music_custom_get_songlist_detail.fcg` |
| 用户自建歌单 | `fcg_music_custom_get_songlist_self.fcg` |
| 歌单广场操作 | `fcg_music_custom_oper_songlist_square.fcg` |
| 歌单加歌 / 删歌 | `fcg_music_custom_oper_song_of_songlist.fcg` |
| “我喜欢”加歌 / 删歌 | `fcg_music_custom_oper_song_of_mylike_songlist.fcg` |
| 歌单元信息 | `fcg_music_custom_get_songlist_meta.fcg` |

#### 榜单

| 能力 | 命令字 |
|---|---|
| 榜单列表 | `fcg_music_custom_get_toplist.fcg` |
| 榜单详情 | `fcg_music_custom_get_toplist_info.fcg` |

#### 专辑

| 能力 | 命令字 |
|---|---|
| 专辑详情 | `fcg_music_custom_get_album_detail.fcg` |
| 收藏专辑列表 | `fcg_get_fav_album_list.fcg` |
| 收藏 / 取消收藏专辑 | `fcg_fav_album_opt.fcg` |
| 新专辑地区 | `fcg_music_custom_get_new_album_area.fcg` |
| 新专辑列表 | `fcg_music_custom_get_new_album.fcg` |
| 购买记录 | `fcg_music_custom_buy_record.fcg` |

#### 歌手

| 能力 | 命令字 |
|---|---|
| 歌手详情 | `fcg_music_custom_get_singer_info.fcg` |
| 歌手列表 | `fcg_music_custom_get_singer_list.fcg` |
| 歌手专辑 | `fcg_music_custom_get_singer_album.fcg` |
| 收藏 / 取消收藏歌手 | `fcg_music_custom_fav_singer.fcg` |
| 收藏歌手列表 | `fcg_music_custom_get_fav_singerlist.fcg` |

#### 推荐 / 电台 / 最近播放 / 热词

| 能力 | 命令字 |
|---|---|
| 推荐歌曲 | `fcg_music_custom_rc_songs.fcg` |
| 个性化电台 | `fcg_music_custom_individual_radio.fcg` |
| 相似歌曲 | `fcg_music_custom_get_similar_song.fcg` |
| 首页歌单 | `fcg_music_custom_homepage_song_list.fcg` |
| 电台列表 | `fcg_music_custom_get_radio_list.fcg` |
| 电台歌曲列表 | `fcg_music_custom_get_radio_songlist.fcg` |
| 最近播放 | `fcg_music_custom_get_play_recently.fcg` |
| 上报最近播放 | `fcg_music_custom_report_play_recently.fcg` |
| 删除最近播放 | `fcg_music_custom_delete_play_recently.fcg` |
| 热词 | `fcg_music_custom_get_hotkeylist.fcg` |

#### MV

| 能力 | 命令字 |
|---|---|
| MV 榜单 | `fcg_music_custom_get_mv_toplist.fcg` |
| MV 信息 | `fcg_music_custom_get_mv_info.fcg` |
| 收藏 / 取消收藏 MV | `fcg_music_custom_fav_mv.fcg` |
| 收藏 MV 列表 | `fcg_music_custom_list_my_fav_mvs.fcg` |

#### 工具与监控

| 能力 | 命令字 |
|---|---|
| 文件 URL | `fcg_music_file_url.fcg` |
| CDN URL | `fcg_get_cdn_urls.fcg` |
| 听歌流水上报 | `fcg_music_monitor_song_listen.fcg` |
| CGI 访问上报 | `fcg_music_monitor_cgi_access_ret.fcg` |

监控上报域名为 `https://stat.y.qq.com/open/fcgi-bin/music_monitor_api.fcg`。

官方文档还包含会员、长音频、运营专区、商业化、暗账号等能力；这些不属于当前播放器核心，本文不展开。

### 2.6 官方 OpenAPI 的边界

【官方】`other.md` 明确：

- 不提供弹幕、歌词海报、评论等 UGC 相关内容；
- 不提供下载；
- 特殊情况需要缓存时，必须按 `song_mid` 一一匹配，登录态变化要清理，缓存不超过 2GB；
- 电台、分类、除收藏歌曲和取消收藏歌曲以外的写操作属于“风险类接口”，可能随时下线；
- 歌词只返回 `song_lyric` 文本（LRC），未提供社区 QRC 逐字歌词。

---

## 三、社区 Web / App 路由

### 3.1 来源与维护状态

| 项目 | 语言 | 观察到的状态 |
|---|---|---|
| `L-1124/QQMusicApi` | Python | 2026-11 仍在更新，当前参数与实测记录最完整 |
| `Rain120/qq-music-api` | TypeScript | 2026 年仍有提交，旧路由较多 |
| `sansenjian/QQMusicApi` | TypeScript | 2026 年仍在维护，vkey 与凭据字段清晰 |
| `jsososo/QQMusicApi` | Node.js | 2022-07 停更，只能作为历史参考 |
| `Listen1/listen1_chrome_extension` | JavaScript | 2025-06 更新，播放器侧最小实现 |

社区实现只能证明“曾经可用”，不能证明“当前可用”。接入前必须用真实请求验证。

### 3.2 网关与统一信封

【社区】主网关：

```text
POST https://u.y.qq.com/cgi-bin/musicu.fcg
Referer: https://y.qq.com/
```

统一信封：

```json
{
  "comm": {
    "ct": 24,
    "cv": 4747474,
    "platform": "yqq.json",
    "uin": "0",
    "g_tk": 5381,
    "g_tk_new_20200303": 5381,
    "format": "json",
    "inCharset": "utf-8",
    "outCharset": "utf-8",
    "notice": 0,
    "need_new_code": 1
  },
  "req_0": {
    "module": "<module>",
    "method": "<method>",
    "param": {}
  }
}
```

注意事项：

- 少量旧接口仍走 `c.y.qq.com` / `i.y.qq.com` 的独立 fcgi；
- 受限接口可能改走 `u6.y.qq.com/cgi-bin/musics.fcg`，并带 `sign` 与 `encoding=ag-1`；
- `comm` 的 `ct/cv` 会随 Web 版本变化，不能假定固定值；
- 登录请求把 `comm.uin` 换成账号 UIN，并可补 `comm.authst`。

### 3.3 搜索：三套分类码

#### 旧 Web 族：`client_search_cp`

```text
https://c.y.qq.com/soso/fcgi-bin/client_search_cp
```

常用参数：`w`、`p`、`n`、`t`、`format=json`、`cr=1`、`g_tk=5381`。

| `t` | 类型 |
|---|---|
| `0` | 单曲 |
| `2` | 歌单 |
| `7` | 歌词 |
| `8` | 专辑 |
| `9` | 歌手 |
| `12` | MV |

#### 新 Web 族：`SearchCgiService/DoSearchForQQMusicDesktop`

```json
{
  "music.search.SearchCgiService": {
    "module": "music.search.SearchCgiService",
    "method": "DoSearchForQQMusicDesktop",
    "param": {
      "search_type": 0,
      "query": "周杰伦",
      "page_num": 1,
      "num_per_page": 20
    }
  }
}
```

关键差异：

- 信封 key 必须与 module 名同名；
- 当前 Web 通道下不要带顶层 `comm`，否则可能返回空数据；
- 参数是 `query` / `page_num` / `num_per_page`，不是 `w` / `p` / `n`。

| `search_type` | 类型 |
|---|---|
| `0` | 单曲 |
| `1` | 歌手 |
| `2` | 专辑 |
| `3` | 歌单 |
| `4` | MV |
| `7` | 歌词 |
| `8` | 用户 |
| `10` | 彩铃 |
| `15` | 节目专辑 |
| `18` | 节目 |

#### 当前综合搜索通道：`SearchAdaptor/do_search_v2`

【社区】`L-1124/QQMusicApi` 当前把类型搜索切到 Android 的
`SearchCgiService/DoSearchForQQMusicMobile`，综合搜索使用：

```json
{
  "music.adaptor.SearchAdaptor": {
    "module": "music.adaptor.SearchAdaptor",
    "method": "do_search_v2",
    "param": {
      "searchid": "<18 位数字>",
      "search_type": 100,
      "query": "周杰伦",
      "page_num": 20,
      "page_id": 1,
      "highlight": false,
      "grp": true
    }
  }
}
```

【仓库实测】当前 Web 出口下，`DoSearchForQQMusicDesktop` 容易返回
`code=2001` 且 `sum=0`；同一出口改用 `SearchAdaptor/do_search_v2`
能返回真实数据。响应 `data.body` 包含：

| section | 分类 |
|---|---|
| `item_song.items` | 单曲 |
| `singer.items` | 歌手 |
| `item_album.items` | 专辑 |
| `item_songlist.items` | 歌单 |
| `item_mv.items` | MV |

综合搜索固定 `search_type=100`，分类由 section 决定。仓库因此不再把
`0/1/2/3/4` 分类码混发进 live 请求；这些码只用于 `CATEGORIES` 展示与
参数构造。真实响应中的 `title` 可能为 `null`，MV 还可能同时带
`id`/`vid`、`name`/`mvname`，DTO 已按实际字段拆分并兼容。

#### 官方 OpenAPI

见 2.5 节：`t=0/3/8/12/15`，歌手独立接口。

#### 三套对照

| 统一分类 | 旧 Web `client_search_cp` | 新 Web `search_type` | 官方 `t` |
|---|---|---|---|
| 单曲 | `0` | `0` | `0` |
| 歌单 | `2` | `3` | `3` |
| 歌词 | `7` | `7` | 独立 `fcg_lyric_search.fcg` |
| 专辑 | `8` | `2` | `8` |
| 歌手 | `9` | `1` | 独立 `fcg_music_custom_query_singer_list.fcg` |
| MV | `12` | `4` | `12` |
| 电台 | 无统一分类 | 无统一分类 | `15` |

### 3.4 歌曲详情

【社区】常用路由：

```text
module: music.pf_song_detail_svr
method: get_song_detail_yqq
param:  { "song_mid": "<songmid>" }
```

返回包含歌曲基本信息、歌手、专辑、时长、`media_mid`、数字 `song_id`、`song_type`、封面等字段。

真实接入时要注意：

- `songmid` 是字母数字串，不是数字 ID；
- 数字 `song_id` 用于评论、相似歌曲、写歌单等接口；
- `media_mid` 用于拼接 vkey 文件名，不能丢；
- 不同接口返回的字段命名不统一，`songmid` / `song_mid` / `mid` 可能混用。

### 3.5 取流与 vkey

【社区】常用路由：

```text
module: vkey.GetVkeyServer
method: CgiGetVkey
端点:   https://u.y.qq.com/cgi-bin/musicu.fcg
```

请求体关键字段：

```json
{
  "req_0": {
    "module": "vkey.GetVkeyServer",
    "method": "CgiGetVkey",
    "param": {
      "filename": ["M500<mid><mid>.mp3"],
      "guid": "<device-guid>",
      "songmid": ["<songmid>"],
      "songtype": [0],
      "uin": "<uin>",
      "loginflag": 1,
      "platform": "20"
    }
  },
  "comm": {
    "uin": "<uin>",
    "format": "json",
    "ct": 24,
    "cv": 0
  }
}
```

`filename`、`songmid`、`songtype` 都是数组，不是单个字符串。

文件名规则：

| 条件 | 现代社区写法 |
|---|---|
| 无 `media_mid` | `{fileType}{songmid}{songmid}{ext}` |
| 有 `media_mid` | `{fileType}{media_mid}{ext}` |

旧实现还存在 `{fileType}{songmid}{mediaId}{ext}`（`mediaId` 默认等于 `songmid`）的写法。两种写法在社区都能找到，真实接入必须用同一首歌分别验证，不能只凭源码下结论。

音质前缀：

| 前缀 | 容器 / 码率 | 说明 |
|---|---|---|
| `M500` | MP3 128k | 最常用 |
| `M800` | MP3 320k | 可能被静默降级为 128k |
| `C400` | AAC / M4A ~96k | 不是 128k MP3 |
| `C600` | AAC / M4A ~192k | 社区常见 |
| `F000` | FLAC | 无损 |
| `A000` | APE | 无损 |
| `RS01` | Hi-Res FLAC | 需要账号权限 |
| `AI00` | 臻品母带 | 需要账号权限 |
| `O800` | OGG 320k | 社区常见 |

返回处理：

- `req_0.data.midurlinfo[0].purl` 为空字符串 = 无权限 / 无版权 / VIP / 未登录；
- 完整 URL 为 `sip[0] + purl`；
- 实际格式看 `purl` 或 `midurlinfo[].filename` 的前缀，不要只看请求的 `fileType`；
- 请求 320k 可能返回 128k，UI 必须按实际返回渲染；
- `vkey` 是短时效签名，不能持久化，缓存必须带 TTL。

### 3.6 歌词

【社区】新路由：

```text
module: music.musichallSong.PlayLyricInfo
method: GetPlayLyricInfo
param:  { "songMid": "<songmid>", "crypt": 1, "qrc": 0, "trans": 0, "roma": 0 }
```

旧兜底：

```text
https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg
参数: songmid、g_tk=5381、format=json、nobase64=1
```

结论：

- LRC 与翻译歌词可用；
- QRC 逐字歌词是社区私有加密格式，不在本项目实现范围；
- 官方 OpenAPI 只提供 `song_lyric` 文本，不提供 QRC。

### 3.7 歌单

【社区】新路由：

```text
module: music.srfDissInfo.DissInfo
method: CgiGetDiss
param:  { "disstid": <歌单ID>, "dirid": 0, "num": 10, "page": 1 }
```

要点：

- “我喜欢”歌单的 `dirid` 固定为 `201`；
- 单次返回数量有限，全量必须翻页或循环请求；
- 旧路由 `fcg_ucc_getcdinfo_byids_cp.fcg` 仍被部分项目使用，但已不适合作为唯一路径；
- 歌单详情里的 `creator`、`dirinfo`、`vec_tagid` 等字段形状会变化，不能按固定结构硬解析。

本仓库实现：

- 普通歌单：`disstid=<tid>&dirid=0`；
- “我喜欢”：`disstid=0&dirid=201`，登录态补 `enc_host_uin`；
- 按 `song_begin/song_num` 循环，默认每页 100，直到 `hasmore=0` 或达到总数；
- 对外 `Playlist.playlist_id`：普通歌单用 `tid`，“我喜欢”固定为 `201`。
- 写操作不能直接使用公开 `tid`：先通过 `GetPlaylistByUin` 或
  `CgiGetDiss.dirinfo.dirid` 解析内部 `dirId`，解析不到时回退旧版
  `fcg_ucc_getcdinfo_byids_cp.fcg`，仍失败则明确报错。

### 3.8 榜单

【社区】新路由：

```text
module: music.musicToplist.Toplist
method: GetAll        // 榜单分类
method: GetDetail     // 榜单详情
param:  { "topId": <id>, "offset": 0, "num": 10 }
```

旧路由：

```text
https://c.y.qq.com/v8/fcg-bin/fcg_myqq_toplist.fcg
```

要点：

- `topId` 是数字；
- `offset` / `num` 分页；
- 不要使用已废弃的 `/top/list` 思维套 QQ 接口。

本仓库实现：

- `GetAll` 取榜单分类，`GetDetail` 取榜单曲目；
- 对外 ID 固定为 `top:<topId>`，例如 `top:26`；
- 榜单可读、可加入播放队列，但拒绝编辑、删除、加删曲目和收藏等写操作；
- `playlist toplist -p qq`、`playlist show -p qq top:26` 与
  `playlist tracks -p qq top:26` 共用普通歌单的详情与曲目渲染。

### 3.9 专辑与歌手

【社区】专辑：

```text
module: music.musichallAlbum.AlbumInfoServer
method: GetAlbumDetail

module: music.musichallAlbum.AlbumSongList
method: GetAlbumSongList
param:  { "albumMid": "<albummid>", "begin": 0, "num": 20 }
```

【社区】歌手：

```text
module: music.musichallSinger.SingerInfoInter
method: GetSingerDetail

module: musichall.song_list_server
method: GetSingerSongList

module: music.musichallAlbum.AlbumListServer
method: GetAlbumList

module: music.SimilarSingerSvr
method: GetSimilarSingerList
```

要点：

- 歌手主键是 `singerMid`，不是数字 ID；
- 歌手搜索走 `search_type=1`（新族）或 `t=9`（旧族）；
- 专辑封面用 `albummid` 拼 `https://y.gtimg.cn/music/photo_new/T002R300x300M000{albummid}.jpg` 一类地址。

### 3.10 推荐、电台与相似内容

| 能力 | 路由 |
|---|---|
| 每日 30 首 / 主页推荐 | `music.recommend.RecommendFeed/get_recommend_feed` |
| 猜你喜欢 | `music.radioProxy.MbTrackRadioSvr/get_radio_track` |
| 私人雷达 | `music.recommend.TrackRelationServer/GetRadarSong` |
| 相似歌曲 | `music.recommend.TrackRelationServer/GetSimilarSongs` |
| 相关歌单 | `music.recommend.TrackRelationServer/GetRelatedPlaylist` |
| 推荐歌单 | `music.playlist.PlaylistSquare/GetRecommendFeed` |
| 推荐新歌 | `newsong.NewSongServer/get_new_song_info` |

要点：

- 相似歌曲、相关歌单、雷达的种子是数字 `songid`，不是 `songmid`；
- 每日 30 首不是直接返回 30 首歌，而是返回卡片/动态歌单，再走 `CgiGetDiss` 读取；
- 推荐接口常需要登录态，匿名结果可能为空或受限。

### 3.11 评论

【官方】不提供评论。

【社区】旧 H5 路由：

```text
https://c.y.qq.com/base/fcgi-bin/fcg_global_comment_h5.fcg
参数: topid、biztype、pagenum、pagesize、cmd、reqtype、lasthotcommentid
```

新 `musicu.fcg` 路由：

```text
module: music.globalComment.CommentRead
method: GetHotCommentList / GetNewCommentList / GetRecCommentList

module: music.globalComment.CommentCountSrv
method: GetCmCount

module: music.globalComment.CommentWriteServer
method: AddComment
```

`CommentWriteServer/AddComment` 走签名写通道，本项目不实现 `zzc` / `ag-1`；
实际写操作使用上面的旧版 H5 GET。

要点：

- 旧 H5 路由的 `topid` 必须是数字 `songId`，不是 `songmid`；
- `biztype`：`1` 歌曲、`2` 专辑、`3` 歌单、`4` 榜单、`5` MV；
- 发评论：`fcg_global_comment_h5.fcg`，`cmd=1`、`reqtype=2`、`biztype=1`、
  `topid=<数字 song_id>`、`content=<正文>`，返回 `newcommentid`；
- 删除评论：同端点 `cmd=3`、`commentid=<评论 ID>`；
- 点赞 / 取消赞：`fcg_global_comment_praise_h5.fcg`，`cmd=1` / `2`；
- 写评论需要登录态；旧 H5 路由不需要 `zzc` / `ag-1` 签名，`code=1000` 按未登录处理；
- 评论属于 UGC，官方 OpenAPI 不覆盖。

### 3.12 登录凭据与设备标识

| 字段 | 作用 |
|---|---|
| `uin` | QQ 账号标识 |
| `wxuin` | 微信登录场景的账号标识 |
| `qm_keyst` / `qqmusic_key` | 核心音乐登录态 |
| `skey` | QQ 登录态，用于计算 `g_tk` |
| `euin` | 加密后的 UIN，部分用户主页/歌单接口使用 |
| `tmeLoginType` | 登录方式标识 |
| `guid` | 设备标识 |
| `authst` | 部分取流/写接口的播放或登录票据 |
| `musicid` / `str_musicid` | 微信登录的数字账号标识；续期时优先 |
| `openid` / `unionid` | 微信/联合登录身份 |
| `refresh_token` / `refresh_key` | 微信续期材料 |
| `access_token` | 联合登录访问令牌 |
| `expired_at` | 上游返回的票据过期时间 |

`g_tk` 由 `skey` 计算：`hash33(skey, 5381) & 0x7FFFFFFF`。匿名请求常用 `g_tk=5381`。

凭据纪律：

- 不进日志、不进埋点、不进错误信息；
- 不写入公开文档或测试快照；
- 多账号必须隔离存储；
- 过期后先尝试续期一次；失败则明确要求重新登录或重新导入 Cookie，
  不静默切换到其他账号，也不把失败伪装成匿名成功。

### 3.13 个人账号

【社区】账号资料与会员：

```text
module: music.UserInfo.userInfoServer
method: GetLoginUserInfo
用途:   昵称、头像、基础资料

module: VipLogin.VipLoginInter
method: vip_login_base
用途:   会员状态、音质权益

module: music.concern.RelationList
method: GetFollowSingerList
param:  { "HostUin": "<euin>", "From": 0, "Size": 10 }
用途:   关注歌手总数
```

要点：

- `GetLoginUserInfo` 只返回资料，不含 VIP 字段；
- 会员状态要看 `vip_login_base` 的 `identity.vip` / `HugeVip` / `svip`；
- 关注歌手接口的 `HostUin` 优先传 Cookie 里的 `euin`，缺失时再退回数字 UIN；
- 歌单数来自 `GetPlaylistByUin` 的 `total`，“我喜欢”曲目数来自 `dirId=201` 的 `songNum`。

本仓库把以上结果聚合成统一 `Account`，CLI 命令为 `music account qq`。

### 3.14 签名演进

【社区】观察到三代 Web 签名：

| 代际 | 时间 | 形态 |
|---|---|---|
| `zza` | 2020-03 | 旧 Web 请求签名 |
| `zzb` | 2021-07 | 更新后的 Web 请求签名 |
| `zzc` | 2024-07 | 当前 Web 签名，JS 虚拟机字节码 |

部分接口还使用 `u6.y.qq.com/cgi-bin/musics.fcg` + `sign` + `encoding=ag-1` 的加密通道，典型场景是红心/歌单写操作。

本项目的边界：

- 不实现 `zza` / `zzb` / `zzc`；
- 不记录字节码、密钥、盐值或抓包参数；
- 不实现 `ag-1` 加解密；
- 只读接口优先选择当前无需签名的 `musicu.fcg` 通道，并在真实接入时实测。

### 3.15 社区接口的已知坑

| 坑 | 说明 |
|---|---|
| 两套搜索族 | 旧族 `t` 与新族 `search_type` 含义不同，混用会返回空或错误分类 |
| 新族信封特殊 | module 名作信封 key，当前 Web 通道不带顶层 `comm` |
| `purl` 为空 | 表示无权限，不是错误码 |
| 320k 静默降级 | 请求 320k 可能返回 128k，按实际前缀渲染 |
| `media_mid` | 有值时文件名规则变化，不能只拼 songmid |
| 授权链空 Cookie | `check_sig` 后续跳转可能下发同名空值（如 `p_skey=`），不能覆盖已签发的有效票据 |
| 网页 Cookie 换票字段 | 浏览器常导出 `psrf_qqrefresh_token` 等 `psrf_qq*` 别名；不映射会漏掉 refresh token，`QQLogin` 续期返回 `10006` |
| 数字 ID 与 MID 混用 | 评论、相似歌曲、写歌单要数字 `songId`；详情、取流要 `songmid` |
| `topid` 类型 | 传 `songmid` 会返回空，必须数字 ID |
| 歌单只返回一页 | 全量要翻页，不能假定一次拿完 |
| “我喜欢”不是普通歌单 | 目录 ID 固定 201，详情用 `disstid=0&dirid=201` |
| 账户歌单有两个 ID | `tid` 可分享，`dirId` 用于账户内写操作 |
| 推荐卡片的日期 | 每日推荐按上海日期失效，跨日要重新取 |
| 凭据字段多 | 微信/联合登录还有 `wxuin`、`euin`、`tmeLoginType` |
| 签名随版本变化 | `zzc`/`ag-1` 一变，旧实现大面积失效 |

### 3.16 歌单写操作、红心与票据续期

【社区】歌单基础信息写入：

```text
module: music.musicasset.PlaylistBaseWrite
method: AddPlaylist / EditPlaylist / DelPlaylist

module: music.musicasset.PlaylistDetailWrite
method: AddSonglist / DelSonglist
param:  { "dirId": <内部目录ID>, "tid": <公开歌单ID>, "v_songInfo": [{ "songId": 123, "songType": 0 }] }

module: music.musicasset.SongFavRead
method: IsSongFanByMid
param:  { "v_songMid": ["<songmid>"] }
```

要点：

- 写歌单必须使用 `dirId`，公开 `tid` 只用于读取和展示；
- `dirNewtaglist` 是逗号分隔的数字标签 ID，不是中文标签名；
- 编辑时使用 `mask=95`，并保留原描述、封面、隐私与已知标签，避免只改一个字段
  时把其他元数据清零；
- 加删曲目要先把 `songmid` 通过详情接口转成数字 `songId` 与 `songType`；
- `80092` 表示歌曲已存在/不存在，按幂等处理；
- “我喜欢”固定 `dirId=201`；红心写入后必须重新查询 `m_fan`，状态未变化不能
  报成功；
- 收藏他人歌单走旧版 `fcg_qm_order_diss.fcg`，`optype=1` 收藏、`2` 取消。

【社区】票据续期：

```text
QQ 网页扫码:
  module: QQConnectLogin.LoginServer
  method: QQLogin
  param:  { "expired_in": 7776000, "musicid": "<uin>", "musickey": "<旧票据>" }

微信 / 移动端:
  module: music.login.LoginServer
  method: Login
  param:  { "str_musicid": "...", "refresh_token": "...", "refresh_key": "...", "musickey": "<旧票据>" }
```

- 登录业务码 `11106/11107/11108/11109`、`301/1000/104400/104401` 等按
  `Unauthorized` 处理；
- 请求失败时在单飞锁内刷新一次票据，再重试原请求一次；并发请求只刷新一次；
- 新票据必须真的变化才算成功；续期材料同时可能出现在 JSON 与 `Set-Cookie`；
- 刷新成功后写回 `0600` 会话文件并替换内存中的共享 `QqAuth`；失败返回原始
  `Unauthorized`，不回退 mock。

### 3.17 MV 详情与播放

【社区】详情使用：

```text
module: video.VideoDataServer
method: get_video_info_batch
param:  { "vidlist": ["<vid>"], "required": [...] }
```

响应 `mvinfo.data` 以 `vid` 为键。实测字段包含 `name`、`cover_pic`、
`duration`（秒）、`singers[]`、`desc`、`playcnt`、`pubdate`（Unix 秒）。
数字 `sid` 不是统一模型的主键，不能拿它替代 `vid`。

播放使用：

```text
module: gosrf.Stream.MvUrlProxy
method: GetMvUrls
param:  { "vids": ["<vid>"], "request_typet": 10001, "addrtype": 3, "format": 264 }
```

响应 `getMvUrl.data[vid].mp4[]` 每档带 `filetype/code/fileSize/expire` 与
`freeflow_url[]/url[]`。实测 `freeflow_url` 是可直接请求的完整 HTTPS mp4；
`url[]` 可能只是 `https://host/` 形式的 CDN 基址。只保留 `code=0` 且能取到
完整地址的档位；`filetype` 10/20/30/40/50/60 分别映射
360/480/720/1080/1440/2160。未登录时 1080/2160 常见单档 `code=1000`，
应返回需登录，不能伪造高清晰度地址。

### 3.18 长音频 / 播客

【社区】列表：

```text
module: music.longRadio.recommend
method: getRadioList
param:  { "pos": 6 }
```

响应 `req_0.data.radioList[]` 的字段包括 `id`、`title`、`subtitle`、`cover`、
`cnt`、`jumptype=10025` 与 `miscellany.anchor/recommend`。`cnt` 是播放量，
不是节目数，不能映射成 `program_count`。

节目不需要 `getPodcastIntro`；实测长音频 ID 就是专辑 ID：

```text
module: music.musichallAlbum.AlbumInfoServer
method: GetAlbumDetail
param:  { "albumId": <长音频ID> }        # 或 albumMid

module: music.musichallAlbum.AlbumSongList
method: GetAlbumSongList
param:  { "albumMid": "<专辑mid>", "begin": 0, "num": 5 }
```

`GetChannelPageV2` 需要 App 签名信封，匿名请求返回 `500031`，本项目不使用。
长音频 ID 与 `pf.radiosvr` 的音乐电台 ID 是两套体系，不能互传。

---

## 四、统一能力映射

| 统一能力 | 官方 OpenAPI | 社区 Web/App | 仓库当前 |
|---|---|---|---|
| 搜索歌曲 | `fcg_music_custom_search.fcg` `t=0` | 旧族 `t=0` / 新族 `search_type=0` | 综合搜索取 `item_song`；对外码 `0` |
| 搜索专辑 | 官方 `t=8` | 旧族 `t=8` / 新族 `2` | 综合搜索取 `item_album`；对外码 `2` |
| 搜索歌手 | 独立 `query_singer_list.fcg` | 旧族 `t=9` / 新族 `1` | 综合搜索取 `singer`；对外码 `1` |
| 搜索歌单 | 官方 `t=3` | 旧族 `t=2` / 新族 `3` | 综合搜索取 `item_songlist`；对外码 `3` |
| 搜索 MV | 官方 `t=12` | 旧族 `t=12` / 新族 `4` | 综合搜索取 `item_mv`；对外码 `4` |
| 搜索歌词 | 独立 `fcg_lyric_search.fcg` | 旧族 `t=7` / 新族 `7` | live 已实现；走 `SearchCgiService + search_type=7`，返回带片段 |
| 歌曲详情 | `get_song_info_batch.fcg` | `pf_song_detail_svr/get_song_detail_yqq` | live 已实现 |
| 播放地址 | `get_song_info_batch.fcg` 的 `song_play_url_*` | `vkey.GetVkeyServer/CgiGetVkey` | live 已实现，含 Range 校验 |
| MV 详情 | `fcg_music_custom_get_mv_info.fcg` | `video.VideoDataServer/get_video_info_batch` | live 已实现；`vid` 为主键 |
| MV 播放 | 无对等公开入口 | `gosrf.Stream.MvUrlProxy/GetMvUrls` | live 已实现；`getMvUrl` 业务块，`request_typet=10001`，`freeflow_url` 优先 |
| 歌词 | `get_lyric.fcg`（LRC） | `PlayLyricInfo/GetPlayLyricInfo` | live 已实现（LRC，`crypt=0`） |
| 歌单 | `oper_songlist` / `get_songlist_detail` | `music.srfDissInfo.DissInfo/CgiGetDiss` + `PlaylistBaseWrite` / `PlaylistDetailWrite` | live 已实现（读取自动翻页；写操作需登录） |
| 歌单红心 | 无统一公开入口 | `SongFavRead/IsSongFanByMid` + `dirId=201` | live 已实现（写后读回） |
| 榜单 | `get_toplist` / `get_toplist_info` | `music.musicToplist.Toplist` | live 已实现（`top:<topId>`） |
| 专辑 | `get_album_detail.fcg` / `get_album_song_list.fcg` | `AlbumInfoServer/GetAlbumDetail` + `AlbumSongList/GetAlbumSongList` | live 已实现（分页曲目） |
| 歌手 | `get_singer_info.fcg` | `SingerInfoInter/GetSingerDetail` + `GetSingerSongList` + `AlbumListServer/GetAlbumList` | live 已实现（资料/热门歌曲/专辑/简介） |
| 推荐 | `rc_songs` / `individual_radio` | `RecommendFeed` / `TrackRelationServer` | 每日推荐、私人 FM、推荐歌单与相似歌曲已实现 |
| 歌单广场 | `oper_songlist_square` | `PlaylistSquare/GetRecommendFeed` | live 已实现（推荐流，无分类/排序参数） |
| 电台 | `get_radio_list` / `get_radio_songlist` | `pf.radiosvr` | live 已实现（音乐电台） |
| 长音频 / 播客 | 长音频专辑 | `music.longRadio.recommend/getRadioList` + 专辑接口 | live 已实现（长音频 ID 即专辑 ID） |
| 搜索建议 / 热搜 | 无统一官方入口 | `SmartBoxCgi` / `HotkeyService` | live 已实现 |
| 评论 | 不提供 | `music.globalComment.*` + 旧 H5 `fcg_global_comment_h5.fcg` / `fcg_global_comment_praise_h5.fcg` | live 已实现（热门/最新读取；发表/删除/点赞走旧 H5） |
| 登录 | `login_type=6` 扫码授权 | Cookie + `qm_keyst` / `skey`；微信 OpenWeChat 授权 | 手机 QQ 扫码、微信扫码、Cookie 导入与票据续期已实现 |

---

## 五、仓库现状与偏差

### 5.1 当前实现分布

【仓库】`crates/music-adapter/src/qq/`：

- `live/` 是社区 Web 真实接入，CLI 默认构造；
- 已实现：搜索、歌曲详情、vkey 取流、登录检查、Range 播放校验、LRC 歌词、
  热门/最新评论、相似歌曲、扫码登录、歌单读取、个人账号与会员统计、
  歌单广场、每日推荐、私人 FM、音乐电台、搜索建议、热搜、歌词检索、
  专辑详情与曲目、歌手详情/热门歌曲/专辑/简介、MV 详情与播放、榜单、歌单写操作、
  红心喜欢/取消喜欢、微信扫码登录与票据自动续期、长音频/播客、评论写操作；
- 歌单迁移由 `music-service::migrate` 实现，CLI `music migrate` 默认 dry-run，
  `--execute` 才创建目标歌单并写入；
- 仍未在真实账号上验证评论写操作与迁移写入；离线测试只使用 wiremock。

### 5.2 本阶段已修正的偏差

| 位置 | 旧现状 | 当前实现 |
|---|---|---|
| 搜索族 | 旧族端点 + 新族分类码混用 | 统一社区综合搜索 `SearchAdaptor/do_search_v2`，按 section 归类 |
| 搜索信封 | 扁平 `w/p/n/t` | `module` 名作信封 key，不带顶层 `comm`，参数 `search_type=100/query/page_num/page_id` |
| `build_filename` | 只拼 `{prefix}{songmid}{songmid}{ext}` | 有 `media_mid` 时 `{prefix}{media_mid}{ext}`，否则双 songmid |
| vkey 请求 | 扁平 `Vec`、`songtype` 字符串 | 数组 + `guid/uin/loginflag/platform/authst`，完整 `comm` |
| 详情 | TODO `song/detail` | `music.pf_song_detail_svr/get_song_detail_yqq`，解析 `media_mid/song_id/song_type` |
| 凭据 | 只有字段清单 | `QQ_COOKIE` / 分字段环境变量，`g_tk` 由 `skey` 计算，`Debug` 脱敏 |
| 播放 | 只输出直链 | Range 校验 `200/204/206`，`403` 刷新一次 vkey |
| 错误 | 只看一层 | HTTP / 外层 `code` / 业务块 `code` / `data.retCode` / 单文件 `result` 逐层检查 |
| 音质 | 文档写“AAC” | `M500/M800` 是 MP3，`C400` 才是 AAC；静默降级按实际前缀反映 |
| 歌词 | `crypt=1` 的加密串被误当 Base64 | 固定 `crypt=0`，兼容 Base64 与明文 LRC |
| 歌单 | 只取第一页 | `CgiGetDiss` 按 `song_begin/song_num` 循环，`hasmore` 控制结束 |
| 我的歌单 | 只有数字 ID | `GetPlaylistByUin` 同时保留 `tid` 与 `dirId`；“我喜欢”对外用 `201` |
| 个人账号 | 只有登录状态 | 聚合 `GetLoginUserInfo`、`vip_login_base`、歌单与关注歌手统计 |

### 5.3 第一阶段落地状态

已完成：

1. **搜索**：综合搜索取单曲 / 歌手 / 专辑 / 歌单 / MV section；歌词检索走
   `SearchCgiService + search_type=7`，返回 `LyricHit` 与命中片段。搜索带 18 位
   `searchid`，上游 `2001` 最多重试 5 次；
   结果按 `limit` 截断，名称中的 `<em>` 高亮标签在映射层清理。实测每个 section
   只返回一批服务端固定的预览结果（单曲常见 10–30 条，其他分类更少），
   `page_num` 与 `page_id` 都无法翻页；返回条数少于 `limit` 时打 warn，
   不伪装成已拿全量。搜索结果 `desc` 中的作词/作曲/编曲会解析进
   `Track.credits`，并在 CLI 搜索结果行尾展示。
2. **详情**：`songmid -> Track + media_mid + song_id + song_type`，数字 ID 与 MID 不混用。
3. **取流**：真实 `vkey.GetVkeyServer/CgiGetVkey`，`purl` 空显式判定，`sip[0] + purl`。
4. **登录态**：Cookie 解析（含仅 `pt2gguin` 的情况）、`g_tk`、脱敏、
   `GetLoginUserInfo` 检查；会员状态尽力解析 `vip` / `vipInfo` 字段。
5. **播放校验**：Range 请求；403 刷新一次 vkey；仍失败明确报错。
6. **开关与降级**：QQ 社区 Web 默认启用；缺 Cookie 允许匿名搜索/探测，
   但取流失败不会伪造成功。
7. **离线测试**：wiremock 固定响应覆盖空 `purl`、320k 静默降级、四层错误码、
   Range 206 与 403 刷新。
8. **扫码登录**：`ptqrshow` → `ptqrlogin` → `check_sig` → `oauth2/authorize`
   → `QQConnectLogin/QQLogin`，换到 `qm_keyst` 后写入 `0600` 会话文件；
   全链路有 wiremock 覆盖。CLI 入口为 `music login qq`；也支持
   `--input-file` / `--input-stdin` 导入浏览器 Cookie，先调 `status()` 校验
   再落盘，失败不覆盖旧会话。TUI 内按 `l` 先选平台再选登录方式，
   Cookie 导入会提示改用 CLI。
9. **歌词**：`PlayLyricInfo/GetPlayLyricInfo`，固定 `crypt=0` 取明文/Base64 LRC，
   解析主歌词、翻译与罗马音；`qrc=0`，不实现 QRC 逐字歌词。
10. **评论**：`music.globalComment.CommentRead` 的 `GetHotCommentList` /
    `GetNewCommentList`，用数字 `song_id` 作 `BizId`；写操作走旧版 H5
    `fcg_global_comment_h5.fcg` / `fcg_global_comment_praise_h5.fcg`。
11. **相似歌曲**：`TrackRelationServer/GetSimilarSongs`，用数字 `song_id` 作种子，
    递归解析 `vecSong` / `vecSongNew` 中的曲目。
12. **歌单读取**：`CgiGetDiss` 按 `song_begin/song_num` 自动翻页，
    `GetPlaylistByUin` 取当前账号歌单；“我喜欢”固定 `dirid=201`，对外 ID 为 `201`。
13. **个人账号**：`GetLoginUserInfo` 取昵称/头像，`vip_login_base` 取会员状态，
    聚合歌单数、“我喜欢”曲目数与关注歌手数。
14. **歌单广场 / 推荐歌单**：`PlaylistSquare/GetRecommendFeed`，`From/Size`
    控制游标与条数；`Playlist.basic` 映射为统一 `Playlist`。
15. **每日推荐**：`RecommendFeed/get_recommend_feed` 取 `subtype=510` 卡片，
    再用 `CgiGetDiss` 读取歌单曲目；未登录明确返回 `Unauthorized`。
16. **私人 FM**：`music.radioProxy.MbTrackRadioSvr/get_radio_track`，
    `data.tracks[]` 映射为 `Track`；未登录明确返回 `Unauthorized`。
17. **音乐电台 / 长音频**：`pf.radiosvr/GetRadiolist` 展平分组，
    `GetRadiosonglist` 取 `track_list[]`；长音频列表走
    `music.longRadio.recommend/getRadioList`（`pos=6`），节目把长音频 ID 当专辑 ID
    复用 `AlbumInfoServer/GetAlbumDetail` 与 `AlbumSongList/GetAlbumSongList`。
18. **搜索建议 / 热搜**：`SmartBoxCgi/GetSmartBoxResult` 取 `hint` 去重，
    `HotkeyService/GetHotkeyForQQMusicMobile` 取 `vec_hotkey[].query`。
19. **歌词检索**：`SearchCgiService/DoSearchForQQMusicDesktop`，
    `search_type=7`，从 `content/lyric` 提取片段并清理标签与换行。
20. **专辑详情**：`AlbumInfoServer/GetAlbumDetail` 取 `basicInfo`、歌手与公司，
    `AlbumSongList/GetAlbumSongList` 按 `begin/num` 翻页取完整曲目；
    `albumMid` 为主键，纯数字输入时改用 `albumId`。
21. **歌手详情**：`SingerInfoInter/GetSingerDetail`（`singer_mids` 数组）取资料，
    `GetSingerSongList`（`order=1`）取热门歌曲，
    `AlbumListServer/GetAlbumList`（`order=1`）取热门专辑；
    简介与别名走旧版 `fcg_get_singer_desc.fcg` XML，失败时只降级简介，不丢主详情。
22. **榜单**：`music.musicToplist.Toplist/GetAll` 与 `GetDetail`，对外 ID
    `top:<topId>`；榜单可读、可加入队列，但拒绝写操作。
23. **歌单写操作**：新建 / 改名 / 描述 / 标签 / 加删曲目 / 删除 / 收藏他人歌单；
    公开 `tid` 先解析成内部 `dirId`，加删曲目先把 `songmid` 转成数字
    `songId + songType`；`80092` 按幂等处理。
24. **红心**：`SongFavRead/IsSongFanByMid` 读状态，写入复用 `dirId=201`；
    写入后读回确认，状态未变化明确报 `BadResponse`。
25. **微信登录**：OpenWeChat 授权页 + 二维码长轮询，`music.login.LoginServer/Login`
    换票；优先使用 `str_musicid`，保存 `refresh_token/refresh_key/openid/access_token`
    等续期材料。
26. **票据自动续期**：登录失效码触发单飞刷新一次并重试原请求；QQ 网页与
    微信/移动端两条路径都支持，票据未变化不算成功，失败不回退 mock。
27. **MV 详情与播放**：详情 `video.VideoDataServer/get_video_info_batch` 以
    `vid` 为主键，播放 `gosrf.Stream.MvUrlProxy/GetMvUrls` 固定
    `request_typet=10001/addrtype=3/format=264`，业务块 key 为 `getMvUrl`；
    `mp4[].filetype`
    10/20/30/40/50/60 映射 360/480/720/1080/1440/2160，
    `freeflow_url[]` 优先于通常只是 CDN 基址的 `url[]`。
28. **长音频 / 播客**：`getRadioList` 的 `radioList[]` 映射标题、主播、
    封面与推荐语；节目列表复用专辑接口。`GetChannelPageV2` 需要 App 签名信封，
    本项目不使用。
29. **评论写操作**：发评论/删除/点赞走旧版 H5 GET，使用 Cookie + `g_tk`，
    正文最多 300 字；未登录在发请求前返回 `Unauthorized`，`code=1000` 同样按
    未登录处理。离线测试只发 wiremock，不对真实账号写数据。

尚未完成：

- 真实账号下的全音质组合实测（仍属第八节待确认项）。

### 5.4 真实账号验证（2026-12-05）

- 登录态：Cookie 会话文件 `0600`，`sources` 显示 QQ 已登录；不打印 UIN、Cookie 或票据。
- 详情：`song 晴天` 返回 `songmid=0039MnYb0qxYhV`、`media_mid=003Qui1q2u1Zho`、
  `album=叶惠美`、`interval=269`。
- 登录差异：同一首《晴天》登录态 `probe` 为 `Playable`；匿名配置下 `purl` 为空，
  明确映射为 `NeedsAccount`，不会伪造播放数据。
- 取流：128k/320k/flac 均取流成功；直链 Range 请求返回 `206 audio/mpeg`。
  请求 HiRes 时直链校验返回 `404`，明确报 `Unavailable`，不伪造成功。
- 歌词：`crypt=0` 返回 Base64 LRC，CLI 正常解析主歌词；翻译/罗马音为空时保持空轨道。
- 评论：热门与最新评论均返回真实内容；相似歌曲返回同歌手与相近风格曲目。
- 歌单：公开歌单 `1169459379` 详情 154 首，按 100 + 54 两页取全；
  `tracks --limit 3` 返回前三首；“我喜欢”以 `201` 为 ID，详情返回 4 首。
- 个人账号：`music account qq` 返回昵称、VIP、歌单数 1、“我喜欢”4 首、关注歌手 0。
- 歌单写操作本轮只做 wiremock 离线验证，未对真实账号执行创建、改名、加删曲目
  或红心写入，避免误改用户数据；真实写操作需要用户用自己账号逐项确认。

### 5.5 补齐能力真实验证（2026-12-06）

- 歌单广场：`playlist square -p qq -l 3` 返回真实推荐歌单；
  `playlist tracks 7713973940 --limit 3` 能继续打开广场歌单，说明 `tid`
  可直接作为 `CgiGetDiss` 的 `disstid`。
- 每日推荐：`recommend daily -p qq -l 3` 返回账号每日推荐曲目。
- 私人 FM：`recommend fm -p qq -l 3` 返回账号 FM 曲目。
- 推荐歌单：`recommend playlists -p qq -l 3` 与广场共用推荐流。
- 电台：`radio list -p qq` 返回「猜你喜欢 / 随心听」等；
  `radio tracks 199 -p qq -l 3` 返回真实曲目。
- 搜索建议：`suggest 晴天 -p qq` 返回输入联想；
  `suggest --hot -p qq` 返回热搜词。热搜条目同时带 `query` 与 `title`，
  映射时只读取 `query`，避免 serde 重复字段错误。
- 歌词检索：`search 雨下整夜 -c lyric -p qq -l 2` 返回《七里香》等命中，
  片段中的标签与换行已清理。
- 专辑详情：`album 叶惠美 -p qq --tracks 3` 返回 11 首曲目、发行时间
  `2003-07-31`、公司「杰威尔音乐有限公司」与完整简介。
- 歌手详情：`artist 周杰伦 -p qq --songs 5 --albums 3` 返回别名
  「Jay Chou / 周董」、1012 首歌曲、43 张专辑，以及热门歌曲与专辑列表。
- MV：匿名 `get_video_info_batch` 返回标题、歌手、封面、时长、简介、播放量与
  发布时间；`gosrf.Stream.MvUrlProxy/GetMvUrls` 返回 360/480/720 可用档，
  1080/2160 在未登录时返回单档 `code=1000`，映射为匿名需登录，不伪造高档直链。
- 长音频 / 播客：`radio long-audio -p qq -l 3` 返回真实播客列表；
  `radio long-audio-tracks 17314215 -p qq -l 3` 返回 3 期节目，长音频 ID
  直接作为专辑 ID 使用。
- 评论写操作：发评论/删除/点赞只做 wiremock 覆盖，未对真实账号执行写操作。
- 未登录保护：每日推荐与私人 FM 在无 Cookie 时返回 `Unauthorized`，
  不返回伪造空推荐；歌单广场、搜索建议、热搜、歌词检索匿名可用。
- 本轮新增能力只用 wiremock 验证：榜单读取、歌单写操作、红心读回、收藏/取消
  收藏、微信扫码换票、票据续期重试、评论发表/删除/点赞；没有对真实账号执行
  写操作。

### 5.6 本项目不做什么

- 不实现官方 OpenAPI 签名，也不保存 `app_key`；
- 不实现 `zza` / `zzb` / `zzc` 或 `ag-1`；
- 不实现 QRC 解密；
- 评论写操作只走旧版 H5，不实现需要 `zzc` / `ag-1` 的写路由；
- 不做账号池、共享会员、音频转存或对外提供播放服务；
- 不在骨架文件里写“看起来能用”的假实现。

---

## 六、合规边界

这是个人自用工具。以下不做：

- 分发账号凭据、做账号池或共享会员；
- 把音频转存/缓存后对外提供；
- 在公开文档或代码里传播签名算法与破解方法；
- 绕过 VIP、版权、地区或风控限制。

官方 OpenAPI 是唯一有明确授权路径的接口，但需要企业/商务接入；社区 Web/App 路由属于对客户端接口的逆向封装，稳定性和合规风险都由接入方承担。

---

## 七、参考资料

### 官方

- [QQ音乐开发者平台 OpenAPI 文档](https://developer.y.qq.com/docs/openapi)
- [方案概述](https://developer.y.qq.com/static/docs/OpenAPI/overview.md)
- [请求与响应](https://developer.y.qq.com/static/docs/OpenAPI/convention.md)
- [登录与授权](https://developer.y.qq.com/static/docs/OpenAPI/login.md)
- [搜索类](https://developer.y.qq.com/static/docs/OpenAPI/feature/search.md)
- [歌曲类](https://developer.y.qq.com/static/docs/OpenAPI/feature/song.md)
- [歌单类](https://developer.y.qq.com/static/docs/OpenAPI/feature/playlist.md)
- [附录与其它](https://developer.y.qq.com/static/docs/OpenAPI/other.md)

### 社区

- [L-1124/QQMusicApi](https://github.com/L-1124/QQMusicApi)
- [Rain120/qq-music-api](https://github.com/Rain120/qq-music-api)
- [sansenjian/QQMusicApi](https://github.com/sansenjian/QQMusicApi)
- [jsososo/QQMusicApi](https://github.com/jsososo/QQMusicApi)
- [Listen1/listen1_chrome_extension](https://github.com/Listen1/listen1_chrome_extension)
- [simple-music QQ 接口记录](https://github.com/Yyyangshenghao/simple-music)

### 仓库内

- `crates/music-adapter/src/qq/search.rs`
- `crates/music-adapter/src/qq/load.rs`
- `crates/music-adapter/src/qq/README.md`

---

## 八、待确认

1. `media_mid` 文件名在“普通歌曲 / 付费歌曲 / 数字专辑 / 不同音质”下的完整组合，仍需用同一账号逐档实测。
2. 旧族 `client_search_cp` 的 `t=9` 歌手搜索当前是否仍然稳定，还是应统一迁移到新族 `search_type=1`。
3. 新族 `SearchCgiService` 在不同 `ct/cv` 下对顶层 `comm` 的要求是否会变化。
4. 官方 OpenAPI 是否会在未来开放个人开发者或小规模自用接入。
5. QRC 逐字歌词的授权与使用边界。
