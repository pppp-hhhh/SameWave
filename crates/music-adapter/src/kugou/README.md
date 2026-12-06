# music-adapter::kugou

酷狗音乐适配器。

官方 SDK 与社区路由是两套体系，接入边界见
[docs/KUGOU_RESEARCH.md](../../../../docs/KUGOU_RESEARCH.md)。

## 状态

- 酷狗统一实现是 `live::KugouLivePlatform`。CLI/TUI 默认注册，无需开关。
- 默认走公开移动端接口：**搜索（6 类）**、**歌曲信息/免费曲取流**、
  **歌词搜索与 LRC/KRC 下载**；匿名即可用。
- `KUGOU_SIGN_SALT` 与 `KUGOU_URL_KEY_SALT`（环境变量或 macOS Keychain）
  同时就绪时自动切到社区网关，使用权益探测与签名取流；签名通道失败或触发
  SSA 时自动回退公开接口，不尝试绕过设备验证。
- 登录支持 App 扫码、手机验证码、微信扫码、会话导入与 token 刷新；扫码仍使用
  独立的登录签名材料，可用环境变量或 macOS Keychain。
- 设备注册已接入：`register_device()` 调用官方
  `/risk/v3/r_register_dev` 刷新 `dfid`，CLI 入口为
  `music kugou-device register` / `status`；注册成功不代表 SSA 已通过。
- 歌单读取与写入已接入：公开歌单详情/曲目匿名可读，我的歌单、用户歌单曲目
  与全部写操作走社区网关并要求登录。支持新建、改名、描述、标签、加歌、删歌、
  删除、收藏与取消收藏；写操作目前由 wiremock 契约测试覆盖，未对真实账号
  执行创建/删除等变更。
- 详情、MV、评论、相似歌曲、歌单广场、官方榜单、每日推荐、私人 FM、场景音乐、
  电台/长音频、搜索建议/热搜/默认搜索词已接入社区网关；缺签名材料时明确报
  配置错误，不伪造空结果。
- 账号页已接入概要、资料、听歌历史、云盘、关注歌手与粉丝；会员状态在线刷新
  失败时保留本地值或标记为未知，不阻断账号页。
- `Platform::capabilities()` 已开启歌单搜索/我的歌单/歌单广场/官方榜单/歌单写入
  与专辑、歌手、MV 详情；TUI 可进入这些页面。
- 2026-12-06 已完成真实联网复测：六类搜索、歌曲/专辑/歌手详情、MV 详情与
  720p 直链、评论/相似歌曲、歌单广场/官方榜单、每日推荐/私人 FM/场景音乐、
  电台/长音频、搜索建议/热搜、听歌历史/云盘接口、关注歌手数均可用；
  默认搜索词接口正常，但当前账号上游返回 `null`。公开接口与社区网关的
  设备验证边界仍以下文为准。

## 概念版（lite）

设置 `KUGOU_EDITION=lite`（也接受 `concept` / `youth`）会把客户端身份切到
酷狗概念版：appid `3116`、clientver `11440`、搜索 clientver `201`、取流
`page_id`/`pid`/`ppage_id` 使用概念版常量，二维码轮询也改用平台 appid
`3116`。概念版不是标准版换皮，token 和部分云接口按客户端隔离。
账号数据（收藏、歌单、历史）互通，但 VIP 权益不互通：标准版 VIP 不会自动
变成概念版 VIP，概念版签到/活动领的 VIP 也不等于标准版 VIP。

已接入的身份层与可播性判断：

- 概念版 `status=1` 且 `privilege≠0` 的 128k 条目按「免费听」判为可播；
  `status=0` 的付费曲仍会判为需账号，尚未按社区 `privilege_lite` 的
  无条件免费听逻辑处理；320/无损仍需要概念版 VIP，蝰蛇三档需要超级 VIP；
- `39901` 映射为概念版会员/付费拦截；
- 二维码扫码登录可拿到概念版 token。

尚未接入：

- 概念版独立签名盐与 `youth`/`concepts` 端点签名上下文；当前仍是一套
  `KUGOU_SIGN_SALT` 走所有网关请求；
