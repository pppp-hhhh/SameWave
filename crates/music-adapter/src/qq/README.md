# music-adapter::qq

QQ音乐适配器。

状态：

- 默认走 `live/` 社区 Web，已打通**综合搜索、歌曲详情、vkey 取流、播放校验、
  LRC 歌词、热门/最新评论、相似歌曲、歌单读取、专辑/歌手详情、个人账号资料**；
- 已补齐**歌单广场/推荐歌单、每日推荐、私人 FM、音乐电台、搜索建议、热搜、
  歌词检索**；歌词检索结果带命中片段，并清理 `<em>` 标签与换行；
  搜索结果里的 `desc` 会解析成 `Track.credits`（作词/作曲/编曲）；
- 已实现**官方榜单**、**歌单写操作**（新建/改名/描述/标签/加删曲目/删除）
  与**红心喜欢/取消喜欢**；榜单对外 ID 使用 `top:<topId>`，写操作前会把公开
  `tid` 解析成账户内部 `dirId`；
- 已实现**手机 QQ 扫码**、**微信扫码**与**浏览器 Cookie 导入**；登录态过期
  （`11106/11107/11108/11109` 等）会单飞刷新一次票据并重试原请求；
- 已实现 **MV 详情与播放取流**：详情 `VideoDataServer/get_video_info_batch`，
  清晰度与直链 `gosrf.Stream.MvUrlProxy/GetMvUrls`；`freeflow_url` 为完整 mp4 地址，
  `url[]` 常只是 CDN 基址，不能直接播放；
- 已实现**长音频 / 播客**：列表 `music.longRadio.recommend/getRadioList`，
  节目复用专辑曲目接口；长音频 ID 与音乐电台 ID 不混用；
- 已实现**评论写操作**：旧版 H5 `fcg_global_comment_h5.fcg` 发评论/删除，
  `fcg_global_comment_praise_h5.fcg` 点赞/取消赞，不实现 zzc/ag-1 签名；
- **歌单迁移**由 `music-service::migrate` 提供，CLI 入口为 `music migrate`，
  默认 dry-run，`--execute` 才创建目标歌单并写入；
- `Platform::capabilities()` 打开 `playlist_square`、`toplist`、`playlist_write`、
  `liked_songs`、`liked_write`、`album_detail`、`artist_detail`、`mv_detail` 与
  `daily_recommendations`；CLI 与 TUI 共用这些入口。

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
cargo run -- login qq --method wechat-qr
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
music refresh qq                         # 刷新票据并续存 Cookie
music logout qq                          # 删除本地会话
```

导入会先解析 `uin` / `qm_keyst` / `skey`，再调用 `GetLoginUserInfo` 校验；
只有上游明确返回登录态时才写入会话文件，失败不会覆盖旧会话。微信扫码走
`open.weixin.qq.com/connect/qrconnect` 授权页 + OpenWeChat 长轮询，再用
`music.login.LoginServer/Login` 换 `musickey` / `str_musicid` / refresh token；
换票字段按 `str_musicid` 优先，避免大整数精度丢失。

TUI 内按 `l` 打开统一登录选择：先选平台，再选登录方式。QQ 扫码走同一条
授权链路；手机 QQ 的 PNG 与微信的 JPEG 都会先解码并在终端绘制二维码，
解码失败时才回退到系统图片查看器。申请二维码有 15 秒超时，不会长期停在
“正在申请二维码”。弹窗内显示状态，`r` 重新获取、`Esc` 取消。Cookie 导入在 TUI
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
cargo run -- comment post 晴天 --content "好听"
cargo run -- comment like <评论ID>
cargo run -- comment delete <评论ID>
cargo run -- account qq
cargo run -- playlist mine -p qq
cargo run -- playlist search 华语经典 -p qq
cargo run -- playlist show 1169459379 -p qq
cargo run -- playlist tracks 1169459379 -p qq --limit 20
cargo run -- playlist square -p qq -l 5
cargo run -- playlist toplist -p qq -l 10
cargo run -- playlist show -p qq top:26
cargo run -- playlist tracks -p qq top:26 --limit 10
cargo run -- playlist create -p qq "我的歌单"
cargo run -- playlist rename -p qq 1169459379 "新名字"
cargo run -- playlist tags -p qq 1169459379 "流行,7"
cargo run -- playlist add -p qq 1169459379 0039MnYb0qxYhV
cargo run -- playlist like -p qq 0039MnYb0qxYhV
cargo run -- playlist liked -p qq -l 20
cargo run -- recommend daily -p qq -l 30
cargo run -- recommend fm -p qq -l 15
cargo run -- recommend playlists -p qq -l 12
cargo run -- radio list -p qq
cargo run -- radio tracks 199 -p qq -l 20
cargo run -- radio long-audio -p qq -l 5
cargo run -- radio long-audio-tracks 17314215 -p qq -l 5
cargo run -- suggest 晴天 -p qq
cargo run -- suggest --hot -p qq
cargo run -- search 雨下整夜 -c lyric -p qq
cargo run -- album 叶惠美 -p qq --tracks 20
cargo run -- artist 周杰伦 -p qq --songs 20 --albums 10
cargo run -- mv 晴天 -p qq --br 720
```

