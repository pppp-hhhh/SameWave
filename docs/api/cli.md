# music-cli

> 覆盖：`samewave` 二进制的命令、全局参数与退出码；该 crate 不导出库 API。
> 代码：`crates/music-cli/`
>
> [← API 索引](../API.md) · 相关：[music-core](core.md) · [music-adapter](adapter.md)

---

本 crate 只产出一个二进制 `samewave`，**不导出库 API**。无子命令时默认启动 TUI。

```bash
samewave                    # 无参数启动 TUI
samewave sources
samewave categories
samewave login [netease|qq|kugou] [--method <id>] [--phone <手机号>] [--country-code <代码>] [--email <网易邮箱>] [--captcha <验证码>] [--password-stdin] [--input-file <path>|--input-stdin] [--clear-session] [--list-methods]
samewave logout [netease|qq|kugou] [--all]
samewave refresh [netease|qq|kugou]
samewave account [netease|qq|kugou]
samewave kugou-salt sync [--source <URL>] [--force]
samewave kugou-salt status
samewave kugou-device status
samewave kugou-device register
samewave playlist search <关键词> [--limit N] [--offset N] [-p netease|kugou|qq]
samewave playlist <子命令>
samewave search <关键词> [-c <分类>] [--only <平台>] [-l <条数>]
samewave album  <关键词> [--pick N] [--from <平台>] [--only <平台>] [--tracks N]
samewave artist <关键词> [--pick N] [--from <平台>] [--only <平台>] [--songs N] [--albums N]
samewave song   <关键词> [--pick N] [--from <平台>] [--only <平台>] [--info] [--lyrics] [--comments N] [--new] [--similar N]
samewave comment post <关键词> --content <正文> [--pick N] [-p qq]
samewave comment <delete|like> <评论id> [-p qq]
samewave mv     <关键词> [--pick N] [--br 240|480|720|1080|2160] [--from <平台>] [--only <平台>]
samewave play   <关键词> [-q <音质>] [--only <平台>] [--from <平台>]
samewave migrate <源平台> <源歌单id> [--to qq] [--name <歌单名>] [--execute] [--private] [--search-limit N] [--batch-size N]
samewave local  scan <目录或文件...> [--index <路径>]
samewave local  list [关键词] [-l <条数>] [--index <路径>]
samewave local  search <关键词> [-l <条数>] [--index <路径>]
samewave local  play <路径或关键词> [--volume <0.0-1.0>] [--index <路径>]
samewave local  import <播放列表> [--index <路径>]
samewave local  export <播放列表> [-q <关键词>] [-l <条数>] [--index <路径>]
samewave local  status [--index <路径>]
samewave tui    [关键词] [-q <音质>] [--only <平台>] [--from <平台>]
samewave recommend <daily|fm|playlists> [-p netease|qq|kugou] [-l <条数>] [--offset N]
samewave radio <list|tracks <电台id>|long-audio|long-audio-tracks <长音频id>> [-p qq|kugou] [-l <条数>]
samewave suggest [关键词] [--hot] [-p qq|kugou] [-l <条数>]
```

平台选择参数（`search` / `play` / `tui` 共用同一解析逻辑）：

- `--only netease|kugou|qq`：硬过滤，搜索、探测和换源都只在该平台内进行；
  TUI 会把全局平台作用域锁定在该平台，`c` 不再切换；
- `-p` / `--platform`：`--only` 的兼容别名；
- `--from netease|kugou|qq`：不缩小范围，只把指定平台排到搜索结果首位；
- 同时指定 `--only` 与不同的 `--from` 会直接报错退出。

`local` 是唯一不联网的命令组。索引默认保存在
`~/.config/music-player/local-library.json`，可用 `MUSIC_LOCAL_INDEX` 或
`--index <路径>` 覆盖。

```bash
samewave local scan ~/Music ~/Downloads/album.flac
samewave local list -l 30
samewave local search 晴天
samewave local play 晴天
samewave local play ~/Music/晴天.flac --volume 0.5
samewave local export mix.m3u8 --query 周杰伦
samewave local import mix.m3u8
samewave local status
```

- `scan` 递归收集 MP3 / FLAC / M4A / AAC / OGG / WAV / APE 等格式，跳过隐藏目录
  与 `node_modules` / `target` / VCS 目录；按 `(大小, 修改时间)` 增量更新，只重新
  解析新增或变更文件；
- `list` / `search` 按标题、歌手、专辑与路径模糊匹配，空格分词后要求全部命中；
- `play` 接受现有音频路径或本地库关键词，使用 `AudioPlayer::load_file` 直接读盘
  解码；没有音频设备时走显式降级时间轴；
- `import` 支持 M3U/M3U8 与纯文本；相对路径按播放列表所在目录解析，网络条目会
  跳过并提示；纯文本按「歌手 - 歌名」匹配本地库；
- `export` 按扩展名写 M3U/M3U8 或纯文本，只写引用，不复制音频；
- `status` 显示索引路径、扫描根目录与曲目/专辑/歌手数。