- 概念版 token 刷新仍发送 `t1=0`、`t2=0`，且不带 `dev`，没有概念版独立的
  AES 设备参数；
- 概念版 128k/320k 的 OGG 资源与 `/v1/authorization` → `/tracker/v5/url`
  Auth 取流链；
- 发现页卡片、AI 免费听、场景 Radio、概念版听歌排行与历史云同步；
- 超级 VIP / 蝰蛇档位的细分权益模型；
- 概念版专属的离线 fixture。

因此 `KUGOU_EDITION=lite` 目前只覆盖身份切换、扫码登录、公开接口和部分
128k 免费听判断，不能宣称概念版 VIP 取流或 AI 免费听已经打通。接口事实与
完整端点表见 [docs/KUGOU_RESEARCH.md](../../../../docs/KUGOU_RESEARCH.md)
的「3.11 概念版」。

## 默认公开接口

| 能力 | 端点 | 说明 |
|---|---|---|
| 搜索单曲/专辑/歌手/歌单/MV | `https://mobileservice.kugou.com/api/v3/search/{song,album,singer,special,mv}` | 匿名可用，`format=json` |
| 歌词搜索 | `https://lyrics.kugou.com/search` | 返回 `id` + `accesskey` 候选 |
| 歌词下载 | `https://lyrics.kugou.com/download` | 优先 KRC 逐字歌词；解码或解析失败回退 base64 LRC |
| 歌曲信息 / 免费曲取流 | `https://m.kugou.com/app/i/getSongInfo.php` | 只接受非空 `url`；付费/会员曲明确报需账号 |

公开接口不发送账号 Cookie。移动搜索偶发 5xx 时做有限重试；付费曲不伪造 URL。
公开接口不覆盖歌曲/专辑/歌手/MV 详情、榜单、推荐、评论与歌单写操作；这些能力
需要社区网关签名材料。缺材料时 `require_gateway()` 返回 `Config`，CLI 会提示先
运行 `music kugou-salt sync` 或检查对应环境变量。

## 社区网关（签名模式）

网关为 `https://gateway.kugou.com`，通过 `x-router` 头路由到不同后端。
设备字段、请求签名和取流 key 的实现留在本平台目录内；代码不内置真实盐值、
设备指纹或 `kg-*` 指纹头，签名材料与设备标识只从环境变量注入内存，不写盘、
不进日志、不进测试。

| 能力 | 端点 | `x-router` | 方法 |
|---|---|---|---|
| 搜索单曲 | `/v2/search/song` | `complexsearch.kugou.com` | GET |
| 搜索专辑 | `/v1/search/album` | `complexsearch.kugou.com` | GET |
| 搜索歌手 | `/v1/search/author` | `complexsearch.kugou.com` | GET |
| 搜索歌单 | `/v1/search/special` | `complexsearch.kugou.com` | GET |
| 搜索 MV | `/v1/search/mv` | `complexsearch.kugou.com` | GET |
| 搜索歌词条目 | `/v1/search/lyric` | `complexsearch.kugou.com` | GET |
| 权益 / 可播性 | `/v2/get_res_privilege/lite` | `media.store.kugou.com` | POST |
| 取流 | `/v5/url` | `trackercdn.kugou.com` | GET |
| 歌曲详情 | `/v1/audio/audio` | `kmr.service.kugou.com` | POST |
| 专辑详情 / 曲目 | `/kmr/v2/albums`、`/v1/album_audio/lite` | `openapi.kugou.com` | POST |
| 歌手详情 / 热门歌曲 / 专辑 | `/kmr/v3/author`、`/kmr/v1/audio_group/author`、`/kmr/v1/author/albums` | `openapi.kugou.com` | POST |
| MV 详情 / 播放 | `/v1/video`、`/v2/interface/index` | `kmr.service.kugou.com`、`trackermv.kugou.com` | POST / GET |
| 歌曲评论 | `/mcomment/v1/cmtlist` | — | POST |
| 相似歌曲 | `/v3/album_audio/related` | `openapi.kugou.com` | GET |
| 官方榜单列表 / 详情 / 曲目 | `/ocean/v6/rank/list`、`/ocean/v6/rank/info`、`/openapi/kmr/v2/rank/audio` | `openapi.kugou.com` 等 | GET / POST |
| 歌单广场 | `/v2/special_recommend` | `specialrec.service.kugou.com` | POST |
| 每日推荐 / 私人 FM | `/everyday_song_recommend`、`/v1/rcmd_list` | `everydayrec.service.kugou.com`、`fm.service.kugou.com` | POST |
| 场景音乐 | `/scene/v1/scene/audio_list` | — | POST |
| 电台 / 长音频 | `/v1/class_fm_song`、`/v1/app_song_list_offset`、`/longaudio/v1/album/list`、`/longaudio/v2/album_audios` | `fm.service.kugou.com` 等 | POST / GET |
| 搜索建议 / 热搜 / 默认词 | `/v2/getSearchTip`、`/api/v3/search/hot_tab`、`/searchnofocus/v1/search_no_focus_word` | `searchtip.kugou.com`、`msearch.kugou.com` | GET / POST |

