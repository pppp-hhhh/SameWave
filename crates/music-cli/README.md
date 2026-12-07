# music-cli

`samewave` 二进制入口。无子命令时默认启动 TUI；CLI 与交互式 TUI 共用同一套
平台注册、搜索与换源逻辑。

状态：✅ 可运行。默认注册网易云网页版、酷狗公开接口与 QQ 社区 Web。

## 职责

1. 定义命令行接口（clap derive）；
2. 编排流程：搜索 → 探测版权 → 换源 → 取流；
3. 终端输出格式化；
4. 交互式 TUI：默认播放队列、统一搜索（歌曲/专辑/歌手，三平台分列）、
   歌单浏览、本地音乐库、换源播放、歌词与播放控制。

## 模块

| 文件 | 职责 |
|---|---|
| `main.rs` | 命令定义与分发 |
| `app.rs` | 跨命令共享能力：平台注册、`--only` / `--from` 作用域、并发搜索 |
| `app/commands/` | 领域命令：`system` / `login` / `playlist` / `account` / `discovery` / `media` / `comment` / `migrate` / `play` / `local` |
| `browser_cookie.rs` | 本机浏览器 / profile 探测、Cookie 读取与登录字段校验 |
| `render.rs` | 输出格式：标题、平台标签、曲目行、提示、警告 |
| `qr.rs` | 终端二维码渲染：Unicode 半块 + 静区；QQ PNG 解码 |
| `tui/mod.rs` | 终端初始化、输入线程、主事件循环 |
| `tui/app/mod.rs` | TUI `App` 生命周期、事件分发、键盘路由、会话读写 |
| `tui/app/state.rs` | TUI 状态模型、登录表单与后台事件 |
| `tui/app/service.rs` | 平台/网络/持久化异步边界 |
| `tui/app/{search,catalog,playlist,library,playback,login,system}.rs` | 按领域拆分的 TUI 状态逻辑 |
| `tui/ui.rs` | ratatui 总布局与左右面板路由 |
| `tui/ui/{search,playlist,catalog,library,player}.rs` | 按领域拆分的渲染 |
| `tui/ui/{widgets,login}.rs` | 共享组件与登录弹窗 |

## 命令

| 命令 | 说明 |
|---|---|
| `samewave` | 无参数启动交互式 TUI，并恢复上次播放队列与进度 |
| `sources` | 查看三个平台的登录状态 |
| `categories` | 打印官方搜索分类对照表 |
| `login [平台]` | 统一登录：网易云网页扫码/手机号密码/短信/邮箱密码；酷狗扫码/手机验证码；QQ 手机 QQ/微信扫码；网易云与 QQ 支持选择浏览器 Cookie 导入，酷狗支持 token JSON 导入 |
| `kugou-salt sync` | 从社区源码同步登录/网关/取流 key 三项材料到 Keychain |
| `kugou-salt status` | 查看三项材料是否已配置（不显示值） |
| `account [平台]` | 个人账号资料、会员状态与歌单统计：`netease`、`kugou`、`qq` |
| `playlist` | 歌单：三平台读写；QQ 支持搜索、我的歌单、广场、榜单、曲目、红心与歌单管理 |
| `migrate <源平台> <源歌单id>` | 跨平台歌单迁移；默认 dry-run，`--execute` 才创建目标歌单并写入 |
| `search <关键词>` | 按分类并发搜索（`-c` 分类，`--only` 限定平台，`-l` 条数） |
| `comment` | QQ 评论发表/删除/点赞；`post` 先搜索歌曲并取数字 song_id |
| `mv <关键词>` | MV 详情、清晰度与短时效播放直链 |
| `play <关键词>` | 搜索 → 探测 → 自动换源 → 输出直链（`-q` 音质，`--only` 平台范围，`--from` 首选平台） |
| `local` | 本地音乐：扫描、列表、搜索、播放、M3U/M3U8/纯文本导入导出（不联网） |
| `tui [关键词]` | 交互式播放器：三列平台搜索结果、歌单浏览、本地库浏览、队列、换源播放、歌词、播放控制（支持 `--only`） |