`album` / `artist` / `song` 也支持 `--from` / `--only`，但因为详情数据是平台特有的，
显式指定任一参数时只查该平台，不会跨平台回退；都不指定时按
`netease → kugou → qq` 找到第一条可用结果。

全局参数：

- `--verbose`：输出 debug 日志；
- `--kugou-live`：兼容旧参数；酷狗默认启用，不再需要显式开启；
- `--help` / `--version`。

默认平台是网易云网页版、酷狗公开接口与 QQ 社区 Web。`login` 默认走网易云网页二维码并把 Cookie
保存到用户配置目录；`login` 会在终端渲染二维码并同时打印可复制的登录 URL，
`--only kugou` / `--from kugou` 可直接使用。

## `samewave login`

```bash
samewave login                         # 网易云网页二维码（默认）
samewave login netease --method mobile-password --phone 13800000000
samewave login netease --method mobile-captcha --phone 13800000000
samewave login netease --method email-password --email someone@163.com
samewave login netease --method mobile-password --phone 13800000000 --password-stdin
samewave login qq                      # QQ 互联网页授权二维码
samewave login qq --method wechat-qr   # QQ 音乐微信扫码授权
samewave login netease --method web-cookie
samewave login qq --method web-cookie   # 自动列出本机浏览器 profile 并选择
samewave login qq --method web-cookie --browser chrome --profile Default
samewave login kugou                   # 酷狗 App 扫码
samewave login kugou --method mobile-captcha --phone 13800000000 --send-code
samewave login kugou --method mobile-captcha --phone 13800000000 --captcha 123456
samewave login kugou --method wechat-qr
samewave login qq --list-methods       # 查看该平台全部登录方式与状态
samewave login qq --input-file cookies.txt   # 兼容脚本导入
samewave login netease --input-stdin         # 兼容脚本导入
samewave login kugou --input-file kugou-token.json
samewave refresh kugou                 # 用已保存会话刷新 token
samewave logout qq                     # 删除本地会话
```

- `--list-methods`：列出 `id / 类型 / 可用状态 / 说明`；`Planned` 入口会明确拒绝执行；
- `--method <id>`：指定登录方式，如 `web-qr`、`mobile-password`、
  `mobile-captcha`、`email-password`、`web-cookie`、`qq-qr`、`app-qr`、
  `wechat-qr`、`token-import`；省略时使用该平台第一个可用方式；
- `--phone <手机号>`：手机号登录参数（网易云 / 酷狗）；
- `--country-code <代码>`：网易云手机号登录的国家/地区码，默认 `86`；
- `--email <网易邮箱>`：网易云邮箱登录参数，仅接受网易邮箱账号；
- `--captcha <验证码>`：短信验证码；网易云不传时会真实发送并等待终端输入，
  酷狗需先执行 `--send-code`，再带验证码执行登录；
- `--send-code`：仅酷狗；向 `--phone` 发送短信验证码，不直接登录；
- `--password-stdin`：从 stdin 读取一行密码，适合脚本；默认用 `rpassword`
  隐藏输入。密码只在内存中计算 MD5，不落盘、不进命令历史或日志；
- `--browser <browser>`：从本机浏览器导入网易云 / QQ Cookie；可选
  `chrome|chromium|brave|arc|dia|edge|firefox|safari`。省略时会自动探测并列出
  可用浏览器 profile，在终端选择；
- `--profile <name>`：浏览器 profile 目录名或显示名，例如 `Default`、
  `Profile 1`；检测到多个 profile 时用于脚本明确选择；
- `--input-file <path>` / `--input-stdin`：兼容脚本导入。网易云 / QQ 读取
  Cookie 文本，酷狗读取 token 会话 JSON。
  `--input-file -` 也按 stdin 读取；输入没有回显，也不会写入日志；
- `--clear-session`：`samewave logout <平台>` 的兼容入口；删除该平台已保存的
  本地会话文件，不访问网络；
- `--refresh`：`samewave refresh <平台>` 的兼容入口；酷狗会调用
  `/v5/login_by_token` 真实刷新 token，QQ 会调用网页/微信续期接口刷新票据，
  网易云只做在线复核并续存 Cookie；
- `--reset-kugou-salt`：仅酷狗扫码登录使用，重新输入登录签名材料。

网易云与 QQ 的 Cookie 导入会先解析并调用 `status()` 校验，只有上游确认
`LoggedIn` 才写 `0600` 会话文件；`Expired` / `LoggedOut` 会报错且不覆盖旧文件。
酷狗 `token-import` 只校验 JSON 结构与非空 `token`，有效性在下一次真实请求时确认。
浏览器导入只读取本机 Cookie 数据库，不启动浏览器、不输出 Cookie 值。Chrome /
Edge 在 macOS 上可能触发系统钥匙串授权；Safari 需要终端具有“完全磁盘访问权限”。
网易云网页版支持二维码、浏览器 Cookie 导入、手机号 + 密码、手机号 + 短信验证码
与网易邮箱 + 密码；酷狗支持 App 扫码、手机验证码、微信扫码、token 会话导入与 token
刷新。酷狗微信扫码需要外部注入 `KUGOU_WX_APPID` / `KUGOU_WX_SECRET`。
QQ 支持手机 QQ 扫码、微信扫码与浏览器 Cookie 导入；酷狗的 QQ 授权仍未实现。