场景音乐先读 `/scene/v1/scene/list` 的 `music_tag.module_id` 与
`music_tag.module_extra[].tag_id`，再带 `scene_id`、`module_id`、`tag`
调用 `/scene/v1/scene/audio_list`；CLI 不填模块/标签时自动取第一组。
搜索建议的真实字段是 `RecordDatas[].HintInfo`；默认搜索词上游在
`data.fallback` 返回对象或 `null`。电台条目藏在
`data.class_list[].fmlist[]`，FM 曲目在 `data[].songs[]`，长音频列表在
`data.data_list[]`，长音频曲目请求需要 `kg-tid: 78`。

`/v6/priv_url` 未接入：社区文档明确提示它返回的音频存在加密，当前无法可靠
解码，不能直接交给播放器。

签名模式下 `/v1/search/lyric` 只返回歌词条目；默认模式的 `Platform::lyric`
走 `lyrics.kugou.com/search` + `/download`，下载 base64 LRC 并解析。

## 歌单与账号

| 能力 | 端点 | `x-router` | 方法 | 说明 |
|---|---|---|---|---|
| 公开歌单详情 | `/v3/get_list_info` | `pubsongs.kugou.com` | POST | `global_collection_id`；匿名可读 |
| 公开歌单曲目 | `/pubsongs/v2/get_other_list_file_nofilt` | — | GET | `global_collection_id`、`begin_idx`、`pagesize` |
| 我的歌单 | `/v7/get_all_list` | `cloudlist.service.kugou.com` | POST | `userid`、`token`；需要登录 |
| 用户歌单曲目 | `/v4/get_list_all_file_v3` | `cloudlist.service.kugou.com` | POST | `listid`、`userid`、`token` |
| 账号会员 | `https://kugouvip.kugou.com/v1/get_union_vip` | — | GET | `busi_type=concept`；失败不阻断本地账号页 |
| 用户资料 | `/v3/get_my_info` | `usercenter.kugou.com` | POST | 昵称、头像、签名、关注/粉丝数；关注歌手数由关注列表补齐 |
| 听歌历史 | `/playhistory/v1/get_songs` | — | POST | 需要登录；歌曲在 `data.songs[].info` |
| 云盘 | `/v1/get_list` | `mcloudservice.kugou.com` | POST | 需要登录；AES/RSA 加密载荷，当前账号为空 |
| 关注歌手 / 粉丝 | `/v4/follow_list`、`/v2/fans_list` | `relationuser.kugou.com` | POST | 需要登录 |
| 新建 / 改名 / 描述 / 标签 / 收藏 | `/cloudlist.service/v5/add_list`、`/v1/modify_list` | `cloudlist.service.kugou.com` | POST | 写操作需要登录 |
| 加歌 / 删歌 / 删除歌单 | `/cloudlist.service/v6/add_song`、`/v4/delete_songs`、`/v2/delete_list` | `cloudlist.service.kugou.com` | POST | 加歌前补 `album_id` / `mixsongid` |

公开歌单详情和曲目不需要 token，但和搜索一样需要社区网关的签名材料；缺失时
平台返回明确的配置错误，而不是伪造空结果。我的歌单和
用户歌单曲目还要求有效登录态；`20017` / `20018` 会映射为 `Unauthorized`，
CLI 会提示重新运行 `music login kugou` 扫码。过期后可运行
`music refresh kugou` 手动续期；AES 材料只从环境变量注入，失败仍
提示重新扫码。

