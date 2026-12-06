# music-adapter::qq

QQ音乐适配器。

状态：

- 默认走 `live/` 社区 Web，已打通**综合搜索、歌曲详情、vkey 取流、播放校验、
  LRC 歌词、热门/最新评论、相似歌曲、歌单读取、专辑/歌手详情、个人账号资料**；
- 已补齐**歌单广场/推荐歌单、每日推荐、私人 FM、音乐电台、搜索建议、热搜、
  歌词检索**；歌词检索结果带命中片段，并清理 `<em>` 标签与换行；
  搜索结果里的 `desc` 会解析成 `Track.credits`（作词/作曲/编曲）；
- 榜单、歌单写操作、长音频/播客仍未实现；
- 歌单只读方法已接入统一 `Platform` trait：CLI 与 TUI 的 `p` 搜索、
  `m` 我的歌单、详情与曲目读取共用同一入口。TUI 的榜单与写操作会在执行前
  提示未接入；QQ 仍支持 `--only qq` 下的单曲搜索与播放。
- `Platform::capabilities()` 在 `read_only_playlists()` 基础上打开
  `playlist_square`、`album_detail`、`artist_detail`；TUI 因此可以打开歌单广场、
  专辑与歌手详情。榜单与写操作仍会提示未接入。

完整调研、证据来源与官方/社区接口对照见
[docs/QQ_RESEARCH.md](../../../../docs/QQ_RESEARCH.md)。

> 本平台有 **三套互不兼容的搜索分类码**。live 搜索当前使用社区综合搜索
> `music.adaptor.SearchAdaptor/do_search_v2`，按响应 section 归类；对外分类码
> 仍采用新族 `0/1/2/3/4/7`。不再使用旧族 `client_search_cp` 的 `t`，也不要混用
> 两套分类码。

## 搜索分类

定义在 `search.rs` 的 `CATEGORIES`（用于能力展示、分类映射与文档）：

| 统一分类 | 新族 `search_type` | live 状态 |
|---|---|---|
| 单曲 | `0` | 已映射 |
| 歌手 | `1` | 已映射 |
| 专辑 | `2` | 已映射 |
| 歌单 | `3` | 已映射 |
| MV | `4` | 已映射 |
| 歌词 | `7` | 已实现；走独立 `SearchCgiService + search_type=7`，不混用综合搜索信封 |

live 综合搜索请求参数是 `search_type=100 / query / page_num / page_id`，
响应再按 `item_song / singer / item_album / item_songlist / item_mv`
选取对应分类；不会把 `0/1/2/3/4` 分类码混发到请求里。

综合搜索的每个 section 只返回一批**服务端固定的预览结果**（单曲常见
10–30 条，其他分类更少，随关键词变化）：`page_num` 不改变条数，
`page_id` 递增也返回同一批结果，所以这条通道无法真正翻页。返回条数少于
`-l` 时会打一条 warn，不会静默伪装成已拿到更多结果。

特殊点：搜索模块在 Web 通道要求**信封 key 与 module 同名，且不带顶层
`comm`**；用 `req_0 + comm` 可能返回空数据。实现见 `live/search.rs`。

## 扫码登录

```bash
cargo run -- login qq
```

流程：`ptqrshow` 取二维码与 `qrsig` → `ptqrlogin` 轮询 → `check_sig` 拿
`p_skey` → `graph.qq.com/oauth2.0/authorize` 换 `code` →
`QQConnectLogin.LoginServer/QQLogin` 换 `qm_keyst`。

二维码 PNG 会先解码为终端二维码；只有解码失败时才写入临时文件（`0600`）
并用系统查看器打开。确认后 Cookie 保存到
`~/.config/music-player/qq-web-cookie.json`（目录 `0700`、文件 `0600`）。
`QQ_COOKIE` 与 `QQ_COOKIE_FILE` 的优先级高于该会话文件。

也支持从浏览器导出的 Cookie 直接导入，不需要重新扫码：

```bash
music login qq --list-methods            # 查看所有登录方式与状态
music login qq --input-file cookies.txt  # 支持 Cookie 头、cookies.txt、JSON
music login qq --input-stdin             # 从 stdin 读取，终端不回显
music refresh qq                         # 在线复核并续存 Cookie
music logout qq                          # 删除本地会话
```

导入会先解析 `uin` / `qm_keyst` / `skey`，再调用 `GetLoginUserInfo` 校验；
只有上游明确返回登录态时才写入会话文件，失败不会覆盖旧会话。微信扫码仍是
`Planned`，不会用假流程冒充可用。