```bash
samewave                                    # 默认启动 TUI
samewave sources
samewave categories
samewave login
samewave login netease --method mobile-password --phone 13800000000
samewave login netease --method mobile-captcha --phone 13800000000
samewave login netease --method email-password --email someone@163.com
samewave login netease --method mobile-password --phone 13800000000 --password-stdin
samewave login netease --method web-cookie   # 自动识别浏览器并选择
samewave login qq --method web-cookie --browser chrome --profile Default
samewave login kugou
samewave login kugou --method mobile-captcha --phone 13800000000 --send-code
samewave login kugou --method mobile-captcha --phone 13800000000 --captcha 123456
samewave kugou-salt status
samewave kugou-salt sync
samewave playlist search 五月天
samewave playlist show 3778678
samewave playlist tracks 3778678 --limit 20
samewave playlist mine
samewave playlist liked --limit 50            # 网易云“我喜欢的音乐”
samewave playlist like 186016                 # 网易云点红心
samewave playlist unlike 186016               # 网易云取消红心
samewave playlist search 华语经典 -p kugou
samewave playlist show collection_3_1330096768_117_0 -p kugou
samewave playlist tracks collection_3_1330096768_117_0 -p kugou --limit 20
samewave playlist mine -p qq
samewave playlist square --cat 华语 --limit 10
samewave playlist toplist --limit 10
samewave playlist create "通勤歌单" --private
samewave playlist rename <歌单id> "新名字"
samewave playlist desc <歌单id> "描述"
samewave playlist tags <歌单id> 华语,流行
samewave playlist add <歌单id> 385781 186016
samewave playlist del <歌单id> 385781
samewave playlist delete <歌单id> --yes
samewave playlist subscribe 3778678
samewave playlist unsubscribe 3778678
samewave search 晴天
samewave search 叶惠美 -c album
samewave search 周杰伦 -c artist --only kugou
samewave play 晴天
samewave play 晴天 --from qq
samewave play 晴天 --only qq
samewave play 晴天 -q flac
samewave mv 晴天 -p qq --br 720
samewave comment post 晴天 --content "好听"
samewave comment like 123456
samewave comment like 123456 --undo
samewave comment delete 123456
samewave radio long-audio -p qq -l 5
samewave radio long-audio-tracks 17314215 -p qq -l 5
samewave migrate netease 3778678 --to qq
samewave migrate netease 3778678 --to qq --execute
samewave local scan ~/Music
samewave local list -l 30
samewave local play 晴天
samewave local export mix.m3u8 --query 周杰伦
samewave local import mix.m3u8
samewave account netease
samewave account kugou
samewave tui 晴天
samewave tui 晴天 --only netease -q flac
```

`--only netease|kugou|qq` 限定搜索与换源候选范围；TUI 中还会锁定全局平台作用域。
`-p` 和 `--platform` 是兼容别名。
`--from` 仍只调整首选顺序，与 `--only` 指向不同平台时直接报错。
酷狗默认使用公开接口；签名材料齐全时自动切到社区网关。

`playlist` 默认使用网易云网页版，会自动启用网页 Cookie。所有写操作要求
Cookie 同时有 `MUSIC_U` 和 `__csrf`；删除歌单必须显式 `--yes`。
`-p kugou` 与 `-p qq` 支持读写；三平台都支持 `search`、`show`、`tracks`、
`mine`、`square`、`toplist`、创建/编辑/删除、加删曲目与收藏。QQ 的榜单
`top:*` 与“我喜欢” `201` 会拒绝元数据编辑。

网易云的 `liked` / `like` / `unlike` 是账号级能力：喜欢列表优先按“我喜欢的音乐”
歌单的 `trackIds` 顺序读取，与网页播放器一致；接口不可用时回退到旧喜欢 id 接口。
红心使用网页 `POST /api/song/like`，需要登录 Cookie 与非空 `__csrf`。

`comment` 目前只支持 QQ：`post` 先搜索歌曲、再取详情中的数字 `song_id`，正文
最多 300 字；删除与点赞必须登录。写接口走旧版 H5，不实现 zzc/ag-1 签名。

`migrate` 读取源歌单全量曲目，逐首在目标平台匹配。默认 dry-run，只输出
可写入 / 低置信 / 缺失 / 搜索失败报告；`--execute` 才新建目标歌单并分批写入。
`--private` 仅在执行写入时生效。

### `samewave playlist`