公开歌单曲目接口的字段形态与搜索不同：歌名是 `name`（可能是
“歌手 - 歌名”），专辑在 `albuminfo.name`，封面是 `cover`，时长是
`timelen`（毫秒）。映射层会拆掉与歌手匹配的前缀，并统一换算为秒。

公开曲目列表还可能返回 `shield=1` 且没有 `hash` 的下架占位行。映射层跳过
这类行，但分页按上游原始行数推进，不会因短页提前停止，所以“详情标注
曲目数”可能大于“实际加载曲目数”；TUI 会明确显示 `M 首未加载（可能下架、
无音源或上游分页未返回）`，不会把占位行当成可播放曲目。

账号页的歌单数来自“我的歌单”；如果列表中出现「我喜欢」「我喜欢听的歌」
或「我喜欢的音乐」，其曲目数会作为收藏歌曲数展示，否则保持未知。

账号扩展入口：

```bash
music account kugou
music account kugou --history
music account kugou --cloud
music account kugou --follows
music account kugou --fans
```

歌单广场、榜单与写操作：

```bash
music playlist -p kugou square --cat 全部 --order hot
music playlist -p kugou toplist
music playlist -p kugou create "我的新歌单" --private
music playlist -p kugou rename <id> "新名字"
music playlist -p kugou desc <id> "描述"
music playlist -p kugou tags <id> 华语 流行
music playlist -p kugou add <id> <hash>...
music playlist -p kugou del <id> <hash>...
music playlist -p kugou subscribe <id>
music playlist -p kugou unsubscribe <id>
music playlist -p kugou delete <id> --yes
```

歌单广场的 `--cat` 同时接受数字 `categoryid` 与常用名称别名：`全部`/`推荐`、
`华语`/`国语`、`流行`、`古风`、`民谣`、`摇滚`、`电子`、`说唱`、`轻音乐`、
`粤语`、`日语`、`韩语`、`hires` 等。`华语` 映射到 `categoryid=84`，
与网易云的分类叫法保持可用。

歌单写操作走云歌单接口：新建/改名/描述/标签/收藏需要登录态与网关签名材料；
加歌与删歌会先读取曲目详情补齐 `album_id`、`album_audio_id`、`mixsongid`
或原始 `fileid`。接口成功码与空数据都会校验，失败不会伪装成功。

公开歌单曲目按上游原始行数推进 `begin_idx`，不会因为某一页映射后少于
`pagesize` 就提前停止。`shield=1` 占位行仍然跳过，但不会影响后续分页；
详情标注 `147` 首、实际加载 `143` 首时，差异来自 4 行下架占位，而不是漏页。
官方榜单曲目也按原始行数判断末页，`data.songlist[]` 中无法映射的记录不会
导致提前结束。

## 扫码登录

live 层提供 `KugouQrLogin`，与网易云同构：

| 步骤 | 端点 | 说明 |
|---|---|---|
| 取 key | `GET https://login-user.kugou.com/v2/qrcode` | `appid`、`type=1`、`plat=4`、`srcappid`、`qrcode_txt` |
| 生成二维码 | `https://h5.kugou.com/apps/loginQRCode/html/index.html?qrcode=<key>` | 本地渲染为终端二维码 |
| 轮询 | `GET https://login-user.kugou.com/v2/get_userinfo_qrcode` | `plat=4`、`appid`、`srcappid`、`qrcode` |

`data.status`：`0` 过期、`1` 等待扫码、`2` 已扫码待确认、`4` 授权成功
（返回 `token` 与 `userid`）。成功后会话写入
`~/.config/music-player/kugou-token.json`（Unix 下 0600），
`KugouLivePlatform::from_env()` 会自动合并；环境变量优先于文件。

签名材料分三项：登录、网关请求、取流 key。代码不内置真实盐值。解析顺序
都是“环境变量优先，macOS Keychain 兜底”：

1. 登录：`KUGOU_LOGIN_SIGN_SALT` → `KUGOU_WEB_SIGN_SALT` → Keychain
2. 网关：`KUGOU_SIGN_SALT` → Keychain
3. 取流 key：`KUGOU_URL_KEY_SALT` → Keychain

