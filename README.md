# SameWave（同频）

SameWave 是一个多平台音乐聚合播放器，Rust 实现。默认已接入真实平台：**网易云网页版 +
酷狗公开接口 + QQ 社区 Web**。

## 定位

登录自己在网易云音乐、酷狗音乐、QQ音乐上的账号，用一个界面解决两件事：

1. **单曲换源** —— 这首歌在当前平台没版权，自动去另一个平台找同一首歌并播放；
2. **歌单迁移** —— 收藏分散在三个平台，把它合到一处（`music-service` 已提供迁移 API，CLI 命令待接入）。

个人自用工具，不分发账号凭据、不对外提供内容服务。合规边界见 [docs/STRUCTURE.md](docs/STRUCTURE.md) 与根目录的《音乐平台API调研报告.md》。

## 当前状态

| 层 | 状态 | 说明 |
|---|---|---|
| `music-core` | ✅ 完整 | 全部领域模型与 `Platform` trait 已定义 |
| `music-matcher` | ✅ 完整 | 换源匹配已实现，7 个单元测试 |
| `music-adapter` | ⚠️ 部分 | 网易云固定网页版；酷狗公开接口默认启用；QQ 默认社区 Web |
| `music-cli` | ✅ 可运行 | `sources` / `categories` / `login` / `logout` / `refresh` / `account` / `playlist` / `search` / `play` / `tui` |
| `music-player` | ⚠️ 部分 | 播放队列、歌词同步、rodio 音频线程已实现；`equalizer` 仍是骨架 |
| `music-service` | ✅ 完整 | 聚合搜索、换源解析、歌单迁移与会话巡检已实现；CLI 已使用聚合/换源 |
| `music-store` | ✅ 完整 | 配置、TUI 播放会话、凭据安全存储已实现 |
| `music-local` | ✅ 完整 | 本地扫描、标签、索引查询与播放列表导入导出 |

> **重要**：默认路径会联网。网易云网页版匿名即可搜索，扫码登录后复用 Cookie；
> 酷狗公开接口匿名提供搜索、歌词与免费曲取流；签名材料齐全时自动切换到社区网关。

## 架构概览

```
                        music-cli
                            │
              ┌─────────────┴─────────────┐
              │                           │
        music-service               music-player
     (聚合/换源/迁移/会话)        (播放/队列/歌词同步/音效)
              │                           │
              └─────────────┬─────────────┘
                            │
                    music-adapter
        ┌───────────┬───────┴───────┬───────────┐
     netease       kugou            qq         utils
        └───────────┴───────────────┴───────────┘
                            │
                       music-core
                  (领域模型 + Platform trait)

        music-store        music-local
     (配置/持久化/凭据)    (本地音乐库，独立支线)
     依赖 music-core       依赖 music-core
```

依赖原则：

- 上层依赖下层，**下层不反向依赖**；
- `music-core` 不依赖任何其他内部 crate；
- `music-store` / `music-local` 是两条独立支线，只依赖 `music-core`。

## 快速开始

### 环境要求

- Rust 1.75+（使用 `async fn in trait` 与 `let-else`）
- 网易云网页版、酷狗公开接口与 QQ 社区 Web 默认启用，需要网络
- 网易云网页版：无需 appId/私钥；登录支持 App 扫码、手机号密码、短信验证码、
  网易邮箱密码与浏览器 Cookie 导入

```bash
rustc --version   # 确认 >= 1.75
```

### 构建与测试

```bash
cargo build           # 构建全部 8 个 crate
cargo test            # 运行单元测试
cargo run -- --help   # 查看 CLI 帮助
```

### 运行