TUI 内按 `l` 打开统一登录选择：先选平台，再选登录方式。QQ 扫码走同一条
授权链路；TUI 会解码上游 PNG 并在终端绘制二维码，解码失败时才回退到系统
图片查看器，弹窗内显示状态，`r` 重新获取、`Esc` 取消。Cookie 导入在 TUI
内会先弹出文件路径输入框，读取文件后调用与 CLI 相同的校验和保存逻辑；登录
选择页也提供刷新登录态与退出登录。

## 启用与环境变量

QQ 社区 Web 默认启用，不需要额外开关：

```bash
cargo run -- sources
cargo run -- search 晴天 -c song -p qq
cargo run -- play 晴天 --from qq --quality 320k
cargo run -- song 晴天              # 详情 + 可播性
cargo run -- song 晴天 --lyrics     # LRC 歌词
cargo run -- song 晴天 --comments 5 # 热门评论
cargo run -- song 晴天 --comments 5 --new
cargo run -- song 晴天 --similar 5
cargo run -- account qq
cargo run -- playlist mine -p qq
cargo run -- playlist search 华语经典 -p qq
cargo run -- playlist show 1169459379 -p qq
cargo run -- playlist tracks 1169459379 -p qq --limit 20
cargo run -- playlist square -p qq -l 5
cargo run -- recommend daily -p qq -l 30
cargo run -- recommend fm -p qq -l 15
cargo run -- recommend playlists -p qq -l 12
cargo run -- radio list -p qq
cargo run -- radio tracks 199 -p qq -l 20
cargo run -- suggest 晴天 -p qq
cargo run -- suggest --hot -p qq
cargo run -- search 雨下整夜 -c lyric -p qq
cargo run -- album 叶惠美 -p qq --tracks 20
cargo run -- artist 周杰伦 -p qq --songs 20 --albums 10
```

凭据只从环境变量读入内存：

| 环境变量 | 说明 |
|---|---|
| `QQ_COOKIE` | 浏览器复制的完整 Cookie（推荐） |
| `QQ_UIN` | 账号 UIN，可与下面的票据组合 |
| `QQ_QM_KEYST` / `QQ_QQMUSIC_KEY` | 音乐票据 |
| `QQ_SKEY` | 用于计算 `g_tk` |
| `QQ_GUID` | 设备标识，缺省 `10000` |
| `QQ_ENDPOINT` | 测试用网关地址，缺省 `https://u.y.qq.com/cgi-bin/musicu.fcg` |
| `QQ_DESC_ENDPOINT` | 歌手简介 XML 地址，缺省 `https://c.y.qq.com/splcloud/fcgi-bin/fcg_get_singer_desc.fcg` |
| `QQ_SKIP_VERIFY=1` | 跳过 Range 播放校验（默认不跳过） |

Cookie 解析同时识别 `uin` / `p_uin` / `qqmusic_uin` / `wxuin` / `pt2gguin`，
仅暴露 `pt2gguin` 的浏览器 Cookie 也能正确判定登录态。

没有 Cookie 时仍允许匿名搜索、详情与探测；此时空 `purl` 会映射为
`Availability::NeedsAccount` / `PlatformError::Unauthorized`，不会伪造播放地址。

综合搜索会带一个 18 位 `searchid`（对齐社区生成方式）。上游偶发
`code=2001` 时最多重试 5 次；仍失败会原样报错，不会伪造空结果。返回的
`<em>` 等高亮标签在映射层清理，结果条数按 `-l/--limit` 截断，但受上游
预览条数约束。

## 端点