普通搜索、播放与 TUI 启动**不会**联网同步材料，酷狗公开接口可直接使用。
需要社区网关时显式运行 `music kugou-salt sync`；`music login kugou` 缺少
登录材料时也会尝试从固定社区源码版本同步三项材料。同步结果写入 macOS
Keychain，失败不影响公开接口。`KUGOU_SALT_AUTO=0` 可关闭登录时的自动同步。

手动控制：

```bash
music kugou-salt status          # 只看三项是否已配置，不显示值
music kugou-salt sync            # 从默认来源获取并写入 Keychain
music kugou-salt sync --force    # 强制刷新
music kugou-salt sync --source <URL>   # 覆盖来源
```

默认来源固定在社区仓库的一个版本，也可用 `KUGOU_SALT_SOURCE_URL` 覆盖。
下载优先用 HTTP 客户端；网络受限时会回退到系统 `curl`，因此会复用
`HTTPS_PROXY` / `ALL_PROXY` 或 `~/.curlrc` 中的代理设置。

手动输入入口仍保留：`music login kugou --reset-kugou-salt` 会提示隐藏输入
并覆盖登录材料。非 macOS 系统只支持环境变量。

入口：

```bash
music login kugou          # CLI：终端渲染二维码
music tui                  # TUI：按 L 打开酷狗扫码弹窗
music login kugou --method mobile-captcha --phone 13800000000 --send-code
music login kugou --method wechat-qr   # 需要 KUGOU_WX_APPID / KUGOU_WX_SECRET
music mv 晴天 --only kugou             # MV 详情、清晰度与直链
music recommend --platform kugou scene 1
music recommend --platform kugou scene 1 --tag 纯音乐
music radio --platform kugou long-audio
music suggest --platform kugou --default
```

扫码之外也可以导入另一台设备保存的会话 JSON，或删除本地会话：

```bash
music login kugou --list-methods
music login kugou --input-file kugou-token.json
music login kugou --input-stdin
music refresh kugou
music logout kugou
```

`token-import` 只做 JSON 结构与 `token` 非空校验；token 是否仍有效要等下一次
真实请求确认。导入、扫码与手机验证码登录都会保存为 `0600` 会话文件。
`music refresh kugou` 可用登录会话刷新 token，需要外部注入
`KUGOU_LOGIN_AES_KEY` / `KUGOU_LOGIN_AES_IV`。微信扫码已接入，需外部注入
`KUGOU_WX_APPID` / `KUGOU_WX_SECRET`；手机验证码登录需要
`KUGOU_LOGIN_SIGN_SALT`，短信接口可能另有风控。QQ 授权仍标记为 `Planned`。

登录成功后，后续命令会自动复用会话文件；网关签名材料缺失时仍使用公开接口，
不会伪造数据。

## 设备注册

扫码 token 解决账号登录，社区取流还会校验设备。设备注册入口：

```bash
music kugou-device status     # 只看登录态与 dfid/mid/uuid 是否完整
music kugou-device register   # 刷新 dfid 并写回会话
```

实现位于 `live/register.rs`：

- 端点：`POST https://userservice.kugou.com/risk/v3/r_register_dev`；
- 请求体：AES-128-CBC 加密的设备信息；`p` 参数由 RSA 加密
  `aes` / `uid` / `token`；
- 响应解密后校验 `status=1`，读取 `data.dfid`；
- 新 `dfid` 合并写回 `~/.config/music-player/kugou-token.json`，
  保留 token/userid/nickname/vip 字段，Unix 权限保持 0600；
- `RegisterReport` 的 `Debug` 与 CLI 输出只显示脱敏后的 `dfid`。