凭据来源与端点覆盖：

| 环境变量 | 说明 |
|---|---|
| `QQ_COOKIE` | 浏览器复制的完整 Cookie（推荐） |
| `QQ_UIN` | 账号 UIN，可与下面的票据组合 |
| `QQ_QM_KEYST` / `QQ_QQMUSIC_KEY` | 音乐票据 |
| `QQ_SKEY` | 用于计算 `g_tk` |
| `QQ_GUID` | 设备标识，缺省 `10000` |
| `QQ_ENDPOINT` | 测试用网关地址，缺省 `https://u.y.qq.com/cgi-bin/musicu.fcg` |
| `QQ_DESC_ENDPOINT` | 歌手简介 XML 地址，缺省 `https://c.y.qq.com/splcloud/fcgi-bin/fcg_get_singer_desc.fcg` |
| `QQ_PUBLIC_PLAYLIST_ENDPOINT` | 旧版公开歌单详情，用于 `tid -> dirId` 回退解析 |
| `QQ_SUBSCRIBE_ENDPOINT` | 旧版歌单收藏 / 取消收藏接口 |
| `QQ_COMMENT_ENDPOINT` | 旧版 H5 评论发表 / 删除接口 |
| `QQ_COMMENT_PRAISE_ENDPOINT` | 旧版 H5 评论点赞接口 |
| `QQ_SKIP_VERIFY=1` | 跳过 Range 播放校验（默认不跳过） |

Cookie 解析同时识别 `uin` / `p_uin` / `qqmusic_uin` / `wxuin` / `pt2gguin`，
仅暴露 `pt2gguin` 的浏览器 Cookie 也能正确判定登录态。

没有 Cookie 时仍允许匿名搜索、详情与探测；此时空 `purl` 会映射为
`Availability::NeedsAccount` / `PlatformError::Unauthorized`，不会伪造播放地址。

综合搜索会带一个 18 位 `searchid`（对齐社区生成方式）。上游偶发
`code=2001` 时最多重试 5 次；仍失败会原样报错，不会伪造空结果。返回的
`<em>` 等高亮标签在映射层清理，结果条数按 `-l/--limit` 截断，但受上游
预览条数约束。

## 榜单与歌单写操作

榜单列表走 `music.musicToplist.Toplist/GetAll`，详情走 `GetDetail`。榜单也是
歌单，但对外必须带前缀：

```text
top:<topId>       例如 top:26
```

`playlist show/tracks -p qq top:26` 会读取榜单详情；`top:*` 永远拒绝编辑、删除、
加删曲目和收藏操作，不会把它误当成普通 `tid`。

普通歌单有两个 ID：

- `tid`：可分享的公开歌单 ID，读取用 `disstid=<tid>`；
- `dirId`：账户内部目录 ID，写操作必须用它。

写流程先用 `GetPlaylistByUin` 找当前账号记录，再用 `CgiGetDiss` 的
`dirinfo.dirid`，最后才回退到旧版 `fcg_ucc_getcdinfo_byids_cp.fcg`。公开
`tid` 解析不到内部 `dirId` 时明确报错，不会猜一个值。

写接口要点：

- 新建：`PlaylistBaseWrite/AddPlaylist`；响应只有 `dirId` 时按账户歌单反查
  真实 `tid`，查不到就失败；
- 编辑：`EditPlaylist` 使用 `mask=95`，保留原描述/封面/隐私设置与已知标签；
- 标签：`dirNewtaglist` 是逗号分隔的数字标签 ID，不是中文标签名；中文名会先查
  现有标签或 `srfDissInfo.aiDissInfo/uniform_get_Dissinfo` 标签库；