## `samewave logout`

```bash
samewave logout                 # 删除网易云本地会话（默认）
samewave logout kugou           # 删除酷狗本地会话
samewave logout qq              # 删除 QQ 本地会话
samewave logout --all           # 删除三个平台本地会话
```

`logout` 只删除本地会话文件，不访问网络；上游 token / Cookie 可能持续有效到
自然过期，不会伪造服务端注销。三个平台都保存为 Unix `0600`。

## `samewave refresh`

```bash
samewave refresh netease
samewave refresh qq
samewave refresh kugou
```

- 网易云：读取本地网页 Cookie，调用 `status()` 在线复核；成功则续存响应中
  刷新过的 Cookie，失败不写文件；
- QQ：读取会话文件、构造 `QqLivePlatform`，用网页 `QQLogin` 或微信
  `music.login.LoginServer/Login` 换取新票据；只有票据确实变化才写回 `0600`
  会话，失败返回原始 `Unauthorized`；
- 酷狗：调用 `/v5/login_by_token` 刷新 token，需要登录签名材料与 AES 材料；
  缺材料时会尝试自动同步，失败则提示运行 `samewave login kugou` /
  `samewave kugou-salt sync`。

网易云网页 Cookie 没有可交换的 refresh token，因此 `refresh` 的语义是“复核并
续存”；QQ 手机 QQ 登录用旧 `musickey` 续期，微信登录额外使用
`refresh_token/refresh_key/openid`。没有续期材料或上游拒绝时仍需重新扫码/导入。

`playlist` 默认使用网易云网页版；`-p/--platform kugou` 与 `qq` 支持读写。
网易云写操作要求 Cookie 同时包含 `MUSIC_U` 与 `__csrf`；网易云与酷狗删除歌单
都必须传 `--yes`。三平台都支持 `search` / `show` / `tracks` / `mine` / `square` /
`toplist`；创建、改名、描述、标签、增删曲目、收藏与删除三平台均已接入。
QQ 删除歌单同样要求 `--yes`，榜单 `top:*` 与“我喜欢” `201` 不允许元数据编辑。

网易云额外提供账号喜欢列表与红心：

```bash
samewave playlist liked --limit 50 --offset 0
samewave playlist like 186016
samewave playlist unlike 186016
```

`liked` 优先按“我喜欢的音乐”歌单的 `trackIds` 顺序分页，与网易云网页播放器
一致；该歌单不可用时回退旧喜欢 id 接口。`like` / `unlike` 使用网页
`POST /api/song/like`，需要登录 Cookie 与非空 `__csrf`。

`recommend` 默认平台是网易云；网易云支持真实每日推荐，QQ/酷狗支持各自的账号级
推荐接口。`radio` 与 `suggest` 目前主要接入 QQ/酷狗；平台参数按子命令选择。
每日推荐与私人 FM 是账号级能力，未登录返回 `Unauthorized`，不会伪装成空推荐。

酷狗默认走公开移动端接口：匿名搜索、歌词和免费曲取流可用。付费/会员曲返回
`NeedsAccount` / `Unauthorized`，不会尝试绕过。网关与取流 key 材料齐全时
才使用社区网关；代码不内置盐值或指纹。

普通命令不会联网补签名材料，酷狗公开接口可直接使用。需要社区网关时显式
运行 `samewave kugou-salt sync`；`KUGOU_SALT_SOURCE_URL` 可覆盖来源。
`KUGOU_SALT_AUTO=0` 可关闭 `samewave login kugou` 缺材料时的自动同步。

```bash
samewave kugou-salt status          # 只显示三项是否已配置
samewave kugou-salt sync            # 自动获取并写入 Keychain
samewave kugou-salt sync --force    # 强制刷新
samewave kugou-salt sync --source <URL>
```

`samewave login kugou` 走酷狗登录域名 `/v2/qrcode` +
`/v2/get_userinfo_qrcode`，成功后把 token/userid 写入用户配置目录
（Unix 0600）；后续命令自动复用，环境变量优先。登录签名材料
按 `KUGOU_LOGIN_SIGN_SALT` → `KUGOU_WEB_SIGN_SALT` → macOS Keychain
的顺序读取；macOS 首次运行会自动同步三项材料，失败时再提示隐藏输入并写入
Keychain。`--reset-kugou-salt` 可强制手动覆盖。Keychain 不随仓库同步，
换电脑后需重新同步或写入；token 与设备绑定，建议每台机器各扫一次。