```bash
cargo run -- sources                        # 三个平台登录状态
cargo run -- categories                     # 官方搜索分类对照表
cargo run -- playlist search 五月天         # 搜索网易云歌单
cargo run -- playlist show 3778678          # 网易云歌单详情与前 10 首
cargo run -- playlist tracks 3778678        # 歌单全量曲目
cargo run -- playlist mine                  # 我的歌单
cargo run -- playlist square --cat 华语      # 歌单广场
cargo run -- playlist toplist               # 官方榜单
cargo run -- account kugou                  # 酷狗个人账号与会员统计
cargo run -- playlist search 华语经典 -p kugou
cargo run -- playlist show collection_3_1330096768_117_0 -p kugou
cargo run -- playlist tracks collection_3_1330096768_117_0 -p kugou --limit 20
cargo run -- playlist mine -p kugou         # 需要有效酷狗登录态
cargo run -- playlist square -p kugou       # 歌单广场
cargo run -- playlist toplist -p kugou      # 官方榜单
cargo run -- playlist create "通勤歌单" -p kugou --private
cargo run -- mv 晴天 -p kugou --br 720      # MV 详情与直链
cargo run -- recommend daily -p kugou -l 20
cargo run -- recommend fm -p kugou -l 10
cargo run -- recommend scene 1 -p kugou    # 自动选模块与标签
cargo run -- radio list -p kugou
cargo run -- radio long-audio -p kugou
cargo run -- suggest 晴天 -p kugou
cargo run -- account kugou --history 5 --cloud 5 --follows 5 --fans 5
cargo run -- account qq                     # QQ 个人账号与会员统计
cargo run -- playlist mine -p qq            # QQ 我的歌单（只读）
cargo run -- playlist show 201 -p qq        # QQ “我喜欢”
cargo run -- playlist square -p qq -l 5     # QQ 歌单广场 / 推荐歌单
cargo run -- recommend daily -p qq -l 30    # QQ 每日推荐（需登录）
cargo run -- recommend fm -p qq -l 15       # QQ 私人 FM（需登录）
cargo run -- recommend playlists -p qq -l 12
cargo run -- radio list -p qq               # QQ 音乐电台
cargo run -- radio tracks 199 -p qq -l 20   # QQ 电台曲目
cargo run -- suggest 晴天 -p qq             # QQ 搜索建议
cargo run -- suggest --hot -p qq            # QQ 热搜
cargo run -- search 雨下整夜 -c lyric -p qq # QQ 歌词检索
cargo run -- album 叶惠美 -p qq --tracks 20
cargo run -- artist 周杰伦 -p qq --songs 20 --albums 10
cargo run -- search 晴天                   # 默认按单曲搜索
cargo run -- search 叶惠美 -c album        # 按专辑搜索
cargo run -- search 晴天 --only netease    # 只搜索网易云
cargo run -- play 晴天                     # 搜索 → 探测版权 → 自动换源 → 取流
cargo run -- play 晴天 --from qq           # 指定首选平台
cargo run -- play 晴天 --only qq           # 只在 QQ 内搜索与换源
cargo run -- play 晴天 -q flac             # 指定音质
cargo run -- local scan ~/Music            # 扫描本地音频并增量更新索引
cargo run -- local list                    # 浏览本地库
cargo run -- local play 晴天               # 按关键词播放本地曲目
cargo run -- local play ~/Music/晴天.flac  # 直接播放本地文件
cargo run -- local export mix.m3u8         # 导出本地库为 M3U8
cargo run -- local import mix.m3u8         # 导入并匹配到本地库
cargo run -- tui                           # TUI 中按 F 浏览并播放本地库
cargo run -- tui 晴天                      # 交互式终端播放器（也可直接 cargo run -- tui）
cargo run -- tui 晴天 --only netease       # TUI 只搜索网易云
```

`--only netease|kugou|qq` 是硬过滤，TUI 与 CLI 共用；`--from` 只调整首选顺序。
两者同时指定且平台不同会直接报错，避免误以为仍会跨平台换源。

TUI 启动默认进入播放界面，左侧显示播放队列；再次启动时自动恢复上次的队列、
当前曲目、进度、音量、循环与随机状态，并以暂停状态停在旧进度，按 `Space`
重新取流后继续。会话文件是 `~/.config/music-player/tui-session.json`（Unix
`0600`），只保存曲目元数据与播放位置，不保存播放直链、Cookie 或账号凭据。