| 子命令 | 说明 |
|---|---|
| `search <关键词> [--limit N] [--offset N]` | 按关键词搜索歌单 |
| `show <id>` | 歌单详情、标签、描述、收藏状态和前 10 首预览 |
| `tracks <id> [--limit N] [--offset N]` | 按歌单原始顺序列曲目；不传 `--limit` 取全部 |
| `mine [--limit N] [--offset N]` | 我的歌单；不传 `--limit` 自动翻页取全部 |
| `square --cat 华语 --order hot` | 歌单广场；`order=hot/new` |
| `toplist [--limit N]` | 官方榜单列表 |
| `liked [--limit N] [--offset N]` | 我喜欢的音乐；网易云按网页喜欢歌单顺序分页 |
| `like <歌曲id>` / `unlike <歌曲id>` | 点红心 / 取消红心（仅网易云） |
| `create <名称> [--private]` | 创建公开/私密歌单 |
| `rename <id> <名称>` | 重命名 |
| `desc <id> <描述>` | 修改描述 |
| `tags <id> 标签1,标签2` | 修改标签 |
| `add <id> <歌曲id...>` | 添加曲目 |
| `del <id> <歌曲id...>` | 移除曲目 |
| `delete <id> --yes` | 删除自己的歌单（不可撤销） |
| `subscribe <id>` / `unsubscribe <id>` | 收藏 / 取消收藏 |

### TUI 按键

| 按键 | 作用 |
|---|---|
| `/` | 统一搜索歌曲 / 专辑 / 歌手；Enter 搜索 |
| `F` | 打开本地音乐库；Enter 直接读盘播放，`a` 入队 |
| `o` | 本地库内选择音乐文件夹；Enter 进入，`Space` 扫描选中，`s` 扫描当前目录 |
| `V` | 单独搜索 MV |
| `p` | 搜索全局作用域对应平台的歌单 |
| `m` / `f` / `t` | 我的歌单 / 歌单广场 / 官方榜单（三平台） |
| `y` / `H` | 每日推荐（三平台）/ 我喜欢的音乐（网易云、QQ） |
| `L` | 搜索结果、歌单曲目、播放队列或账号曲目列表中切换红心（网易云、QQ） |
| `u` | 刷新当前歌单或专辑/歌手/MV 搜索、详情，或重新读取本地库索引 |
| `Tab` / `1` / `2` | 切换搜索结果与播放队列 |
| `[` / `]` | 全部平台时切换搜索结果列 |
| `c` | 切换全局平台作用域（全部 / 网易云 / 酷狗 / QQ）；`--only` 时锁定 |
| `j` / `k` / `↑` / `↓` | 移动选择；MV 详情中切换清晰度 |
| `Enter` | 播放选中曲目；在歌单/专辑/歌手/MV 结果中打开详情；MV 详情中获取直链并系统播放 |
| `a` / `d` / `Delete` | 加入队列 / 从队列移除（`d`、`Delete`、`Backspace` 等价）；歌单列表中 `a` 打开并整单入队，详情中 `a` 只把选中曲目加入队列 |
| `Ctrl+A` | 歌单详情中把整张歌单加入播放队列 |
| `Ctrl+R` | 歌单列表/详情中用整张歌单替换播放队列 |
| `Esc` | 队列焦点切回搜索结果；详情返回来源列表；再按关闭浏览 |
| `N` / `P` | 新建公开 / 私密歌单（网易云、酷狗） |
| `e` / `i` / `T` | 歌单详情中改名 / 改描述 / 改标签（网易云、酷狗） |
| `A` / `x` | 添加歌曲 / 移除选中曲目（网易云、酷狗） |
| `S` / `D` | 收藏或取消收藏 / 删除歌单（网易云、酷狗，输入 yes 确认） |
| `Space` | 暂停 / 继续 |
| `n` / `b` | 下一首 / 上一首 |
| `l` | 统一登录入口：选择网易云 / 酷狗 / QQ |
| `←` / `→` | 后退 / 前进 5 秒 |
| `+` / `-` | 音量 |
| `r` | 重新探测并刷新直链 |
| `s` / `R` | 随机 / 循环模式 |
| `,` / `.` | 歌词偏移 ±0.5s |
| `?` | 帮助 |
| `q` / `Ctrl+C` | 退出 |

打开本地库后，`/` 只过滤本地曲目（标题 / 歌手 / 专辑 / 路径），不会联网；
按 `o` 打开文件夹选择器，可逐级进入目录并用 `s` 扫描当前目录，或用 `Space`
直接扫描选中目录。扫描在后台执行，完成后自动刷新列表并保留当前过滤条件；
`u` 仍用于重新读取已有索引。

TUI 的真实直链会交给 `music-player` 下载到内存后解码；无音频设备时
走显式降级时间轴，界面会标注。运行时没有模拟数据层。