退出码：成功（包括搜索无结果）返回 `0`；播放连试听源都没有、显式指定平台搜索失败、
配置或初始化错误等返回 `1`，错误信息走 stderr。

## `samewave account`

网易云 / 酷狗 / QQ 个人账号资料与统计：

```bash
samewave account netease
samewave account kugou
samewave account qq
```

网易云通过网页 Cookie 聚合 `/api/v1/user/detail`、`/api/song/like/get` 与
`/api/artist/sublist`，输出昵称、用户 ID、会员、歌单数、“我喜欢”曲目数与关注歌手数；
统计子请求失败时对应字段显示“未知”，但账号身份仍会正常展示。
酷狗输出本地昵称、用户 ID、会员状态、歌单数与“我喜欢”曲目数；会员接口
返回 `20017` / `20018` 时不阻断账号页，会员状态显示“未知”并提示重新扫码。
QQ 输出昵称、用户 ID、会员状态、歌单数、“我喜欢”曲目数、关注歌手数与头像。
匿名或登录态失效时明确报未登录，不会返回空账号。

## `samewave playlist`（QQ 读写）

```bash
samewave playlist mine -p qq
samewave playlist search 华语经典 -p qq -l 5
samewave playlist show 1169459379 -p qq
samewave playlist tracks 1169459379 -p qq --limit 20
samewave playlist show 201 -p qq          # “我喜欢”
samewave playlist tracks 201 -p qq
samewave playlist square -p qq -l 5       # 歌单广场 / 推荐歌单
samewave playlist toplist -p qq -l 10     # 官方榜单
samewave playlist show top:26 -p qq
samewave playlist tracks top:26 -p qq --limit 10
samewave playlist create -p qq "我的歌单"
samewave playlist rename -p qq 1169459379 "新名字"
samewave playlist desc -p qq 1169459379 "新描述"
samewave playlist tags -p qq 1169459379 "流行,7"
samewave playlist add -p qq 1169459379 0039MnYb0qxYhV
samewave playlist del -p qq 1169459379 0039MnYb0qxYhV
samewave playlist like -p qq 0039MnYb0qxYhV
samewave playlist unlike -p qq 0039MnYb0qxYhV
samewave playlist liked -p qq -l 20
samewave playlist subscribe -p qq 1169459379
samewave playlist unsubscribe -p qq 1169459379
samewave playlist delete -p qq 1169459379 --yes
```

- `show` 自动翻页取完整 `track_ids`，只预览前 10 首；
- `tracks` 按原始顺序分页读取，`--limit` 不传时取全量；
- `square` 只有一条推荐流，`--cat` / `--order` 非默认值会被忽略并提示；
- “我喜欢”的稳定 ID 是 `201`，详情走 `disstid=0&dirid=201`；
- 榜单 ID 是 `top:<topId>`；榜单和“我喜欢”都拒绝改名/描述/标签等元数据编辑；
- `add` / `del` / `like` / `unlike` 的参数是 `songmid`，不是数字 `songId`；
  QQ 会先走详情接口转换；
- `tags` 可传数字标签 ID 或标签库里的中文名；多标签用逗号分隔；
- 写操作要求 QQ 登录态；空 `tid`/`dirId` 解析不到时明确报错，不会猜测写入；
- 红心写入后会读回 `m_fan` 校验；API 返回成功但状态未变化时会报错；
- 普通歌单 ID 使用可分享的 `tid`。

## `samewave recommend` / `samewave radio` / `samewave suggest`

```bash
samewave recommend daily -p netease -l 30
samewave recommend daily -p qq -l 30
samewave recommend fm -p qq -l 15
samewave recommend playlists -p qq -l 12 --offset 0
samewave radio list -p qq -l 20
samewave radio tracks 199 -p qq -l 20
samewave radio long-audio -p qq -l 5
samewave radio long-audio-tracks 17314215 -p qq -l 5
samewave suggest 晴天 -p qq
samewave suggest --hot -p qq
```

- 网易云、QQ 与酷狗都支持账号每日推荐；未登录明确报错；
- `recommend fm` 读取账号私人 FM；未登录明确报错；
- `recommend playlists` 与歌单广场共用同一条推荐流，`--offset` 是游标；
- `radio list` 返回音乐电台，`radio tracks` 的 ID 必须是数字；
- `radio long-audio` 在 QQ 上返回长音频/播客列表，在酷狗上返回长音频歌单；
- `radio long-audio-tracks <id>` 目前仅支持 QQ；长音频 ID 就是专辑 ID，节目
  可继续用 `play` / TUI 处理；
- `suggest` 返回输入联想，`--hot` 返回热搜词。

## `samewave search`（QQ 歌词检索）

```bash
samewave search 雨下整夜 -c lyric -p qq -l 2
```

QQ 歌词检索返回 `LyricHit`，展示命中的歌曲、歌手与歌词片段；片段会清理
`<em>` 标签和换行。其他平台未接入歌词检索时会明确返回 `NotImplemented`。

## `samewave comment`（QQ）