`/` 统一搜索歌曲 / 专辑 / 歌手，结果仍按网易云 / 酷狗 / QQ 分成三列，各自保留
选择位置；`[` / `]` 切换结果列。`Enter` 在歌曲上直接播放，在专辑 / 歌手结果上
打开详情。`c` 切换全局平台作用域（全部 / 网易云 / 酷狗 / QQ），会同时影响搜索、
歌单和专辑/歌手浏览；`--only` 会把作用域锁定在该平台。
本地库先运行 `local scan <目录>` 建立索引；TUI 中按 `F` 打开，`/` 只过滤本地曲目，
`Enter` 直接读盘播放，`a` 入队，`u` 重新读取索引。本地播放不探测版权、不换源、不联网。
常用按键：`/` 统一搜索、`F` 本地库、`V` 搜 MV、`p` 搜索歌单、`m` 我的歌单、`y` 每日推荐、
`H` 我喜欢的音乐（网易云）、`L` 红心（网易云）、`Enter` 播放、`a` 入队、
`Space` 暂停、`n/b` 切歌、`Tab` 切换队列、`l` 打开统一登录选择（网易云/酷狗/QQ）、
`?` 帮助、`q` 退出；
登录选择弹窗内 `1/2/3` 直达平台，`↑/↓` 或 `j/k` 移动、`Enter` 进入该平台的
登录方式列表（扫码 / Cookie 导入 / 手机号密码 / 短信验证码 / 邮箱密码 /
酷狗微信授权），默认停在启动首选平台（如 `--only qq` 默认 QQ）；选择网易云
手机号或邮箱、酷狗手机验证码方式后进入表单，`Tab` / `↑↓` 切换字段，
`Ctrl+S` 发送短信验证码，`Enter` 登录，`Esc` 返回方式列表；酷狗微信走扫码
流程，需要 `KUGOU_WX_APPID` / `KUGOU_WX_SECRET`；选择“Cookie / Token 导入”
后填写会话文件路径即可在 TUI 内导入；登录方式列表末尾还有“刷新登录态”和
“退出登录”。扫码弹窗内 `r` 重新获取、`Esc` 取消。专辑/歌手/MV
结果按 Enter 打开详情，详情内
Enter 播放、`a` 入队、`u` 刷新、`Esc` 返回；歌手详情用 `Tab` 切换热门歌曲与
热门专辑，在热门专辑上 Enter 可继续打开专辑详情。MV 详情中 `j/k` 选择清晰度，
Enter 获取 mp4 直链并交给系统播放器；MV 不进入音频队列。
`f` 广场与 `t` 榜单支持网易云/酷狗/QQ；酷狗歌单可读写，QQ 歌单为只读。
`e/i/T` 改名/描述/标签、`A` 加歌、`x` 移除、`S` 收藏、`D` 删除在网易云与
酷狗支持；QQ 仍只读。
无音频设备时使用降级时间轴（界面会标注），运行时不包含模拟数据层；
真实直链只在内存中解码，不落盘。

### 网易云网页版（默认）

网页版不需要开放平台凭据。匿名就能搜索、看详情和歌词；免费曲可以匿名取流，
付费/会员曲会明确提示需要登录或会员，不会把空 URL 当成功。

```bash
cargo run -- login                       # 终端渲染并扫码 music.163.com 网页二维码
cargo run -- sources                     # 查看网页 Cookie 登录状态
cargo run -- account netease             # 个人账号、会员与喜欢/歌单统计
cargo run -- recommend daily -p netease  # 每日推荐（需登录）
cargo run -- playlist liked -p netease   # “我喜欢的音乐”
cargo run -- playlist like -p netease 385781
cargo run -- playlist unlike -p netease 385781
cargo run -- search 五月天 -c song
cargo run -- album 周杰伦的床边故事 --from netease --pick 2 --tracks 5
cargo run -- artist 周杰伦 --from netease --songs 5 --albums 5
cargo run -- tui --only netease             # TUI 中按 V 搜索 MV，Enter 打开详情并播放
cargo run -- song 灰色轨迹 --from netease --comments 3 --similar 3
cargo run -- play 起风了 --from netease
cargo run -- playlist create "通勤歌单" --private
cargo run -- playlist tags <歌单id> 华语,流行
cargo run -- playlist add <歌单id> 385781
cargo run -- playlist delete <歌单id> --yes
```