- 加删曲目：`PlaylistDetailWrite/AddSonglist|DelSonglist`，先把 `songmid` 走详情
  转成数字 `songId + songType`；
- `80092` 按“歌曲已存在/不存在”幂等处理，其余业务码照常报错；
- “我喜欢”固定 `dirId=201`，红心状态由
  `SongFavRead/IsSongFanByMid` 读取；写入后必须再读一次，状态没变就报
  `BadResponse`，不能只凭 `code=0` 宣告成功；
- 收藏他人歌单走旧接口 `fcg_qm_order_diss.fcg`，`optype=1` 收藏、`2` 取消。

当前 wiremock 已覆盖新建、`dirId -> tid` 反查、编辑字段、数字标签、加删曲目、
`80092`、红心读回、收藏/取消收藏与续期重试。真实账号写操作仍需用户自己的
登录态验证；本仓库测试不会调用真实写接口。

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
| 歌单详情 / 曲目 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.srfDissInfo.DissInfo/CgiGetDiss` | 已实现（读取自动翻页；写入见下表） |
| 我的歌单 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musicasset.PlaylistBaseRead/GetPlaylistByUin` | 已实现 |
| 会员状态 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `VipLogin.VipLoginInter/vip_login_base` | 已实现 |
| 关注歌手数 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.concern.RelationList/GetFollowSingerList` | 已实现 |
| 榜单列表 / 详情 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musicToplist.Toplist/GetAll`、`GetDetail` | 已实现；对外 ID `top:<topId>` |
| 专辑详情 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musichallAlbum.AlbumInfoServer/GetAlbumDetail` | 已实现 |
| 专辑曲目 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musichallAlbum.AlbumSongList/GetAlbumSongList` | 已实现（按 `begin/num` 分页） |
| 歌手详情 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musichallSinger.SingerInfoInter/GetSingerDetail` | 已实现（`singer_mids` 数组） |
| 歌手热门歌曲 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `musichall.song_list_server/GetSingerSongList` | 已实现（`order=1`） |
| 歌手专辑 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musichallAlbum.AlbumListServer/GetAlbumList` | 已实现 |
| 歌手简介 | `https://c.y.qq.com/splcloud/fcgi-bin/fcg_get_singer_desc.fcg` | 旧版 XML | 已实现（可 `QQ_DESC_ENDPOINT` 覆盖） |
| 评论读取 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.globalComment.CommentRead/GetHotCommentList`、`GetNewCommentList` | 已实现（只读） |
| 评论写操作 | `https://c.y.qq.com/base/fcgi-bin/` | `fcg_global_comment_h5.fcg`、`fcg_global_comment_praise_h5.fcg` | 已实现（需登录；300 字上限） |
| 相似歌曲 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.recommend.TrackRelationServer/GetSimilarSongs` | 已实现 |
| 歌单广场 / 推荐歌单 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.playlist.PlaylistSquare/GetRecommendFeed` | 已实现 |
| 每日推荐 Feed | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.recommend.RecommendFeed/get_recommend_feed` | 已实现（需登录；`subtype=510`） |
| 私人 FM | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.radioProxy.MbTrackRadioSvr/get_radio_track` | 已实现（需登录） |
| 音乐电台列表 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `pf.radiosvr/GetRadiolist` | 已实现 |
| 音乐电台曲目 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `pf.radiosvr/GetRadiosonglist` | 已实现 |
| 长音频 / 播客列表 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.longRadio.recommend/getRadioList` | 已实现（`pos=6`） |
| 长音频节目 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `AlbumInfoServer/GetAlbumDetail`、`AlbumSongList/GetAlbumSongList` | 已实现（长音频 ID 直接当专辑 ID） |
| 搜索建议 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.smartboxCgi.SmartBoxCgi/GetSmartBoxResult` | 已实现 |
| 热搜 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.musicsearch.HotkeyService/GetHotkeyForQQMusicMobile` | 已实现 |
| 歌词检索 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `music.search.SearchCgiService/DoSearchForQQMusicDesktop` | 已实现（`search_type=7`） |
| 新建 / 编辑 / 删除歌单 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `PlaylistBaseWrite/AddPlaylist`、`EditPlaylist`、`DelPlaylist` | 已实现（需登录） |
| 歌单加删曲目 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `PlaylistDetailWrite/AddSonglist`、`DelSonglist` | 已实现（`songId + songType`） |
| 红心状态 / 喜欢列表 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `SongFavRead/IsSongFanByMid`、`dirId=201` | 已实现（写入后读回确认） |
| 收藏 / 取消收藏歌单 | `https://c.y.qq.com/folder/fcgi-bin/fcg_qm_order_diss.fcg` | `optype=1/2` | 已实现（需登录） |
| 票据续期 | `https://u.y.qq.com/cgi-bin/musicu.fcg` | `QQConnectLogin.LoginServer/QQLogin`、`music.login.LoginServer/Login` | 已实现（单飞刷新一次） |