```bash
samewave comment post 晴天 --content "好听"
samewave comment post 晴天 --content "好听" --pick 2
samewave comment like 123456
samewave comment like 123456 --undo
samewave comment delete 123456
```

- 仅支持 QQ；`post` 先按关键词搜索单曲，再用详情里的数字 `song_id` 发表评论；
- 正文 trim 后不能为空，最多 300 字；
- 未登录会在发请求前报 `Unauthorized`，不会伪造成功；
- 写接口是旧版 H5，不需要 `zzc` / `ag-1` 签名；测试只使用 wiremock。

## `samewave migrate`

```bash
samewave migrate netease 3778678 --to qq              # 默认 dry-run
samewave migrate netease 3778678 --to qq --execute    # 创建目标歌单并写入
samewave migrate kugou collection_3_1330096768_117_0 --to qq --name "迁移歌单"
```

- 读取源歌单全量曲目，逐首在目标平台搜索并按标题/歌手/时长打分；
- 默认 `dry_run`，只输出可写入 / 低置信 / 缺失 / 搜索失败统计，不写任何数据；
- `--execute` 才新建目标歌单并分批添加达到阈值的曲目；中途失败会保留已写入批次并输出 warning；
- `--search-limit` 控制每首曲目的候选搜索条数，`--batch-size` 控制加歌批大小；
- `--private` 仅在 `--execute` 时生效。

## `samewave playlist`（酷狗）

```bash
samewave playlist search 华语经典 -p kugou
samewave playlist show collection_3_1330096768_117_0 -p kugou
samewave playlist tracks collection_3_1330096768_117_0 -p kugou --limit 20
samewave playlist mine -p kugou
samewave playlist square -p kugou
samewave playlist toplist -p kugou
samewave playlist create "通勤歌单" -p kugou --private
samewave playlist rename <歌单id> "新名称" -p kugou
samewave playlist add <歌单id> 385781 -p kugou
samewave playlist delete <歌单id> -p kugou --yes
```

- `search` 走公开歌单搜索，匿名可用；
- `show` 走 `/v3/get_list_info`，公开歌单匿名可读；
- `tracks` 优先走公开曲目接口，失败且有登录态时回退云歌单接口；
- `mine` 走 `/v7/get_all_list`，需要有效登录态；
- 公开曲目字段 `name` / `albuminfo.name` / `cover` / `timelen` 已映射，歌名会
  拆掉与歌手匹配的“歌手 - ”前缀；
- `20017` / `20018` 映射为未登录，CLI 提示运行 `samewave login kugou` 重新扫码；
- 已接入创建、改名、描述、标签、增删曲目、删除与收藏；写操作需要有效登录态；
- 红心与喜欢列表尚未接入，会明确报错。

## `samewave kugou-salt`

管理酷狗三项签名材料：登录、社区网关请求、取流 key。

- `status`：逐项显示“已配置”或“缺失”，不显示值；
- `sync`：从默认来源获取并写入 macOS Keychain；三项已齐全时跳过；
- `sync --force`：已有材料也重新获取；
- `sync --source <URL>`：覆盖来源；也可用 `KUGOU_SALT_SOURCE_URL`。

材料只写入 Keychain，不写仓库、文档或日志。下载优先用 HTTP 客户端，
失败时回退到系统 `curl`，会复用 `HTTPS_PROXY` / `ALL_PROXY` 与
`~/.curlrc` 的代理设置。非 macOS 系统返回明确的配置错误，只支持环境变量。

## `samewave kugou-device`

扫码登录后，设备注册接口用于刷新 `dfid`。它不解决 SSA 二次验证。

- `status`：显示登录会话中的 `dfid` / `mid` / `uuid` 是否完整，以及网关与
  取流 key 材料是否就绪；不打印具体设备值。
- `register`：调用
  `POST https://userservice.kugou.com/risk/v3/r_register_dev`，成功后只打印
  脱敏后的 `dfid`，并把新值合并写回
  `~/.config/music-player/kugou-token.json`（Unix 0600）。

注册成功不等于可播放 VIP 曲目。当前实测：账号会员接口返回 VIP，设备注册
也能成功刷新 `dfid`，但 `/v5/url` 仍返回空，社区参考实现返回
`status=2` / `errcode=20028`「本次请求需要验证」。CLI 不会生成模拟行为
指纹，也不会绕过 SSA；遇到验证要求时返回明确错误并允许公开接口回退。
社区 v1.6.3 的 `/v6/priv_url` 返回加密音频，Auth 链在 `/v1/user_verify`
第一步就返回 `35005`，两者都不能作为 CLI 的降级路径。

## `samewave play`

```bash
samewave play 晴天
samewave play 晴天 --from qq -q flac
```

行为：