| 用途 | 端点 | 模块/动作 | live 状态 |
|---|---|---|---|
| 旧族搜索 | `https://c.y.qq.com/soso/fcgi-bin/client_search_cp` | `t=0/2/7/8/9/12` | 不再使用 |
| 综合搜索（当前） | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.adaptor.SearchAdaptor/do_search_v2` | 已实现 |
| 分类搜索（旧通道） | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.search.SearchCgiService/DoSearchForQQMusicDesktop` | 未使用（当前常返回 `2001`/空） |
| 歌曲详情 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.pf_song_detail_svr/get_song_detail_yqq` | 已实现 |
| 取流 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `vkey.GetVkeyServer/CgiGetVkey` | 已实现 |
| 登录检查 / 个人资料 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.UserInfo.userInfoServer/GetLoginUserInfo` | 已实现 |
| 歌词 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musichallSong.PlayLyricInfo/GetPlayLyricInfo` | 已实现（LRC，不实现 QRC） |
| 歌词兜底 | `https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg` | 旧 H5 路由 | 未实现 |
| 歌单详情 / 曲目 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.srfDissInfo.DissInfo/CgiGetDiss` | 已实现（只读，自动翻页） |
| 我的歌单 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musicasset.PlaylistBaseRead/GetPlaylistByUin` | 已实现 |
| 会员状态 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `VipLogin.VipLoginInter/vip_login_base` | 已实现 |
| 关注歌手数 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.concern.RelationList/GetFollowSingerList` | 已实现 |
| 榜单 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musicToplist.Toplist/GetAll`、`GetDetail` | 未实现 |
| 专辑详情 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musichallAlbum.AlbumInfoServer/GetAlbumDetail` | 已实现 |
| 专辑曲目 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musichallAlbum.AlbumSongList/GetAlbumSongList` | 已实现（按 `begin/num` 分页） |
| 歌手详情 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musichallSinger.SingerInfoInter/GetSingerDetail` | 已实现（`singer_mids` 数组） |
| 歌手热门歌曲 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `musichall.song_list_server/GetSingerSongList` | 已实现（`order=1`） |
| 歌手专辑 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musichallAlbum.AlbumListServer/GetAlbumList` | 已实现 |
| 歌手简介 | `https://c.y.qq.com/splcloud/fcgi-bin/fcg_get_singer_desc.fcg` | 旧版 XML | 已实现（可 `QQ_DESC_ENDPOINT` 覆盖） |
| 评论 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.globalComment.CommentRead/GetHotCommentList`、`GetNewCommentList` | 已实现（只读） |
| 相似歌曲 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.recommend.TrackRelationServer/GetSimilarSongs` | 已实现 |
| 歌单广场 / 推荐歌单 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.playlist.PlaylistSquare/GetRecommendFeed` | 已实现 |
| 每日推荐 Feed | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.recommend.RecommendFeed/get_recommend_feed` | 已实现（需登录；`subtype=510`） |
| 私人 FM | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.radioProxy.MbTrackRadioSvr/get_radio_track` | 已实现（需登录） |
| 音乐电台列表 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `pf.radiosvr/GetRadiolist` | 已实现 |
| 音乐电台曲目 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `pf.radiosvr/GetRadiosonglist` | 已实现 |
| 搜索建议 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.smartboxCgi.SmartBoxCgi/GetSmartBoxResult` | 已实现 |
| 热搜 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musicsearch.HotkeyService/GetHotkeyForQQMusicMobile` | 已实现 |
| 歌词检索 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.search.SearchCgiService/DoSearchForQQMusicDesktop` | 已实现（`search_type=7`） |

## 音质与 vkey 文件名

QQ 的取流方式与其他两家差异最大：先用 `fileType` 前缀 + MID 拼出文件名，
再请求 vkey 服务。映射定义在 `load.rs` 与 `live/load.rs` 的 `file_type`：

| 统一档位 | fileType | 实际格式 |
|---|---|---|
| `Low128` | `M500` | MP3 128k |
| `High320` | `M800` | MP3 320k |
| `Flac` | `F000` | FLAC |
| `Flac24Bit` | `F000` | FLAC（QQ 无独立 24bit 档） |
| `HiRes` | `RS01` | Hi-Res FLAC |

其他常见前缀：`C400` = AAC/M4A ~96k，`C600` = AAC/M4A ~192k，
`A000` = APE，`AI00` = 臻品母带，`O800` = OGG 320k。

**128k/320k 不是一律 AAC。** `M500`/`M800` 是 MP3，`C400` 才是 AAC。
实际格式应按返回的 `purl` 或 `midurlinfo[].filename` 前缀判断。

文件名规则：

```text
无 media_mid: M500{songmid}{songmid}.mp3
有 media_mid: M500{media_mid}.mp3
```

旧实现还存在 `M500{songmid}{mediaId}.mp3`（`mediaId` 默认等于 `songmid`）
的写法。本仓库优先实现前两条，并已用离线 fixture 覆盖。

## 取流请求的真实结构

真实实现见 `live/load.rs`。`filename` / `songmid` / `songtype` 必须是数组，
并按登录态补 `uin`、`guid`、`authst`；匿名时 `uin` 传 `"0"`：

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

`filename`、`songmid`、`songtype` 都是数组。部分登录/播放场景还要补 `authst`。

返回处理：