TUI 默认进入播放界面，左侧是播放队列。退出时保存队列、当前曲目、进度、音量、
循环与随机状态到 `~/.config/music-player/tui-session.json`（Unix `0600`）；
下次启动自动恢复为暂停状态，按 `Space` 重新取流并继续。会话只保存曲目元数据与
播放位置，不保存直链、Cookie 或账号凭据。
本地曲目也进入同一个播放队列；恢复后按 `Space` 会直接读盘并回到上次位置。

统一搜索结果按平台分成三列，各列独立计数并记住选择位置；列内按歌曲 / 专辑 /
歌手排序。`Enter` 在歌曲上直接播放，在专辑 / 歌手结果上打开详情。歌单浏览跟随全局平台
作用域：三平台都支持 `p` 搜索、`m` 我的歌单、`f` 歌单广场与 `t` 官方榜单。
结果为“全部平台”时，歌单沿用当前平台；切到单平台时歌单平台同步切换。
结果页 Enter 拉取歌单详情与全量曲目，
曲目页 Enter 走现有探测/换源/取流链路直接播放，`a` 加入队列。歌单列表里
按 `a` 会直接打开选中歌单并把已加载的全部曲目追加到队列；已在详情页时用
`Ctrl+A` 整单追加，`Ctrl+R` 用整单替换现有队列，`a` 仍只加入当前选中曲目。
`e` 改名、`i` 改描述、`T` 改标签、`A` 加歌、`x` 移除选中曲目、`S` 收藏/
取消收藏、`D` 删除歌单三平台均支持；QQ 的榜单与“我喜欢”会拒绝元数据编辑。
`y` 打开三平台每日推荐；`H` 打开我喜欢的音乐、`L` 切换红心由网易云与 QQ 支持。
这三个入口按 `Platform::capabilities()` 预检，未接入时会在打开前提示。
只有从“我的歌单”进入的详情会显示改名、描述、标签、加歌、移歌与删除入口；
他人歌单仍可播放、整单入队和收藏，但编辑按键会明确提示权限边界。
歌单曲目使用紧凑双行列表，不再在每首歌之间插入空行；登录弹窗采用深色主题，
二维码区域保持白底黑码。所有单行输入支持 `←/→`、`Home/End`、`Delete`、
`Backspace` 与 `Ctrl+U`，中文按字符移动，不会拆开多字节字符。
专辑/歌手/MV 详情也通过同一能力表预检；未接入的平台会在打开前提示，
不会先切到详情页再报 `NotImplemented`。
MV 详情展示简介、发行日期、互动数据与 240/480/720/1080 清晰度；默认 1080P，
`j/k` 切换，Enter 获取真实 mp4 直链并交给系统播放器。MV 不进入音频队列。

按 `l` 打开统一登录选择，用 `1/2/3` 直达网易云/酷狗/QQ，或用 `j/k`、方向键
移动后 Enter 确认；默认停在启动时的首选平台（如 `--only qq` 默认 QQ）。
扫码登录在后台任务里执行，二维码由 `qrcode` 生成为 Unicode
半块并保留静区，显示在弹窗中；QQ 手机 QQ 的 PNG 与微信的 JPEG 都先用 `rqrr`
解码再走同一套渲染。申请二维码有 15 秒超时，不会长期停在“正在申请”。
同时保留登录 URL 供浏览器打开。扫码弹窗内按 `r`
可重新获取二维码，`Esc` 取消并终止后台轮询。登录成功后重新构造平台注册表，
当前 TUI 会话立即切换到已登录状态。

打开登录弹窗会自动检测三平台登录态，并在平台/方式页显示当前账号或“未登录 /
已过期”；列表页按 `r` 只重新检测，不会刷新票据。账号操作只保留“退出登录”，
删除本地会话文件，且不占用登录方式编号。真正的 token 刷新仍使用
`samewave refresh`。

网易云登录方式列表还包含手机号密码、短信验证码与网易邮箱密码；酷狗支持
手机验证码与微信扫码。选择手机验证码方式后进入表单：`Tab` / `↑↓` 切换字段，
`Ctrl+S` 发送短信，`Enter` 提交登录，`Esc` 返回方式列表。密码字段始终以
遮罩显示，不写入会话文件或日志。网易云扫码、浏览器 Cookie 导入、手机号密码/短信和
邮箱密码均已实现；QQ 同样支持浏览器 Cookie 导入。进入 Cookie 导入后会列出本机
识别到的浏览器 profile，用 `↑/↓` 选择、Enter 读取并校验，不需要手动输入路径；
Chrome/Edge 可能触发系统钥匙串授权，Safari 需要给终端“完全磁盘访问权限”。
酷狗登录会话是 token JSON，不是浏览器 Cookie，仍走会话文件导入。
酷狗微信扫码需要 `KUGOU_WX_APPID` / `KUGOU_WX_SECRET`。
QQ 已支持微信授权；酷狗的 QQ 授权仍未实现。