- 并发搜索所有平台的单曲分类，`--from` 指定平台的第一条为目标；
- `--only` 只搜索指定平台，不会再用其他平台换源；
- `probe` 探测目标源，不可用则按 `music_service::matcher::compare` 打分降序逐个换源；
- 完整可播（`Playable`）优先，出现即停止换源；
- 全程没有完整源时回退到第一个 `Preview`，提示
  「没有完整可播源，回退到仅试听 Ns」，随后仍调用 `play_url` 输出直链；
- 直链短时效，只打印不落盘。

## `samewave album`

专辑详情只读闭环，支持网易云网页版与 QQ 社区 Web：

```bash
samewave album 周杰伦的床边故事 --from netease
samewave album 周杰伦的床边故事 --from netease --pick 2 --tracks 5
samewave album 床边故事 --only netease --tracks 0
samewave album 叶惠美 --only qq --tracks 20
```

- 按专辑分类搜索，`--pick` 从 1 开始选择结果；同名翻唱/合集较多时用 `--pick` 指定；
- 默认显示专辑歌手、曲目数、发行时间、公司、别名、封面与简介；
- `--tracks N` 控制曲目展示条数，默认 20；`0` 表示只看专辑信息；
- QQ 由 `qq/live/` 接入：专辑资料 + `AlbumSongList` 分页曲目；
  酷狗专辑详情尚未实现，会明确返回 `NotImplemented`。

## `samewave artist`

歌手详情只读闭环，支持网易云网页版与 QQ 社区 Web：

```bash
samewave artist 周杰伦 --from netease
samewave artist 周杰伦 --from netease --songs 5 --albums 5
samewave artist 五月天 --only netease --songs 0 --albums 0
samewave artist 周杰伦 --only qq --songs 20 --albums 10
```

- 按歌手分类搜索，`--pick` 从 1 开始选择结果；
- 显示别名、关注状态、歌曲/专辑/MV 统计、头像与简介；
- `--songs N` 显示热门歌曲（网易云最多返回 50 首），默认 20；
- `--albums N` 显示热门专辑，默认 10；`0` 可关闭对应列表；
- QQ 由 `qq/live/` 接入：歌手资料、简介/别名、热门歌曲与热门专辑；
  酷狗歌手详情尚未实现，会明确返回 `NotImplemented`。

## `samewave song`

单曲只读闭环，支持网易云网页版与 QQ 社区 Web：

```bash
samewave song 灰色轨迹 --from netease
samewave song 灰色轨迹 --from netease --lyrics
samewave song 灰色轨迹 --from netease --comments 3
samewave song 灰色轨迹 --only netease --comments 3 --new
samewave song 灰色轨迹 --from netease --similar 5
samewave song 晴天 --from qq --pick 2 --info
```

- 默认按 `netease → kugou → qq` 顺序搜索；`--from` / `--only` 固定到指定平台；
- 默认显示详情、封面与当前账号可播性；`--info` 可与其他选项叠加；
- `--lyrics` 输出平台歌词；网易云为网页 LRC + 翻译，QQ 为 LRC（不实现 QRC 逐字歌词）；
- `--comments N` 显示热门评论，`--new` 改为最新优先；
- `--similar N` 显示相似歌曲；
- `--pick` 从 1 开始选择搜索结果；条数不能为 0；
- 未登录或空播放地址会明确显示需账号/不可用，运行时没有模拟数据层；
- 酷狗已实现搜索、播放、歌单读取与账号概要；`song` 的详情、评论、相似歌曲
  仍会明确返回 `NotImplemented`，不会伪造结果。

## `samewave mv`

```bash
samewave mv 晴天 -p qq --br 720
samewave mv 晴天 --from qq --br 1080
```

- 按 MV 分类搜索后打开详情，展示歌手、时长、发行日期、封面、简介与可用清晰度；
- `--br` 支持 240 / 480 / 720 / 1080 / 2160；QQ 的档位按 `filetype` 映射，
  请求档位缺失时选不高于它的最高档；
- QQ 取流走 `gosrf.Stream.MvUrlProxy/GetMvUrls`，优先 `freeflow_url` 完整 mp4，
  直链带短时效，不持久化；
- 全部档位无链接时，匿名报需登录，登录态报不可用，不回退 mock 数据。

## `samewave tui`

交互式终端播放器。布局为「三列搜索结果 / 播放队列 / 歌单 / 本地音乐 / 专辑歌手 MV
浏览」+「正在播放 / 歌词」+ 播放进度与快捷键提示。启动默认聚焦播放队列；上次退出时
若有队列，会恢复队列、当前曲目、进度、音量、循环与随机状态，并以暂停状态停在
旧进度，按 `Space` 重新取流后继续。

```bash
samewave                 # 打开播放队列界面；首次为空，按 / 搜索
samewave tui 晴天        # 启动后自动搜索
samewave tui 晴天 --from qq -q flac
samewave tui 晴天 --only netease -q flac
```

行为：

- `/` 统一搜索歌曲 / 专辑 / 歌手（每平台分别取 10 / 6 / 6 条），结果仍按
  网易云 / 酷狗 / QQ 三列展示，列内按「曲 / 辑 / 人」排序；各列独立滚动并
  记住选择位置，`[` / `]` 切换当前结果列；