登录后 Cookie 默认保存到
`~/.config/music-player/netease-web-cookie.json`（Unix `0600`），也可用
`NETEASE_WEB_COOKIE_FILE` 改路径。`NETEASE_WEB_COOKIE` 可直接注入
`MUSIC_U=...; __csrf=...` 形式的 Cookie，适合临时调试。

三个平台都支持扫码之外的会话导入：`music login <平台> --list-methods`
查看方式，`--input-file <路径>` 或 `--input-stdin` 导入浏览器 Cookie /
酷狗会话 JSON；`music logout <平台>` 删除本地会话。网易云与 QQ 会先联网校验
登录态，失败不写文件。

会话生命周期另有独立入口：

```bash
music refresh kugou                 # 酷狗走真实 token 刷新
music refresh netease               # 网易云复核并续存网页 Cookie
music refresh qq                    # QQ 复核并续存 Cookie
music logout kugou                  # 删除单个平台本地会话
music logout --all                  # 删除三个平台本地会话
```

网易云与 QQ 的网页 Cookie 没有可交换的 refresh token，`refresh` 是在线复核并
续存响应刷新过的 Cookie；失效时仍需重新扫码或导入。`logout` 只删除本地文件，
不会伪造上游注销，旧 token 可能持续到自然过期。

网易云网页版还支持三种账号登录：

```bash
music login netease --method mobile-password --phone 13800000000
music login netease --method mobile-captcha --phone 13800000000
music login netease --method email-password --email someone@163.com
music login netease --method mobile-password --phone 13800000000 --password-stdin
```

密码默认用隐藏输入读取，`--password-stdin` 用于脚本；密码只在内存中计算 MD5，
不写入命令行历史、会话文件或日志。短信验证码会先请求真实发送，再等待输入。
酷狗支持 App 扫码、手机验证码、微信扫码、会话导入与 `music refresh kugou` token 刷新；
微信扫码需要外部注入 `KUGOU_WX_APPID` / `KUGOU_WX_SECRET`。
QQ 的微信授权与酷狗的 QQ 授权仍未实现。

网页版端点、参数和已知坑见
[docs/NETEASE_RESEARCH.md](docs/NETEASE_RESEARCH.md) 与
[netease/README.md](crates/music-adapter/src/netease/README.md)。

网易云 `playlist` 命令只使用网页版。写操作要求 Cookie 同时包含 `MUSIC_U` 与
`__csrf`。歌单详情只把 `tracks` 当作前 10 首预览，完整曲目由 `tracks`
子命令按 `trackIds` 分批获取。TUI 的歌单搜索、我的歌单、广场、榜单与歌单管理
跟随全局平台作用域：三平台可搜索歌单、查看我的歌单、广场与榜单；歌单写操作
支持网易云与酷狗，QQ 仍只读。
进入不支持的功能前，TUI 会用统一能力表提前提示，不再执行后才报未接入。

### 酷狗 / QQ 社区 Web