酷狗登录成功后 token 写入用户配置目录（Unix 0600），后续命令会自动复用。
三项签名材料都按“环境变量优先、macOS Keychain 兜底”读取，不内置真实盐值。
普通搜索、播放与 TUI 不会联网补材料，缺材料时使用公开接口。需要社区网关
时运行一次 `samewave kugou-salt sync`；`samewave login kugou` 缺登录材料时也会
自动同步三项。`KUGOU_SALT_AUTO=0` 可关闭登录时的自动同步，
`samewave kugou-salt sync --force` 可刷新。

Keychain 不随仓库同步：换电脑后运行一次 `samewave login kugou` 或
`samewave kugou-salt sync` 即可补齐；会话 token 与设备绑定，建议每台机器各扫一次。

全局开关：

- 默认：网易云网页版 + 酷狗公开接口 + QQ 社区 Web；
- `--kugou-live`：兼容开关；酷狗在签名材料齐全时自动使用社区网关；
- 环境变量：`KUGOU_LIVE=1`。

## 内部流程

### 聚合搜索（`music_service::aggregate::search_all`）

```rust
pub async fn search_all(
    platforms: &Platforms,
    order: &[PlatformId],
    query: &SearchQuery,
) -> Vec<PlatformSearchResult>
```

按给定平台顺序并发调用 `Platform::search`，单个平台失败不影响其他平台。
平台顺序由 `app::platform_order` 统一解析：`--only` 生成单平台列表，`--from`
在完整列表内调整首选顺序。

> 该能力已迁到 `music-service/aggregate.rs`，CLI 与 TUI 都调用同一实现；
> `PlatformSearchResult` 同时携带平台、结果与错误。

### `cmd_play`（换源主流程）

1. 并发搜索所有平台的「单曲」分类，首选平台第一条为目标；
2. `probe` 探测目标可用性；
3. 没有完整可播源时，把其他平台候选按 `music_service::matcher::compare` 打分降序，
   逐个 `probe`；
4. 优先取第一个 `Playable`；若全程都没有完整源，回退到第一个 `Preview`（仅试听），
   提示「没有完整可播源，回退到仅试听 Ns」后照常 `play_url` 输出直链。

`Preview` 只在没有完整源时兜底：目标源和换源候选的试听都会记录，但一旦出现
`Playable` 就立即改用完整源，不再继续换源。

> 换源段已迁到 `music-service/switch.rs`，返回 `PlaybackResolution` 与探测记录；
> CLI 只负责渲染。

## 依赖

`music-core`、`music-adapter`、`music-service`、`music-player`、`music-store`、
`music-local`。
外部：`clap`、`futures`、`tokio`、`tracing`、`ratatui`、`crossterm`、
`cookie-scoop`。
扫码登录使用 `qrcode`（仅核心渲染，关闭默认的 image/svg feature）；
QQ PNG 解码使用 `image`（仅 png）与 `rqrr`（关闭其内置 image feature）。

## 输出示例

```
$ cargo run -- play 晴天 --from qq

播放: 晴天  (音质 320k)

  目标曲目: 晴天 - 周杰伦  [04:29]
  所属平台: QQ音乐

  探测版权...
  [QQ音乐] 晴天 (周杰伦) -> 需账号: 该曲需会员（purl 为空）
  该源不可用，开始换源...
  QQ音乐 不可用 -> 已换源到 网易云音乐（匹配分 110）
  [网易云音乐] 晴天 (周杰伦) -> 不可用: 亲爱的,暂无版权
  QQ音乐 不可用 -> 已换源到 酷狗音乐（匹配分 110）
  [酷狗音乐] 晴天 (周杰伦) -> 可播放

  已从 酷狗音乐 取流成功
```

注意这里演示的是**多级换源**：QQ 要会员 → 网易云无版权 → 最终酷狗可播。
酷狗默认启用公开接口；签名材料齐全时会自动使用社区网关。