- `Enter` 在歌曲结果上直接播放，在专辑 / 歌手结果上打开详情；`Esc` 从详情
  返回统一搜索结果。`a` 只对歌曲结果入队。`V` 保留为单独搜索 MV 的入口；
- `F` 打开本地音乐库；库内 `/` 只按标题 / 歌手 / 专辑 / 路径过滤，Enter
  用 `AudioPlayer::load_file` 直接读盘播放，`a` 加入同一播放队列。索引默认
  `~/.config/music-player/local-library.json`，可用 `MUSIC_LOCAL_INDEX` 覆盖；
  按 `o` 打开文件夹选择器：Enter 进入子目录，`Space` 扫描选中目录，`s`
  扫描当前目录。扫描在后台执行，完成后自动刷新曲库并保留过滤条件；
- 播放队列、当前曲目、进度、音量、循环与随机状态保存在
  `~/.config/music-player/tui-session.json`（Unix `0600`，原子写入）。只保存
  曲目元数据与播放位置，不保存播放直链、Cookie 或账号凭据；空队列会清理旧会话；
- 默认跨平台并发；指定 `--only` 时只查询该平台并锁定全局作用域，顶部显示
  “锁定”标记；
- 单平台失败只记录日志，不影响其他平台的结果；
- Enter 播放选中曲目：先 `probe`，不可用则用 `music_service::matcher` 换源，再 `play_url`；
  没有完整可播源时回退到第一个试听源，并在状态栏标注仅试听；
- 真实直链下载到内存后由 `music-player` 的 rodio 线程解码，不落盘；
- 无音频设备时走显式降级时间轴，界面会标注「降级进度」；
- 当前播放源没有歌词时，会尝试回退到换源前曲目的歌词（网易云网页版）。
- 歌单浏览跟随全局平台作用域：网易云走网页版真实接口，酷狗/QQ 走各自 `live`
  接口；三平台都支持 `p` 搜索、`m` 我的歌单、`f` 歌单广场与 `t` 官方榜单。
  Enter 打开详情，详情页 Enter 播放、`a` 把选中曲目入队、`Ctrl+A` 整单入队；
  歌单列表里按 `a` 会打开选中歌单并在详情加载完成后把全部曲目追加到队列；
  列表或详情中按 `Ctrl+R` 会用整张歌单替换现有队列，并停止旧播放，按 `Space`
  播放新队列第一首。
  写操作（新建、改名、描述、标签、加歌、移除曲目、收藏/取消收藏、删除歌单）
  三平台均已接入；榜单与“我喜欢”的元数据编辑会被明确拒绝。只有从“我的歌单”
  进入的详情显示编辑入口，他人歌单仍可播放、整单入队与收藏。
- 专辑 / 歌手详情从统一搜索结果进入，`V` 单独打开 MV 搜索。详情能力通过
  `Platform::capabilities()` 预检；三平台都提供真实专辑/歌手详情，网易云与酷狗
  还提供 MV 详情。专辑详情列出完整曲目；歌手详情列出热门歌曲与热门专辑。
  详情页 Enter 播放、`a` 入队、`u` 刷新、`Esc` 返回统一结果，再按关闭浏览。
  歌手详情用 `Tab` 在热门歌曲与热门专辑间切换；热门专辑中 Enter 打开专辑详情，
  `Esc` 返回歌手详情。
- MV 详情展示歌手、发行日期、播放/收藏/分享/评论数据与 240/480/720/1080 清晰度；
  默认选择 1080P，没有 1080P 时选最高档。`j/k` 或方向键切换清晰度，Enter 获取
  mp4 直链并交给系统播放器（macOS `open`、Linux `xdg-open`、Windows `start`）。
  MV 不进音频队列，`a` 会明确提示；`u` 刷新详情，`Esc` 返回搜索结果。
- 歌单广场、榜单、写操作以及专辑/歌手/MV 详情统一通过 `Platform::capabilities()`
  预检；未接入的能力会在进入前提示，不会先切页再报 `NotImplemented`。
- 帮助弹层是模态的，只响应 `?` 或 `Esc` 关闭；文本输入、歌单管理弹窗、
  登录弹窗和帮助按固定优先级处理按键。
- 所有单行输入支持 `←/→`、`Home/End`、`Delete`、`Backspace` 与 `Ctrl+U`；
  光标按 Unicode 字符移动，中文输入不会被拆开。
- 歌单曲目列表使用紧凑双行布局，不再每首插空行；登录弹窗为深色主题，
  二维码内容仍保持白底黑码以确保可扫描。