- `req_0.data.midurlinfo[0].purl` 为空字符串 = 无权限 / 无版权 / VIP / 未登录；
- 完整 URL 为 `sip[0] + purl`；
- 请求 320k 可能静默降级为 128k，UI 按实际前缀渲染；
- vkey 是短时效签名，不能持久化，缓存必须带 TTL。

## 播放校验

`play_url` 取到直链后，默认用 `Range: bytes=0-1` 发起一次 GET：

- `200 / 204 / 206`：视为可读；
- `403`：vkey 过期或签名失效，**刷新一次 vkey 再试**；
- 刷新后仍不可读：返回 `PlatformError::Unavailable`，不会伪造成功。

CDN 请求只带 `Referer: https://y.qq.com/` 和桌面 UA，不带账号 Cookie，
避免把登录票据发给第三方 CDN。需要临时跳过校验时设置 `QQ_SKIP_VERIFY=1`。

## 错误分层

不能只看一层返回码。实现按以下顺序检查：

1. HTTP 状态：`401/403 -> Unauthorized`，`429 -> RiskControl`；
2. 外层 `code`：`1000 -> Unauthorized`，`2000 -> RiskControl`（要求签名）；
3. 业务块 `code`：`104003/104004/104013 -> Unavailable`；
4. `data.retCode` 与 vkey 单文件 `result`：同样逐层映射；
5. `purl` 为空：未登录 -> `Unauthorized` / `NeedsAccount`，已登录 -> `Unavailable`。

错误信息只保留业务码与可行动提示，不打印完整请求体、Cookie 或票据。

## 该平台的已知坑

| 坑 | 说明 |
|---|---|
| 三套搜索分类码 | 旧族、新族、官方 OpenAPI 的 `t/search_type` 互不兼容 |
| 新族信封特殊 | module 名作信封 key，当前 Web 通道不带顶层 `comm` |
| `purl` 为空表示无权限 | 不是错误码，是空字符串，需显式判断 |
| 主键是 songmid | 字母数字串，不是数字 id |
| 数字 ID 与 MID 混用 | 评论、相似歌曲、写歌单要数字 `songId`；详情、取流要 `songmid` |
| `media_mid` | 有值时文件名规则变化，不能只拼 songmid |
| 授权链空 Cookie 覆盖 | `check_sig` 后续跳转可能补 `p_skey=;`，不能让它覆盖前面签发的有效值 |
| 签名是 zzc 系列 | 基于 JS 虚拟机字节码，随版本变化；受限写接口还有 `ag-1` |
| 音质会静默降级 | 请求 320k 可能返回 128k，UI 应按返回值渲染 |
| 评论接口 topid 类型敏感 | 必须传数字 songId，传 songmid 返回空 |
| 评论与相似歌曲索引用数字 ID | 先用详情拿 `song_id`，不能把 songmid 直接当 `BizId` / `songid` |
| 歌词必须请求明文 | `crypt=1` 返回加密串而非 LRC；实现固定 `crypt=0`，兼容 Base64 与明文两种返回 |
| 歌词只做 LRC | `qrc=0`；QRC 逐字歌词与翻译时间轴解密不在本项目范围 |
| “我喜欢”是特殊歌单 | 目录 ID 固定 `201`；详情必须传 `disstid=0&dirid=201`，对外统一显示 ID 为 `201` |
| 歌单有两个 ID | `tid` 是可分享的歌单 ID，`dirId` 是账户内目录 ID；删歌单 / 加歌接口用 `dirId` |
| 歌单详情会分页 | `song_begin` / `song_num` 翻页，`hasmore` 判断是否继续；不能只取第一页当全量 |
| 歌单创建者可能为空 | 公开歌单的 `dirinfo.creator.nick` 有时为空，CLI 会显示“未知” |
| 专辑封面需 albummid | 用 albummid 拼图片 URL |
| 每日推荐按日期失效 | 上海日期跨日后要重新取 |

## 待持久化的凭据字段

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

`g_tk` 由 `skey` 计算（`hash33(skey, 5381) & 0x7FFFFFFF`），不是独立字段。
本阶段只从环境变量读入内存，不落盘、不进日志、不进埋点。

## 官方 OpenAPI 的边界

官方 OpenAPI 面向商务合作方，**暂不支持个人开发者申请接入**。官方提供搜索、
歌曲详情/播放、歌单、榜单、专辑、歌手、推荐、MV、电台、长音频、最近播放和热词，
但**不提供评论、弹幕、歌词海报等 UGC**，播放链接有效期 24 小时且禁止服务端缓存。

官方签名、社区 `zzc` / `ag-1` 和 QRC 解密均不在本项目实现范围内。