边界：注册只刷新设备标识。当前实测账号为 VIP、注册也成功，但 `/v5/url`
仍返回空；社区参考实现用同一 token 返回 `status=2` / `errcode=20028`
「本次请求需要验证」。因此 SSA 二次验证仍未通过，代码不会生成模拟行为
指纹，也不会使用 `edt` / `sid` 绕过；遇到验证时如实报错并回退公开接口。
另外核对社区 v1.6.3 的 Auth 链：`/v1/user_verify` → `/v1/authorization` →
`/tracker/v5/url`。用本项目 VIP token 实测，第一步 `/v1/user_verify` 返回
`35005 token invalid`，`/user/detail` 返回 `20018`，拿不到用户级 `auth`，
后续两步无法进行。该路径同样不构成可用的 VIP 播放方案。

### 跨机器

Keychain 只属于当前 macOS 用户，不会随仓库或会话文件同步。换一台电脑后：

- 需要社区网关时，在新机器上运行一次 `music kugou-salt sync`，把材料写入
  那台机器的 Keychain；离线或来源不可达时，可改用环境变量。
- 登录 token 与设备标识绑定当前设备，不建议直接复制 `kugou-token.json`；
  每台机器各自扫码一次更稳妥。
- 如果使用 iCloud Keychain 或密码管理器同步，请自行确认该条目是否同步；
  本工具不依赖同步，也不会把材料写到仓库目录。

## 顶层规划骨架

顶层 `detail`、`recommend`、`comment`、`rank`、`suggest`、`radio`、`mv`、
`lyric`、`playlist`、`user` 仍保留接口规划骨架，避免把平台差异摊到上层；
实际实现全部在 `live/` 同名模块内，`KugouLivePlatform` 只调用 live 实现。
搜索/取流/歌词/登录/设备注册也在 `live/` 内。

## 分类映射

定义在 `search.rs` 的 `CATEGORIES`：

| 统一分类 | 平台参数 | 端点 |
|---|---|---|
| 单曲 | `song` | `/v2/search/song` |
| 专辑 | `album` | `/v1/search/album` |
| 歌手 | `author` | `/v1/search/author` |
| 歌单 | `special` | `/v1/search/special` |
| MV | `mv` | `/v1/search/mv` |
| 歌词 | `lyric` | `/v1/search/lyric` |

单曲与其余分类的路径前缀不同（`/v2/` vs `/v1/`）。上游用路径区分类型，
不额外传 `type`；单曲和专辑另有自己的过滤参数。

## 音质映射

定义在 `load.rs` 的 `quality_param`：

| 统一档位 | 平台 `quality` |
|---|---|
| `Low128` | `128` |
| `High320` | `320` |
| `Flac` | `flac` |
| `Flac24Bit` | `flac` |
| `HiRes` | `high` |
| `ViperAtmos` | `viper_atmos` |
| `ViperClear` | `viper_clear` |
| `ViperTape` | `viper_tape` |
| `Dsd` | `super` |

当前社区 `/v5/url` 没有独立的 `flac24bit` 档位，24bit 与普通无损统一
用 `flac`；`hi-res` 用 `high`。蝰蛇全景声/蝰蛇母带/蝰蛇高清与 DSD 需要对应
账号权益，接口会如实回传上游拒绝；不能保证账号可播。实际音质仍以响应
`ext` / `bitrate` 回传，不按请求档位谎报。

## 环境变量

只列变量名，默认值或真实凭据不写进文档。