## 音质与 vkey 文件名

QQ 的取流方式与其他两家差异最大：先用 `fileType` 前缀 + MID 拼出文件名，
再请求 vkey 服务。映射定义在 `load.rs` 与 `live/load.rs` 的 `file_type`：

| 统一档位 | fileType | 实际格式 |
|---|---|---|
| `Low128` | `M500` | MP3 128k |
| `High320` | `M800` | MP3 320k |
| `Flac` | `F000` | FLAC |
| `Flac24Bit` | `RS01` | Hi-Res FLAC（QQ 无独立 24bit 档） |
| `HiRes` | `RS01` | Hi-Res FLAC |
| `ViperAtmos` / `ViperClear` / `ViperTape` / `Dsd` | 无 | QQ 不提供这些档位 |

其他常见前缀：`C400` = AAC/M4A ~96k，`C600` = AAC/M4A ~192k，
`A000` = APE，`AI00` = 臻品母带，`O800` = OGG 320k。

**128k/320k 不是一律 AAC。** `M500`/`M800` 是 MP3，`C400` 才是 AAC。
实际格式应按返回的 `purl` 或 `midurlinfo[].filename` 前缀判断。

`file_type` / `build_filename` 对 QQ 不支持的档位返回 `None`，由
`music-service` 的换源降级链尝试下一档，而不是伪装成 `RS01`。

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

## MV 详情与播放

详情与取流都在 `live/mv.rs`：

```text
video.VideoDataServer / get_video_info_batch
gosrf.Stream.MvUrlProxy / GetMvUrls
```

- 详情主键是 `vid`，不是数字 `sid`；`singers`、`cover_pic`、`duration`、
  `playcnt`、`pubdate` 与 `desc` 按真实字段映射；
- `GetMvUrls` 固定 `request_typet=10001 / addrtype=3 / format=264`，业务块 key
  为 `getMvUrl`；
  `mp4[].filetype` 10/20/30/40/50/60 对应 360/480/720/1080/1440/2160；
- `mp4[].freeflow_url[]` 是完整 HTTPS mp4 地址，优先使用；`url[]` 通常只是
  CDN 基址，只有带文件路径或 `fname` 时才回退使用；
- 请求清晰度不存在时选不高于它的最高档；全档都不可用时，匿名返回
  `Unauthorized`，登录态返回 `Unavailable`，不伪造直链；
- 详情可用 `cargo run -- mv <关键词> --from qq` 验证，TUI 在 MV 搜索结果的
  详情页按 Enter 取流并由系统播放器打开。

## 长音频 / 播客

- 列表：`music.longRadio.recommend/getRadioList`，参数 `pos=6`，匿名可用；
  响应 `req_0.data.radioList[]`，映射 `id/title/subtitle/cover` 与
  `miscellany.anchor/recommend`；
- 节目：长音频 ID 就是专辑 ID，复用
  `music.musichallAlbum.AlbumInfoServer/GetAlbumDetail` 与
  `AlbumSongList/GetAlbumSongList`；`GetChannelPageV2` 需要 App 签名信封，
  本项目不使用；
- 长音频 ID 与音乐电台 `pf.radiosvr` 的 ID 是两套体系，不能互传。

```bash
cargo run -- radio long-audio -p qq -l 5
cargo run -- radio long-audio-tracks 17314215 -p qq -l 5
```

## 评论写操作

写操作走旧版 H5 GET，不需要 zzc/ag-1 签名：

- 发评论：`fcg_global_comment_h5.fcg`，`cmd=1`、`biztype=1`、
  `topid=<数字 song_id>`、`content=<正文>`；
- 删除评论：同端点，`cmd=3`、`commentid=<评论 ID>`；
- 点赞 / 取消赞：`fcg_global_comment_praise_h5.fcg`，`cmd=1` / `cmd=2`。