- 按 `l` 打开统一登录选择：`1` 网易云、`2` 酷狗、`3` QQ，或用 `↑/↓`、`j/k`
  移动后 Enter 确认；选择器默认停在启动时的首选平台（如 `--only qq` 默认 QQ）。
  网易云/酷狗用 Unicode 半块渲染带静区的二维码，并显示
  可复制的登录 URL；QQ 手机 QQ 返回 PNG、微信返回 JPEG，TUI 都会先解码并在终端
  绘制；解码失败时才用系统图片查看器打开临时图片（`0600`）。申请二维码有 15 秒
  超时，不会长期停留在“正在申请二维码”；弹窗内显示路径与扫码状态，`r` 重新获取、
  `Esc` 取消。
  确认后会话写入 `~/.config/music-player/qq-web-cookie.json`。
- 网易云选中手机号密码、短信验证码或邮箱密码后进入表单：`Tab` / `↑↓` 切换
  字段，`Ctrl+S` 发送短信验证码，`Enter` 登录，`Esc` 返回方式列表；密码字段
  以遮罩显示，不写入日志或会话文件。
- 选择“Cookie / Token 导入”后：网易云 / QQ 先选择本机浏览器的 profile，
  `r` 重新识别，Enter 读取该站点 Cookie 后调用与 CLI 相同的导入逻辑；酷狗
  进入会话文件路径表单。Cookie 与 token 只在本机内存中读取，不在界面打印或
  写入日志。
- 打开登录弹窗时自动检测三平台登录态，并在平台/方式页显示当前账号状态；
  按 `r` 只重新检测，不会刷新票据。登录方式列表只列登录方式，账号操作仅保留
  “退出登录”并删除该平台本地会话文件。真正的 token 刷新仍由 `samewave refresh`
  负责。
- 扫码弹窗内 `r` 重新获取、`Esc` 取消并终止轮询；登录成功后自动重建平台会话，
  无需退出 TUI。酷狗已在默认注册表中，不需要额外开关。

| 按键 | 作用 |
|---|---|
| `/` | 输入关键词，Enter 统一搜索歌曲 / 专辑 / 歌手 |
| `F` | 打开本地音乐库；库内 `/` 过滤本地曲目，Enter 直接读盘播放，`a` 入队 |
| `o` | 本地库内选择音乐文件夹；Enter 进入，`Space` 扫描选中，`s` 扫描当前目录 |
| `V` | 单独搜索 MV（歌单详情中 `A` 仍是添加歌曲） |
| `p` | 打开全局作用域对应的歌单搜索 |
| `m` / `f` / `t` | 我的歌单 / 歌单广场 / 官方榜单（三平台） |
| `y` / `H` | 每日推荐（三平台）/ 我喜欢的音乐（网易云、QQ） |
| `L` | 切换搜索结果、歌单曲目、播放队列或账号曲目列表中选中歌曲的红心（网易云、QQ） |
| `u` | 刷新当前歌单或专辑/歌手/MV 搜索、详情，或重新读取本地库索引 |
| `Enter` | 播放选中曲目；歌单/专辑/歌手/MV 结果中打开详情；MV 详情中获取直链并系统播放 |
| `a` | 加入队列；歌单列表中打开并整单入队；歌单/专辑/歌手详情中把选中曲目加入队列；MV 不进入音频队列 |
| `Ctrl+A` | 歌单详情中把整张歌单加入播放队列 |
| `Ctrl+R` | 歌单列表/详情中用整张歌单替换播放队列；旧播放会停止，按 `Space` 播放新队列 |
| `Esc` | 队列焦点切回搜索结果；详情返回来源列表；再按关闭浏览 |
| `N` / `P` | 新建公开 / 私密歌单（网易云、酷狗） |
| `e` / `i` / `T` | 歌单详情中改名 / 改描述 / 改标签（网易云、酷狗） |
| `A` / `x` | 添加歌曲 / 移除选中曲目（网易云、酷狗） |
| `S` / `D` | 收藏或取消收藏 / 删除歌单（网易云、酷狗，输入 yes 确认） |
| `Tab` / `1` / `2` | 切换搜索结果/播放队列；歌手详情中切换歌曲/专辑 |
| `[` / `]` | 全部平台时切换搜索结果列 |
| `c` | 切换全局平台作用域（全部 / 网易云 / 酷狗 / QQ）；`--only` 时锁定 |
| `j` / `k` / `↑` / `↓` | 移动选择；MV 详情中切换清晰度 |
| `d` / `Delete` / `Backspace` | 从队列移除选中项；其他页面只提示作用范围 |
| `Space` | 暂停 / 继续 |
| `n` / `b` | 下一首 / 上一首 |
| `←` / `→` | 后退 / 前进 5 秒 |
| `+` / `-` | 调整音量 |
| `r` | 重新探测并刷新当前直链；本地曲目直接重新读盘 |
| `l` | 打开统一登录选择（1 网易云 / 2 酷狗 / 3 QQ） |
| `s` / `R` | 随机播放 / 切换循环模式 |
| `,` / `.` | 歌词偏移 -0.5s / +0.5s |
| `?` | 快捷键帮助 |
| `q` / `Ctrl+C` | 退出 |

扫码弹窗打开时：`r` 重新获取二维码，`Esc` 取消登录。