| 变量 | 作用 |
|---|---|
| `KUGOU_LIVE` | 兼容旧开关；酷狗现已默认启用 |
| `KUGOU_DFID` | 设备标识；缺省时生成随机本地值，会话文件可提供 |
| `KUGOU_MID` | 设备 mid；缺省时生成 32 位十六进制 |
| `KUGOU_UUID` | 设备 uuid；缺省为 `-` |
| `KUGOU_EDITION` | `standard`（默认）或 `lite` |
| `KUGOU_TOKEN` | 登录 token |
| `KUGOU_USERID` | 登录用户 id |
| `KUGOU_VIP_TOKEN` / `KUGOU_VIP_TYPE` | 会员标识 |
| `KUGOU_NICKNAME` | `status()` 展示名 |
| `KUGOU_BASE_URL` | 测试或代理用网关地址 |
| `KUGOU_APPID` / `KUGOU_CLIENTVER` | 覆盖客户端身份 |
| `KUGOU_SEARCH_CLIENTVER` | 覆盖搜索 clientver |
| `KUGOU_URL_CLIENTVER` | 覆盖取流 clientver |
| `KUGOU_PAGE_ID` / `KUGOU_PID` / `KUGOU_PPAGE_ID` | 覆盖取流页面参数 |
| `KUGOU_SIGN_SALT` / `KUGOU_URL_KEY_SALT` | 网关与取流 key 签名材料；缺少时回退 macOS Keychain |
| `KUGOU_SALT_AUTO` | 设为 `0` / `false` 关闭登录缺材料时的自动同步 |
| `KUGOU_SALT_SOURCE_URL` | 覆盖自动同步的来源 URL |
| `KUGOU_MOBILE_BASE_URL` | 公开搜索接口地址 |
| `KUGOU_SONGINFO_BASE_URL` | 公开歌曲信息/取流接口地址 |
| `KUGOU_LYRIC_BASE_URL` | 公开歌词接口地址 |
| `KUGOU_VIP_BASE_URL` | 会员状态接口地址 |
| `KUGOU_LOGIN_SIGN_SALT` | 扫码登录签名材料；`KUGOU_WEB_SIGN_SALT` 为别名，缺少时回退 macOS Keychain |
| `KUGOU_LOGIN_AES_KEY` / `KUGOU_LOGIN_AES_IV` | token 刷新与登录响应解密材料，仅从环境注入 |
| `KUGOU_WX_APPID` / `KUGOU_WX_SECRET` | 微信登录材料，仅从环境注入 |
| `KUGOU_LOGIN_BASE_URL` | 登录接口地址 |
| `KUGOU_LOGIN_APPID` / `KUGOU_LOGIN_SRCAPPID` | 登录接口客户端身份 |
| `KUGOU_LOGIN_PLATFORM_APPID` | 二维码文本与 token 对应的平台 appid |
| `KUGOU_LOGIN_CLIENTVER` | 登录接口 clientver |
| `KUGOU_LOGIN_USER_AGENT` | 登录接口 User-Agent |
| `KUGOU_TOKEN_FILE` | 会话文件路径 |
| `KUGOU_USER_AGENT` | 覆盖 User-Agent |

## 行为与降级

| 情况 | 行为 |
|---|---|
| 三项材料缺失 | 普通命令不联网，继续使用公开接口；需要网关时运行 `music kugou-salt sync` |
| 网关与取流 key 材料齐全 | 优先使用社区网关搜索/权益/取流；失败或 SSA 时回退公开接口 |
| 自动同步关闭（`KUGOU_SALT_AUTO=0`） | 不联网补材料，缺少时只用公开接口 |
| 无 token | `status()` 返回 `LoggedOut`，不联网 |
| 有 token | 本地返回 `LoggedIn`，昵称或 userid 作展示名 |
| 账号会员接口返回 20017 / 20018 | 账号页仍展示本地昵称/userid，会员状态为未知；CLI 提示重新扫码 |
| 我的歌单返回 20017 / 20018 | `Unauthorized`；CLI 提示运行 `music login kugou` |
| 二维码 `data.status=0` | `Unauthorized`，提示重新获取 |
| 二维码 `data.status=4` 但缺 token | `BadResponse`，不写入会话 |
| 登录 `error_code=20006` | `Config`，提示检查 `KUGOU_LOGIN_SIGN_SALT` |
| 设备注册缺少登录态 | `Unauthorized`，提示先 `music login kugou` |
| 设备注册缺少网关签名材料 | `Config`，提示先 `music kugou-salt sync` |
| 设备注册响应解密失败 / 缺 `dfid` | `BadResponse`，不写会话 |
| 设备注册成功但取流仍为空 | 可能是 SSA 未通过；不伪造 URL，不绕过验证 |
| `error_code` 152 / 20017 / 20018 | `Unauthorized` |
| `error_code` 20006 且 `error_msg` 含 `signature` / `签名` | `Config`，提示检查 `KUGOU_SIGN_SALT` / `KUGOU_DFID` |
| 其余 `error_code` 20006 / 20028 / 34139 | `RiskControl` |
| 网关返回 `error_msg` / `error` / `msg` | 按优先级进入错误文案，不再丢弃 |
| 响应头或响应体带 SSA | `RiskControl`，要求人工处理 |
| `error_code` 20030 | `Unavailable`（试听/播放次数用尽） |
| `url` 为空或缺失 | `Unavailable`，不当成功 |
| 权益 `status=0` 且 `pay_type>0` | `NeedsAccount`，随后尝试试听片段；若账号已是 VIP，提示可能是设备验证未通过 |
| 权益全为 `status=0` 且无付费标记 | `Unavailable` |
| 付费歌曲但可取试听 | `probe()` 用 `IsFreePart=1` 探测，返回 `Preview { seconds }` |
| 取流首次为空 | `play_url()` 重试一次 `IsFreePart=1` |
| 取流返回 SSA / `status=2` | `RiskControl`，明确要求人工验证，不绕过 |
| 请求 FLAC 但返回 MP3 | `PlayUrl.quality` 按响应 `ext`/`bitrate` 回传实际档位 |
| 请求 24bit 但响应无法区分 | 回传 `Flac`，不谎报 `Flac24Bit` |
| 直链带 `Expires` | 解析为 `PlayUrl.expires_in`，不持久化 |