```bash
cargo run -- sources
cargo run -- kugou-device status             # 查看酷狗 dfid/mid/uuid 是否就绪
cargo run -- kugou-device register           # 调用官方接口刷新酷狗 dfid
cargo run -- search 晴天 -c song -p kugou
cargo run -- search 晴天 -c song -p qq
cargo run -- account kugou
cargo run -- playlist search 华语经典 -p kugou
cargo run -- playlist show collection_3_1330096768_117_0 -p kugou
cargo run -- playlist tracks collection_3_1330096768_117_0 -p kugou --limit 20
cargo run -- playlist mine -p kugou
cargo run -- playlist square -p kugou
cargo run -- playlist toplist -p kugou
cargo run -- account kugou --history 5 --follows 5
cargo run -- account qq
cargo run -- playlist search 华语经典 -p qq
cargo run -- playlist show 1169459379 -p qq
cargo run -- playlist tracks 1169459379 -p qq --limit 20
```

三平台默认启用。酷狗默认走 `mobileservice.kugou.com` 公开接口，匿名可搜索、
获取歌词与免费曲直链；付费/会员曲明确返回需账号或不可播。签名材料
`KUGOU_SIGN_SALT` 与 `KUGOU_URL_KEY_SALT` 优先读环境变量，macOS 上也可存入
Keychain；两项就绪时自动切到社区网关，设备标识可由扫码登录会话提供。代码不
内置盐值或指纹；网关失败或触发 SSA 时自动回退公开接口。
设备标识缺失时可用 `music kugou-device status` 检查、`music kugou-device register`
刷新 `dfid`；注册成功只代表设备信息就绪，不代表通过 SSA，也不会绕过设备验证。
2026-12 查阅社区实现 [`MakcRe/KuGouMusicApi`](https://github.com/MakcRe/KuGouMusicApi)
v1.6.3：其 `/v5/url` 同样要求先调用 `/register/dev`；VIP 走的 `/v6/priv_url`
返回加密音频，仓库文档明确写明当前无法解码；`/v1/user_verify` →
`/v1/authorization` → `/v5/url` 的 auth 链路用本项目登录态实测返回
`35005` / `20018`，未走通。社区能继续处理 SSA 的部分依赖模拟浏览器行为生成
风控凭证，属于本项目明确不做的绕过；实测该方式也仍会被 `20028` 拦截。因此
VIP 曲目仍按 `RiskControl` 明确报错，不伪造播放结果。
换一台电脑时材料不会随仓库同步：运行一次 `music kugou-salt sync`，或直接
`music login kugou`（缺材料时会尝试自动同步）；离线环境可用环境变量注入。
变量与限制见
[kugou/README.md](crates/music-adapter/src/kugou/README.md)。

QQ 社区 Web 已支持搜索、歌曲/专辑/歌手详情、取流、LRC 歌词与歌词检索、评论、
相似歌曲、只读歌单、歌单广场与推荐歌单、每日推荐、私人 FM、音乐电台、搜索建议、
热搜和个人账号资料。`playlist -p qq` 可搜索、查看详情、分页取曲目、读取“我的
歌单”与歌单广场；`account qq` 显示昵称、会员、歌单数、“我喜欢”曲目数与关注
歌手数。QQ 歌单写操作与 MV 详情/播放暂未接入，会明确报错。

酷狗已支持公开歌单搜索、详情与曲目、“我的歌单”读取及歌单管理；`account kugou`
显示本地昵称/userid、会员状态、歌单数与“我喜欢”曲目数。酷狗红心与喜欢列表
暂未接入，会明确报错。我的歌单需要有效登录态；上游返回 `20017` / `20018` 时
CLI 会提示重新运行 `music login kugou` 扫码，不会绕过验证。

`play` 的输出示例（演示换源过程）：

```
$ cargo run -- play 晴天
  目标曲目: 晴天 - 周杰伦  [04:29]
  所属平台: 网易云音乐

  探测版权...
  [网易云音乐] 晴天 (周杰伦) -> 不可用: 亲爱的,暂无版权
  该源不可用，开始换源...
  网易云音乐 不可用 -> 已换源到 酷狗音乐（匹配分 110）
  [酷狗音乐] 晴天 (周杰伦) -> 可播放

  已从 酷狗音乐 取流成功

  https://<平台返回的短时效直链>
```

## 目录结构

```
.
├── Cargo.toml                  workspace 定义
├── README.md                   本文件
├── docs/
│   ├── API.md                  公开 API 参考
│   ├── NETEASE_RESEARCH.md     网易云接口调研
│   ├── KUGOU_RESEARCH.md       酷狗接口调研
│   ├── QQ_RESEARCH.md          QQ音乐接口调研
│   └── STRUCTURE.md            项目结构与数据流
├── 音乐平台API调研报告.md        三家平台接口与合规调研
└── crates/
    ├── music-core/             领域模型 + 平台抽象
    │   └── src/model/          按实体分组的模型
    ├── music-adapter/          平台适配层
    │   └── src/
    │       ├── netease/        网易云
    │       ├── kugou/          酷狗
    │       ├── qq/             QQ音乐
    │       └── utils/          跨平台公共工具
    ├── music-matcher/          跨平台同一首歌匹配
    ├── music-player/           播放内核（队列/歌词/音频已实现，音效骨架）
    ├── music-service/          聚合调度（搜索/换源/迁移/会话）
    ├── music-store/            本地状态层（配置/会话/凭据）
    ├── music-local/            本地音乐库
    └── music-cli/              命令行入口
```

## 文档索引

### 总览

- [项目结构与数据流](docs/STRUCTURE.md)
- [API 参考](docs/API.md)
- [平台接口与合规调研](音乐平台API调研报告.md)
- [网易云接口调研](docs/NETEASE_RESEARCH.md)
- [酷狗接口调研](docs/KUGOU_RESEARCH.md)
- [QQ音乐接口调研](docs/QQ_RESEARCH.md)

### 各层文档

| Crate | 职责 | 文档 |
|---|---|---|
| music-core | 领域模型、`Platform` trait | [README](crates/music-core/README.md) · [model](crates/music-core/src/model/README.md) |
| music-adapter | 三平台适配 + 公共工具 | [README](crates/music-adapter/README.md) |
| ├ netease | 网易云适配 | [README](crates/music-adapter/src/netease/README.md) |
| ├ kugou | 酷狗适配 | [README](crates/music-adapter/src/kugou/README.md) |
| ├ qq | QQ音乐适配 | [README](crates/music-adapter/src/qq/README.md) |
| └ utils | 跨平台公共工具 | [README](crates/music-adapter/src/utils/README.md) |
| music-matcher | 同一首歌模糊匹配 | [README](crates/music-matcher/README.md) |
| music-player | 播放、队列、歌词同步 | [README](crates/music-player/README.md) |
| music-service | 聚合搜索、换源、迁移 | [README](crates/music-service/README.md) |
| music-store | 配置、持久化、凭据 | [README](crates/music-store/README.md) |
| music-local | 本地音乐库 | [README](crates/music-local/README.md) |
| music-cli | 命令行入口 | [README](crates/music-cli/README.md) |

### 按读者选择

- **新贡献者**：先读本文件的「架构概览」和 [STRUCTURE.md](docs/STRUCTURE.md)，再按兴趣读对应 crate 的 README。
- **调用方**：直接看 [API.md](docs/API.md)。
- **网易云接口调研**：看 [NETEASE_RESEARCH.md](docs/NETEASE_RESEARCH.md)。
- **酷狗接口调研**：看 [KUGOU_RESEARCH.md](docs/KUGOU_RESEARCH.md)。
- **QQ音乐接口调研**：看 [QQ_RESEARCH.md](docs/QQ_RESEARCH.md)。

## 术语约定

| 术语 | 含义 |
|---|---|
| Track | 统一曲目模型，`source` + `source_id` 构成跨平台唯一标识 |
| source | 曲目所属平台（`PlatformId::Netease` / `Kugou` / `QQ`） |
| load | 把一首歌「加载成可播放直链」，含探测与取流两步 |
| 换源 | 当前平台不可播时，去其他平台找同一首歌 |
| 探测 | 查询某首歌在当前账号下能否播放，返回 `Availability` |
| 骨架 | 只有模块划分与 TODO，没有实现 |