未登录会在发请求前返回 `Unauthorized`；响应 `code=1000` 同样按未登录处理。
正文 trim 后不能为空，最多 300 字。CLI：

```bash
cargo run -- comment post 晴天 --content "好听"
cargo run -- comment like <评论ID>
cargo run -- comment like <评论ID> --undo
cargo run -- comment delete <评论ID>
```

评论接口使用 Cookie 与 `g_tk`，不要对真实账号做未确认的写操作；离线测试只发
wiremock 请求。

## 票据续期

登录票据过期时，`QqClient` 先检查本地是否仍具备登录态，然后在单飞锁内刷新
票据并重试原请求一次。并发请求只会触发一次刷新：

- 手机 QQ 网页登录：`QQConnectLogin.LoginServer/QQLogin`，使用 `uin` /
  `musickey` 换新；
- 微信 / 移动端登录：`music.login.LoginServer/Login`，使用
  `str_musicid`、`refresh_token`、`refresh_key`、`openid`、`access_token`；
- 浏览器导出的网页 Cookie 常把换票材料写成 `psrf_qqrefresh_token`、
  `psrf_qqaccess_token`、`psrf_qqopenid`、`psrf_qqunionid`；解析时映射到
  标准字段，显式标准字段优先，避免刷新后旧别名覆盖新值；
- 响应可同时从 `Set-Cookie` 与 JSON 合并新票据/续期材料；
- 只有票据确实发生变化才算成功；刷新成功才写回 `0600` 会话文件，并替换内存
  中的共享 `QqAuth`；
- 刷新失败直接返回原始 `Unauthorized`，不会无限重试，也不会回退成 mock 数据。

手动刷新入口：

```bash
cargo run -- refresh qq
```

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
| 长音频 ID 不是电台 ID | 播客节目走专辑接口；传给 `pf.radiosvr` 会报错 |
| 评论写接口是旧 H5 | 不需要 zzc/ag-1；`code=1000` 按未登录处理 |
| 歌词必须请求明文 | `crypt=1` 返回加密串而非 LRC；实现固定 `crypt=0`，兼容 Base64 与明文两种返回 |
| 歌词只做 LRC | `qrc=0`；QRC 逐字歌词与翻译时间轴解密不在本项目范围 |
| “我喜欢”是特殊歌单 | 目录 ID 固定 `201`；详情必须传 `disstid=0&dirid=201`，对外统一显示 ID 为 `201` |
| 歌单有两个 ID | `tid` 是可分享的歌单 ID，`dirId` 是账户内目录 ID；删歌单 / 加歌接口用 `dirId` |
| 歌单详情会分页 | `song_begin` / `song_num` 翻页，`hasmore` 判断是否继续；不能只取第一页当全量 |
| 榜单 ID 必须加前缀 | 对外统一 `top:<topId>`；不要把 `topId` 当普通 `tid` 写入 |
| 标签字段是数字 ID | `dirNewtaglist` 用逗号分隔数字 ID，中文名必须先查标签库 |
| 写后必须读回 | 红心写入即使 `code=0` 也要再查 `m_fan`，防止服务端未落库 |
| 80092 不是失败 | 加曲重复/删曲不存在按幂等处理 |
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
| `musicid` / `str_musicid` | 微信登录的数字账号标识；续期时优先于 `uin` |
| `openid` / `unionid` | 微信/联合登录身份 |
| `refresh_token` / `refresh_key` | 微信续期材料 |
| `access_token` | 联合登录访问令牌 |
| `expired_at` | 票据过期时间（若上游返回） |

`g_tk` 由 `skey` 计算（`hash33(skey, 5381) & 0x7FFFFFFF`），不是独立字段。
凭据可从环境变量读入内存，或由扫码登录写入 `0600` 会话文件；不打印、不进日志、
不进埋点。续期成功后会替换内存中的共享登录态并写回同一会话文件。

## 官方 OpenAPI 的边界

官方 OpenAPI 面向商务合作方，**暂不支持个人开发者申请接入**。官方提供搜索、
歌曲详情/播放、歌单、榜单、专辑、歌手、推荐、MV、电台、长音频、最近播放和热词，
但**不提供评论、弹幕、歌词海报等 UGC**，播放链接有效期 24 小时且禁止服务端缓存。

官方签名、社区 `zzc` / `ag-1` 和 QRC 解密均不在本项目实现范围内。