## 测试

```bash
cargo test -p music-adapter kugou::live
```

全部使用 wiremock 固定响应，不访问真实酷狗。覆盖签名参数、`x-router`、
错误码、SSA、空 URL、试听截断、概念版免费听、CDN 过期时间与凭据脱敏；
固定响应同时覆盖真实大写字段 `AuthorId`/`MvID`/`Duration`/`SingerName` 等。
`kugou::live::features_tests` 覆盖歌曲/专辑/歌手详情、MV 详情与清晰度取流、
评论、相似歌曲、榜单、歌单广场、推荐、搜索建议、电台/长音频、账号扩展与
歌单写操作参数；KRC 解码和四种新增音质另有离线测试。
`kugou::live::login` 另有二维码创建、轮询状态、会话落盘与签名错误测试。
`kugou::live::register` 使用固定加密/响应 fixture 覆盖 AES 往返、RSA
公钥、设备字段回退、字符串 `status` 与错误文案；不访问真实注册接口。
`playlist_tests` 另覆盖短页混入 `shield` 占位行时继续分页，以及歌单广场
`华语` / `国语` / `流行` 等名称到 `categoryid` 的离线映射。

2026-12-05 另做过一次匿名只读复测：单曲、专辑、歌手、歌单、MV、歌词条目
六类搜索均返回真实结果，时长与歌手字段正确；权益探测与取流触发 SSA
设备验证，按 `RiskControl` 返回，未绕过。

2026-12-06 用登录后的 VIP 账号复测：专辑/歌手/歌曲详情、MV 720p 直链、
评论、相似歌曲、歌单广场、官方榜单、每日推荐、私人 FM、场景音乐、FM 电台、
长音频章节、搜索建议/热搜、听歌历史与关注歌手均返回真实结果。默认搜索词
接口正常但上游 `data.fallback` 为 `null`；云盘接口可解密，当前账号为空。
歌单写操作没有对真实账号执行，避免产生用户可见变更。

## 已知坑

| 坑 | 说明 |
|---|---|
| 主键是 32 位 hash | 不是数字 id，请求前转小写 |
| 搜索字段大小写混用 | 真实响应常见 `AuthorId`/`AuthorName`/`MvID`/`MvName`/`Duration` |
| 设备字段参与签名 | `dfid`/`mid`/`uuid` 丢了会报签名错误 |
| 设备注册不等于 SSA | 注册只刷新 `dfid`，VIP 取流仍可能要求二次验证 |
| SSA 二次验证 | 响应头 `ssa-code` 或响应体 `ssaCode` 都算命中 |
| 试听截断 | `IsFreePart` 控制是否只返回试听部分 |
| 权益与取流分离 | 先查权益，再取流；空 URL 不是错误码 |
| 标准版 / 概念版 | appid、clientver、token 不通用，不能混用 |
| 电台与长音频分家 | FM 与有声书是两套接口族 |

## 合规

这是个人自用工具。不分发账号凭据、不做账号池、不共享会员；不把音频
转存或缓存后对外提供；不在公开文档、源码或测试里写入真实凭据、签名盐值、
设备指纹或 `kg-*` 指纹头。
