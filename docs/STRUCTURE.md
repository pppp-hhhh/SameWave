# 项目结构与数据流

本文档描述当前代码的真实结构。**骨架模块会明确标注**，不要假定它们已实现。

## 一、完整目录树

```
.
├── Cargo.toml                          workspace（8 个成员）
├── README.md
├── docs/
│   ├── API.md
│   ├── INSTALLER.md                    macOS 安装器设计
│   ├── RELEASING.md                    Beta 发布流程
│   ├── NETEASE_RESEARCH.md             网易云接口调研
│   ├── KUGOU_RESEARCH.md               酷狗接口调研
│   ├── QQ_RESEARCH.md                  QQ音乐接口调研
│   ├── APPLE_MUSIC_RESEARCH.md         Apple Music 接口调研（未接入）
│   ├── SPOTIFY_RESEARCH.md             Spotify 接口调研（未接入）
│   ├── STRUCTURE.md                    本文件
│   └── 音乐平台API调研报告.md           三家平台接口与合规调研
├── packaging/
│   └── macos/                          App Bundle / DMG 打包
└── crates/
    ├── music-core/                     ✅ 完整
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs                  统一导出
    │       ├── platform.rs             Platform trait / 错误 / 状态
    │       └── model/
    │           ├── mod.rs
    │           ├── platform.rs         PlatformId / Quality
    │           ├── track.rs            Track / Availability / PlayUrl
    │           ├── search.rs           SearchCategory / SearchQuery / SearchHit
    │           ├── entity.rs           Album / ArtistItem / Playlist / PlaylistDetail / MvItem / LyricHit
    │           ├── lyric.rs            Lyric / LyricLine / Syllable
    │           ├── comment.rs          Comment
    │           ├── radio.rs            Radio / RadioProgram
    │           ├── rank.rs             RankingBoard
    │           └── account.rs          Account / VipStatus
    │
    ├── music-adapter/                  ⚠️ 部分实现（默认网易云网页版 + 酷狗公开接口 + QQ 社区 Web）
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs                  注册表 build_platforms / category_matrix_of
    │       ├── netease/                （顶层 14 文件与 kugou/ qq/ 同构，另含 web/）
    │       │   ├── mod.rs              ✅ 模块导出与平台常量
    │       │   ├── search.rs           ✅ 分类映射 + 参数构造
    │       │   ├── load.rs             ✅ 音质映射 + 参数构造
    │       │   ├── detail.rs           ✅ 参数构造
    │       │   ├── playlist.rs         ✅ 参数构造
    │       │   ├── user.rs             ✅ 参数构造
    │       │   ├── auth.rs             ✅ 端点/参数
    │       │   ├── lyric.rs            ✅ 参数构造
    │       │   ├── recommend.rs        ✅ 参数构造
    │       │   ├── comment.rs          ✅ 参数构造 + 写参数
    │       │   ├── rank.rs             ✅ 参数构造
    │       │   ├── suggest.rs          ✅ 参数构造
    │       │   ├── radio.rs            ✅ 参数构造
    │       │   ├── web/                ✅ 网页版真实接入（默认）
    │       │   │   ├── mod.rs          NeteaseWebPlatform / Platform trait
    │       │   │   ├── config.rs       Cookie 路径 / base URL / UA
    │       │   │   ├── cookie.rs       Cookie 合并 + 0600 持久化
    │       │   │   ├── client.rs       网页 GET/POST + Set-Cookie
    │       │   │   ├── login.rs        网页二维码 / 手机号密码·短信 / 邮箱密码
    │       │   │   ├── dto.rs / map.rs 响应结构与领域模型映射
    │       │   │   ├── search.rs       /api/cloudsearch/pc
    │       │   │   ├── load.rs         详情 / 播放地址
    │       │   │   ├── user.rs         账号聚合 / 喜欢列表 / 红心
    │       │   │   ├── recommend.rs    /api/v1/discovery/recommend/songs
    │       │   │   ├── playlist.rs     歌单详情 / 全量曲目 / 我的 / 广场 / 榜单 / 读写
    │       │   │   └── lyric.rs        /api/song/lyric
    │       └── utils/
    │           ├── mod.rs
    │           ├── text.rs             ✅ 关键词宽松匹配
    │           ├── cache.rs            ✅ 直链 TTL 缓存
    │           ├── lyric_fmt.rs        ✅ LRC + YRC
    │           ├── http.rs             ✅ 通用 HTTP
    │           └── cookie.rs           ✅ Cookie 头 / cookies.txt / JSON 解析
    │           └── sign.rs             📝 签名位置说明
    │
    ├── music-player/                   ⚠️ 部分实现
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs
    │       ├── play.rs                 ✅ 音频线程 / PCM 环形缓冲 / 播放快照 / 无设备降级时间轴
    │       ├── queue.rs                ✅ 队列 / 循环 / 随机
    │       ├── lyric_sync.rs           ✅ 歌词定位 / 偏移 / 逐字进度
    │       └── equalizer.rs            ✅ 10 段 EQ / 预设 / 实时参数
    │
    ├── music-service/                  ✅ 完整
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs
    │       ├── aggregate.rs            ✅ 并发聚合搜索
    │       ├── matcher.rs              ✅ 同一首歌匹配 / 打分 / 换源文案
    │       ├── switch.rs               ✅ 换源解析
    │       ├── migrate.rs              ✅ 歌单迁移
    │       └── session.rs              ✅ 账号会话巡检
    │
    ├── music-store/                    ✅ 完整
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs
    │       ├── config.rs               ✅ 配置 / 默认值 / 迁移 / 文件锁
    │       ├── persist.rs              ✅ TUI 播放会话快照（原子写入 + 0600）
    │       └── credential.rs           ✅ 凭据安全存储（钥匙串 / 加密 / 明文）
    │
    ├── music-local/                    ✅ 完整
    │   ├── Cargo.toml
    │   └── src/
    │       ├── lib.rs
    │       ├── scan.rs                 ✅ 递归扫描 + 文件戳
    │       ├── tag.rs                  ✅ lofty 标签 / 时长 / 封面
    │       ├── library.rs              ✅ 增量索引 / 搜索 / 分组 / JSON 持久化
    │       └── import_export.rs        ✅ M3U/M3U8 / 纯文本导入导出
    │
    ├── music-cli/                      ✅ 可运行
    │   ├── Cargo.toml
    │   └── src/
    │       ├── main.rs                 命令定义（clap）
    │       ├── app.rs                  共享平台注册、作用域与并发搜索
    │       ├── app/commands/            命令实现：system/login/playlist/account/
    │       │                            discovery/media/comment/migrate/play/local
    │       ├── session.rs              登录会话：导入/复核续存/刷新/登出（CLI 与 TUI 共用）
    │       ├── browser_cookie.rs       本机浏览器/profile 探测与 Cookie 读取
    │       ├── render.rs               终端输出格式
    │       ├── qr.rs                   终端二维码渲染（Unicode 半块 + 静区）
    │       └── tui/                    交互式播放器：事件循环、状态与渲染
    │           ├── mod.rs              终端初始化、输入线程与事件循环
    │           ├── app/                TUI 状态机（按搜索/歌单/资料库/播放/登录分域）
    │           └── ui/                 ratatui 渲染（按搜索/歌单/资料库/播放器分域）
    │
    └── music-desktop/                  ✅ GPUI Kit 桌面端
        ├── Cargo.toml
        ├── README.md                   运行方式、页面能力与边界
        └── src/
            ├── main.rs                 窗口、资源、菜单与应用快捷键初始化
            ├── app/                    应用层编排（导航/搜索/队列/播放/媒体/歌单/会话/设置）
            │   ├── mod.rs              DesktopApp 结构、共享网络入口与单元测试
            │   ├── init.rs             构造器、输入订阅与初始页面加载
            │   ├── navigation.rs       页面路由、专辑/歌单入队与歌手/MV 详情加载
            │   ├── search.rs           聚合搜索、联想与搜索命中分发
            │   ├── queue.rs            队列快照、增删与排序
            │   ├── playback.rs         播放控制、seek、播放 ticker 与系统媒体事件
            │   ├── media.rs            封面、歌词与 Last.fm 同步
            │   ├── actions.rs          曲目菜单动作、红心与歌单成员增删
            │   ├── playlist_editor.rs  歌单新建、编辑、收藏与删除
            │   ├── session.rs          登录、会话巡检与平台顺序
            │   ├── settings.rs         本地库、音质、主题与缓存设置
            │   ├── tabs.rs             评论与相似歌曲按当前曲目加载
            │   ├── shell.rs            浮层、托盘、迷你播放器与全局快捷键
            │   └── render.rs           根视图渲染、状态栏与通知
            ├── model.rs                页面、加载状态与视图数据
            ├── actions.rs              菜单与快捷键动作定义
            ├── artwork.rs              真实封面下载、倾斜渲染与主色提取
            ├── theme.rs                设计 token、运行时主题与封面取色
            ├── local_lyric.rs          本地同名 LRC 读取与解码
            ├── system_media.rs         macOS Now Playing / Linux MPRIS
            ├── global_shortcuts.rs     全局媒体快捷键注册与事件分发
            ├── tray.rs                 macOS 菜单栏 / 系统托盘
            ├── mini.rs                 独立迷你播放器窗口与命令通道
            ├── lastfm.rs               Last.fm Now Playing 与 scrobble
            ├── components/             左栏、浮动播放条、封面与曲目行
            └── pages/                  home/search/artist/library/discover/local/
                                        collection/mv/login/settings/playlist_editor
                                        nowplaying/ 正在播放页（歌词/评论/队列/相似分文件）
```

统计：8 个 crate，259 个 `.rs` 文件。骨架文件仍按下方模块状态标注。

> 顶层目录结构三家同构，但实现状态不同：网易云顶层文件提供参数构造，另有
> `web/` 网页版真实接入；酷狗/QQ 的 `mod.rs` / `search.rs` / `load.rs`
> 已实现，并各自有 `live/`。三家平台默认启用；其余顶层功能文件仍是骨架。

## 二、各层职责

### music-core —— 领域模型与平台抽象

整个项目的地基，**不依赖任何其他内部 crate**。

| 模块 | 内容 |
|---|---|
| `model/platform.rs` | `PlatformId`（三家 + 解析）、`Quality`（五档音质归一化） |
| `model/track.rs` | `Track`、`Artist`、`Availability`、`PlayUrl` |
| `model/search.rs` | `SearchCategory`、`SearchQuery`、`SearchHit` |
| `model/entity.rs` | `Album`、`ArtistItem`、`Playlist`、`PlaylistDetail`、`MvItem`、`LyricHit` |
| `model/mv.rs` | `MvDetail`、`MvQuality`、`MvPlayUrl` |
| `model/lyric.rs` | `Lyric`、`LyricLine`、`Syllable`、`LyricKind` |
| `model/comment.rs` | `Comment` |
| `model/radio.rs` | `Radio`、`RadioProgram` |
| `model/rank.rs` | `RankingBoard` |
| `model/account.rs` | `Account`、`VipStatus` |
| `platform.rs` | `Platform` trait、`PlatformError`、`PlatformStatus`、`PlatformCategorySupport` |

### music-adapter —— 平台适配

按平台分目录，每家顶层 14 个文件，结构完全同构；酷狗/QQ 另有 `live/`，网易云另有 `web/`：

| 文件 | 职责 | 状态 |
|---|---|---|
| `mod.rs` | 模块导出与平台常量 | ✅ |
| `search.rs` | 分类映射 + 搜索参数构造 | ✅ |
| `load.rs` | 音质映射 + 探测/取流参数构造 | ✅ |
| `detail.rs` | 歌曲/专辑/歌手详情 | ✅ 网易云参数构造；QQ live 已实现专辑/歌手详情；酷狗 live 已实现歌曲/专辑/歌手详情 |
| `mv.rs` | MV 详情与播放参数 | ✅ 网易云参数构造；网易云、酷狗与 QQ live 均已实现 MV 详情与播放；QQ 取流使用 `gosrf.Stream.MvUrlProxy` |
| `playlist.rs` | 歌单实体与操作 | ✅ 网易云参数构造；QQ live 已实现读取、广场、写操作与红心；酷狗 live 已实现读取与写入 |
| `user.rs` | 账户信息、会员、收藏 | ✅ 网易云参数构造，`web/user.rs` 已实现账号聚合、喜欢列表与红心；QQ live 已实现账户统计；酷狗 live 已实现账号概要、历史、云盘、关注/粉丝 |
| `auth.rs` | 登录方式声明与凭据字段 | ✅ 三平台均声明扫码 + 会话导入；网易云/酷狗/QQ 均实现扫码，QQ 另实现微信扫码与票据续期，网易云另实现手机号密码/短信与网易邮箱密码，酷狗另实现手机验证码/微信登录与 token 刷新 |
| `lyric.rs` | 歌词接口 + 私有格式解密 | ✅ 网易云参数构造；QQ live 已实现 LRC/歌词检索；酷狗 live 已实现 LRC/KRC |
| `recommend.rs` | 每日推荐、私人FM | ✅ 网易云参数构造，`web/recommend.rs` 已实现每日推荐；QQ live 已实现每日推荐、私人 FM、推荐歌单；酷狗 live 已实现每日推荐、私人 FM、场景音乐 |
| `comment.rs` | 评论 | ✅ 网易云参数构造；QQ live 已实现读取与旧 H5 写操作；酷狗 live 已实现 |
| `rank.rs` | 排行榜 | ✅ 网易云参数构造；酷狗 live 与 QQ live 均已实现 |
| `suggest.rs` | 搜索建议与热搜 | ✅ 网易云参数构造；QQ live 已实现；酷狗 live 已实现建议/热搜/默认词 |
| `radio.rs` | 电台与节目 | ✅ 网易云参数构造；QQ live 已实现音乐电台与长音频播客；酷狗 live 已实现 FM 电台与长音频 |
| `netease/web/` | 网页版：状态/账号/喜欢列表/红心/每日推荐/搜索/单曲/专辑/歌手/MV 详情/歌词/评论/相似歌曲/探测/取流/MV 取流/Cookie/歌单读写 | ✅ 仅网易云，默认 |
| `kugou/live/` | 公开接口 + 社区网关：状态/扫码·手机·微信登录/设备注册/搜索/探测/取流/歌词/歌单读写/账号扩展/详情/MV/评论/榜单/推荐/场景/电台/长音频/搜索建议 | ✅ 仅酷狗，默认 |
| `qq/live/` | 社区 Web：状态/搜索/歌曲·专辑·歌手·MV 详情/歌曲与 MV 取流/歌词与歌词检索/评论读写/相似歌曲/歌单读写/红心/榜单/歌单广场/推荐/电台/长音频与播客/搜索建议/热搜/账户/手机 QQ·微信登录/票据续期 | ✅ 仅 QQ，默认 |

`utils/` 存放与平台无关的公共逻辑，见 [utils README](../crates/music-adapter/src/utils/README.md)。

### music-player —— 播放内核

`queue` / `lyric_sync` / `play` / `equalizer` 均已实现。音频输出在独立
线程中创建 rodio `OutputStream` / `Sink`，UI 通过命令通道控制并读取
`PlaybackSnapshot`。HTTP Range 读取与 symphonia 解码在独立 `music-decode`
线程中完成，PCM 经约 4 秒容量的 SPSC 环形缓冲交给输出线程；首播预解码
400ms，underrun 后恢复到 800ms（连续卡顿可抬高到 2 秒）。真实直链不等待
整首下载，也不落盘；解码器保留真实字节长度以支持 FLAC/MP4 跳转，seek 通过
重建 PCM 环完成。无音频设备时走显式降级时间轴。

输出线程在 `RingSource` 取出 PCM 块后应用 10 段 RBJ peaking EQ，再交给
rodio。`EqualizerHandle` 通过原子快照发布参数，播放中更新无需重建 Sink；
每声道独立维护 biquad 状态，单段与前级增益范围均为 -12 dB ~ +12 dB。

公开 API 见 [api/player.md](api/player.md)。

### music-service / music-store / music-local

`music-service` 已实现：

- `aggregate`：按平台顺序并发搜索，单平台失败隔离，平台内去重；
- `matcher`：标题归一化、歌手拆分、同一首歌打分与换源文案；
- `switch`：探测目标、匹配候选、完整源优先、试听兜底并取流；
- `migrate`：读取源歌单全量曲目，逐首匹配，dry-run 或新建目标歌单后分批加歌；
- `session`：并发巡检登录态，区分已登录 / 过期 / 匿名 / 检查失败。

CLI 的 `play` / `media` 与 TUI 搜索、目录、播放已改用 `aggregate` / `switch`；
`migrate` 已接入 CLI `samewave migrate`（默认 dry-run，`--execute` 才写入），
`session` 仍作为库 API 提供。公开 API 见
[api/service.md](api/service.md)。

`music-local` 已实现本地音乐库：递归扫描 MP3 / FLAC / M4A / AAC / OGG / WAV /
APE 等常见格式，使用 `lofty` 读取 ID3、Vorbis Comment 与 MP4 标签；标签缺失时
回退到文件名「歌手 - 歌名」。索引按 `(大小, 修改时间)` 增量更新，保存到
`~/.config/music-player/local-library.json`（Unix `0600`，临时文件 + rename）。
本地曲目统一成 `PlatformId::Local` + 绝对路径主键的 `Track`，可直接进入
`music_player::queue::PlayQueue`，并通过 `AudioPlayer::load_file` 直接读盘解码。
播放列表支持 M3U/M3U8 与纯文本导入导出，导入时按路径或标题 + 歌手匹配本地库。

`music-store` 已实现三块状态：

- `config`：平台惯例路径、逐字段默认值、`config_version` 迁移、`.lock` 串行化；
- `persist`：TUI 播放会话快照，默认写入
  `~/.config/music-player/tui-session.json`；
- `credential`：系统钥匙串 > AES-256-GCM 加密文件 > 显式明文，按平台白名单
  校验字段，`Debug` 脱敏。

配置、会话与凭据写入均采用临时文件 + rename；Unix 下文件权限 `0600`、新建目录
`0700`。只保存偏好、`Track` 元数据与必要登录字段，不保存播放直链或原始 Cookie。
现有适配器仍使用各自的 Cookie/token 文件，`CredentialStore` 尚未接管其落盘。
公开 API 见 [api/store.md](api/store.md)。

### music-desktop —— GPUI Kit 桌面端

桌面端是 `music-cli` 之外的第二套应用层，同样只依赖 `music-core` 的
`Platform` trait 与 `music-service` 的聚合/换源能力，不直接实现任何平台接口。

- `app/` 下的模块共同持有一个 `DesktopApp`：Tokio 运行时、三个平台的注册表、
  `AudioPlayer`、`PlayQueue`、配置与本地库；网络请求统一通过 `spawn_network`
  进入后台，UI 只接收快照。
- `pages/` 提供首页、发现、音乐库、搜索、歌手、MV 详情、通用曲目合集、本地库、
  账号、设置、歌单编辑浮层与正在播放页；专辑/歌单不再有独立详情页，点击后
  统一载入播放队列并进入正在播放页的队列 tab。设计 token 来自
  `design/heyuan-desktop/ypm/`。
- 正在播放页的四个 tab 分别读取真实歌词游标、评论、队列与相似歌曲；页面按
  `nowplaying/{heading,lyrics,comments,queue,similar}.rs` 拆分；评论写入在
  `Platform` 尚无写接口时明确报不支持，不伪造成功。
- 正在播放页的大幅封面读取最终换源曲目的 `cover_url`，由 `artwork.rs` 在
  后台下载、解码、生成倾斜阴影图并提取主色；页面背景随真实封面变化，无封面
  或加载失败时回退到设计渐变占位。
- 歌曲行、歌单卡、搜索实体、播放条、队列与迷你播放器共用 `artwork.rs` 的
  缩略图缓存；渲染时只登记可见 URL，播放 ticker 分批下载并解码到 320px，
  避免长列表一次发起全部封面请求。无真实 `cover_url` 时仍使用设计占位。
- 歌词页支持点击行 seek、滚轮手动浏览（锁住当前位置，不再跟随播放）、回到
  当前行恢复跟随、翻译/罗马音/时间/背景开关、字号调整与复制歌词。
  `nowplaying/lyrics.rs` 的 `LyricPanel` 是独立实体：
  行高固定、渲染行数按窗口高度估算、视口居中裁剪，小数行差以亚像素 `top`
  平移；平滑滚动由后台定时器推进，停摆时回退到目标位置，保证滚动必然生效。
  当前行用 `StyledText` 按字符 run 逐字由暗变亮：优先使用 KRC/YRC 的逐字
  时间轴，行级 LRC 则把行进度均匀分到每个字符；翻译与罗马音随行进度渐亮。
  滚动动画只重绘歌词。右侧唱片使用内嵌真实封面的 SVG 黑胶盘，播放时整盘
  绕中心旋转、暂停时停止；盘面与标签只绘制一次，逐帧仅做变换。音乐库按
  平台读取喜欢列表、歌单、关注歌手、云盘与
  听歌历史，不支持的平台明确显示能力边界。
- 网易云/酷狗账号页走适配器真实扫码流程，二维码由 `qrcode` 在本地生成；
  QQ 明确引导使用 CLI 导入浏览器 Cookie。
- 左栏与浮动播放条是共享组件；正在播放页隐藏左栏，保持沉浸式布局。播放条
  进度支持点击/拖动 seek；音量按钮悬停自动展开竖向滑杆、移出延迟收起，
  点击按钮静音/恢复；队列按钮直接进入正在播放页的队列 tab。
- 合集、歌手与队列列表使用虚拟列表，页面状态直接持有
  `Arc<[Track]>`；队列快照按 `PlayQueue::revision()` 缓存，播放进度刷新
  不会重复深拷贝整份曲目表。
- 外观支持深色、浅色与跟随系统，偏好写入 `AppConfig.theme`；切换时同时更新
  GPUI Kit 组件主题与页面业务 token。
- 系统能力包括 macOS Now Playing/媒体键、Linux MPRIS、全局媒体快捷键、
  macOS 菜单栏/系统托盘和独立迷你播放器。所有入口只向主应用发送命令，播放
  状态仍由同一个 `AudioPlayer` 与队列持有。
- Last.fm 仅在 `LASTFM_API_KEY`、`LASTFM_API_SECRET`、`LASTFM_SESSION_KEY`
  同时存在时启用；本地曲目读取同目录 `.lrc`，支持 UTF-8 与 GB18030。
- 云盘上传与插件音乐源尚未扩展统一 `Platform` 能力，设置页明确标注边界，
  不提供无真实后端的假入口。

运行：

```bash
cargo run -p music-desktop
```

### music-cli —— 命令行入口

CLI 与 TUI 共用平台注册与平台范围解析；并发搜索与换源解析已下沉到
`music-service`。`app.rs` 只保留跨命令共享能力，具体命令在 `app/commands/`
下按领域拆分：

- `platform_order` —— 把 `--only` / `--from` 归一成搜索平台列表
- 搜索命令与 TUI 搜索/目录 —— 调用 `music_service::aggregate::search_all`
- `cmd_play` 与 TUI 播放 —— 调用 `music_service::switch::resolve_playable`

`system` / `login` / `playlist` / `account` / `discovery` / `media` / `play` /
`local` 各自负责一类命令；歌单与账号的通用渲染仍在对应领域模块内，避免跨层反向依赖。

`session.rs` 统一登录会话的导入、在线复核、刷新与登出；`browser_cookie.rs`
只负责探测本机浏览器/profile 与读取目标站点 Cookie，随后仍交给 `session.rs`
校验和持久化。CLI `login` / `logout` / `refresh` 与 TUI 登录弹窗共用导入和登出
实现，避免两套凭据读写逻辑漂移。TUI 打开登录弹窗时只调用 `Platform::status()`
自动检测，不刷新票据。

TUI 代码在 `tui/`：`mod.rs` 负责终端与事件循环；`app/mod.rs` 只保留 `App` 生命周期、
事件分发、键盘路由与会话读写，状态类型在 `app/state.rs`，异步/平台边界在
`app/service.rs`。搜索、专辑/MV、歌单、本地与账号曲目、播放、登录、平台状态分别放在
`app/search.rs`、`catalog.rs`、`playlist.rs`、`library.rs`、`playback.rs`、
`login.rs`、`system.rs`。渲染侧同理，`ui.rs` 负责总布局与左右面板路由，
`ui/search.rs` / `playlist.rs` / `catalog.rs` / `library.rs` / `player.rs` 各负责
一块界面，`ui/widgets.rs` 与 `ui/login.rs` 放共享组件和登录弹窗。播放控制委托给
`music-player`。

## 三、依赖关系

```
music-desktop
  ├── music-core
  ├── music-adapter
  ├── music-service
  ├── music-player
  ├── music-store
  ├── music-local
  └── gpui-kit / qrcode / image / reqwest

music-cli
  ├── music-core
  ├── music-adapter
  ├── music-service
  ├── music-player
  ├── music-store
  ├── music-local
  └── cookie-scoop（浏览器 Cookie 只读）

music-service
  ├── music-core
  └── music-adapter

music-player
  └── music-core

music-adapter
  └── music-core

music-store   ── music-core
music-local   ── music-core
```

规则：`music-core` 永远是最底层，不反向依赖。`music-store` 与 `music-local` 互不依赖。

## 四、数据流

### 4.1 搜索流（已实现）

```
CLI / TUI: 搜索命令
  ├─> --only / --from -> platform_order() 决定参与搜索的平台
  └─> SearchQuery { keyword, category, limit }
        └─> music_service::aggregate::search_all()
              └─> [并发] Platform::search()  × N（--only 时为 1）
              └─> 网易云网页版 / QQ Web / 酷狗 live
                    └─> 请求平台接口并映射为 Vec<SearchHit>
  <── 按平台分组打印
```

网易云固定走 `netease::web::NeteaseWebPlatform::search`，请求
`POST /api/cloudsearch/pc`，返回统一的 `Vec<SearchHit>`。酷狗默认使用公开
移动端搜索；配置签名材料后自动切到社区网关。

### 4.2 播放与换源流（已实现）

```
CLI / TUI: 播放
  │
  ├─ 1. music_service::aggregate::search_all()（category = Song），取首选平台第一条为目标
  │
  ├─ 2. music_service::switch::resolve_playable()
  │        ├─ probe(target)  ────────> Availability
  │        ├─ Playable      → 进入按档位取流
  │        └─ 其他          → 进入换源候选
  │
  ├─ 3. 高质优先换源：请求档位从高到低
  │        └─ 同一档位内：目标优先，其余按匹配分降序
  │              ├─ probe 一次，Playable 则 play_url(当前档位)
  │              ├─ 实际档位达标 → 选中
  │              └─ 静默降级 → 记兜底，继续找同档位其他源
  │
  └─ 4. 全部平台降级 ────> 下一档；最终可回退试听
         └─ play_url(track, quality) ────> PlayUrl { url, quality, expires_in }
```

### 4.3 网易云网页版流（默认）

```
CLI: 默认平台
  └─> NeteaseWebConfig::from_env()
        └─> NeteaseWebPlatform::new(config)
              ├─ status()  -> GET /api/nuser/account/get
              ├─ search()  -> POST /api/cloudsearch/pc
              ├─ probe()   -> GET /api/song/enhance/player/url/v1
              ├─ play_url()-> 同上，空 URL -> NeedsAccount / Unavailable
              └─ lyric()   -> GET /api/song/lyric
                    └─ WebClient
                          ├─ 读取 Cookie 文件 / NETEASE_WEB_COOKIE
                          ├─ from_cookie() -> status() 校验后 save_session()
                          ├─ 每次响应合并 Set-Cookie
                          └─ 登录:
                                ├─ login_with_qr()
                                │    POST interface.music.163.com/api/login/qrcode/unikey
                                │    -> music.163.com/login?codekey=...
                                │    -> 801/802/803
                                ├─ login_with_cellphone_password()
                                │    GET /api/nuser/account/get (NMTID)
                                │    -> POST /api/w/login/cellphone（password=MD5）
                                ├─ login_with_cellphone_captcha()
                                │    POST /api/w/login/cellphone（captcha）
                                ├─ login_with_email_password()
                                │    POST /api/w/login（username + password=MD5）
                                └─ send_login_captcha()
                                     POST /api/sms/captcha/sent
                                     成功后复核状态并保存 MUSIC_U + __csrf
```

网页版匿名可搜索、看详情/歌词，免费曲可匿名取流；付费/会员曲返回空 URL 时
显式映射为 `NeedsAccount`，不会伪造直链。

### 4.4 TUI 播放流（已实现）

```
samewave [--only <平台>] [--from <平台>]   # 无参数默认进入 TUI
  ├─> 启动恢复：读取 ~/.config/music-player/tui-session.json
  │              └─ 恢复队列 / 当前曲目 / 进度 / 音量 / 循环 / 随机 -> 暂停态
  └─> App 事件循环（crossterm 输入线程 + tokio 80ms tick）
        ├─ / 统一搜索 -> [并发] 歌曲 / 专辑 / 歌手（--only 时仅 1 个平台）
        │            ├─ 每平台分别取 10 / 6 / 6 条
        │            ├─ 结果按 source 分成网易云 / 酷狗 / QQ 三列，列内按 曲/辑/人 排序
        │            ├─ 歌曲 Enter -> resolve_playback()
        │            └─ 专辑/歌手 Enter -> 能力预检 -> 详情
        ├─ c 全局平台作用域 -> 全部 / 单平台；重跑当前搜索或浏览视图
        ├─ y/H 账号曲目 -> 每日推荐 / 我喜欢的音乐
        │              ├─ Platform::daily_recommendations() / liked_song_ids() / liked_songs()
        │              ├─ L -> set_track_liked() 切换红心
        │              └─ 曲目 Enter 复用下方 resolve_playback()
        ├─ p/m/f/t 歌单 -> 搜索 / 我的（三平台），广场与榜单（三平台）
        │              ├─ Platform::search_playlists() / my_playlists()
        │              ├─ playlist_square() / toplist()
        │              └─ Enter -> playlist_detail_with_tracks()（trackIds 全量顺序）
        │                          └─ 曲目 Enter 复用下方 resolve_playback()
        ├─ 歌单详情 -> e/i/T 改名/描述/标签，A 加歌，x 移除（网易云、酷狗）
        │              └─ S 收藏/取消收藏，D 删除（网易云、酷狗，输入 yes 确认）
        ├─ 专辑 / 歌手详情 <- 统一搜索 Enter
        │              ├─ album_detail() -> 专辑曲目
        │              ├─ artist_detail() -> 热门歌曲 / 热门专辑
        │              ├─ Tab 切换热门歌曲 / 热门专辑
        │              ├─ 热门专辑 Enter -> album_detail()，Esc 返回歌手
        │              └─ 曲目 Enter 复用下方 resolve_playback()
        ├─ V MV -> 搜索 -> 能力预检 -> Enter -> mv_detail()
        │              └─ Enter -> mv_play_url() -> 系统播放器 mp4 直链
        ├─ Enter  -> resolve_playback()
        │              ├─ probe(target)
        │              ├─ 不可用 -> matcher + probe 其他平台
        │              ├─ play_url(chosen, quality) -> PlayUrl
        │              └─ Platform::lyric(chosen)（必要时回退到原曲目）
        ├─ PlayUrl -> music_player::AudioPlayer
        │              └─ 解码线程：HTTP Range 流式读取 -> symphonia 解码
        │                    -> PCM 环形缓冲 -> 音频线程 Sink 输出
        ├─ l       -> 统一登录选择（先选平台，再选该平台登录方式）
        │              ├─ 打开弹窗自动检测三平台登录态，r 重新检测
        │              ├─ 扫码方式：网易云 / 酷狗 App / 酷狗微信 / QQ 手机 QQ / QQ 微信
        │              │    ├─ 网易云/酷狗：qrcode 生成带静区的终端二维码
        │              │    ├─ QQ：解码上游 PNG/JPEG 后在终端绘制；失败才打开图片兜底
        │              │    ├─ QQ：申请二维码 15 秒超时，失败明确结束，不长期停留
        │              │    └─ r 重新获取 / Esc 取消并终止轮询
        │              ├─ 网易云表单：手机号密码 / 短信验证码 / 网易邮箱密码
        │              │    ├─ Tab/↑↓ 切字段，Ctrl+S 发短信，Enter 登录，Esc 返回
        │              │    └─ 密码遮罩，不写入会话文件或日志
        │              ├─ 酷狗表单：手机验证码
        │              │    └─ Ctrl+S 发送短信，Enter 登录；微信扫码走二维码流程
        │              ├─ Cookie/Token 导入：网易云/QQ 选择浏览器 profile；酷狗输入 token 文件路径
        │              ├─ 账号操作：退出登录（不占登录方式编号）
        │              ├─ Planned 方式：展示原因，不启动假流程
        │              └─ 成功后重建平台注册表并刷新登录状态
        ├─ tick   -> PlaybackSnapshot -> 进度 / 歌词 / 自动下一首
        └─ 每 5 秒 / 退出 -> persist_session() -> 原子写入 tui-session.json
```

UI 永远不直接解码音频；`AudioPlayer` 通过 `PlaybackSnapshot` 汇报状态。
没有音频设备的机器使用降级时间轴，界面明确标注，不会生成模拟曲目数据。

统一搜索结果存在 `search_items`（`SearchItem = Track | Album | Artist`），
按 `source` 分到三列；每列有独立选择索引，`[` / `]` 切列。
歌单浏览跟随全局平台作用域：三平台共用 `Platform` trait；`p` 搜索、`m` 我的歌单、
`f` 歌单广场与 `t` 官方榜单三平台可用。歌单写操作三平台均已接入；QQ 的榜单与
“我喜欢”会拒绝元数据编辑。
各平台通过 `Platform::capabilities()` 声明可选能力，TUI 在进入功能前统一预检。
账号曲目入口也走能力表：三平台都提供每日推荐；网易云与 QQ 提供喜欢列表与红心，
酷狗未接入的喜欢入口会在打开前明确提示。
运行时没有模拟数据层。

### 4.5 本地播放流（已实现）

```
CLI: samewave local scan <目录>
  └─> scan::collect_from_roots
        └─> 逐文件比较 (大小, 修改时间)
              ├─ 未变 -> 复用索引条目
              └─ 新增/变更 -> tag::read (lofty)
                    └─> LocalTrack { Track(source=Local), path, stamp }
                          └─> local-library.json（0600，原子写入）

CLI: samewave local play <路径或关键词>
  ├─ 现有文件 -> tag::read + LocalTrack::new
  └─ 关键词 -> LocalLibrary::search
        └─> AudioPlayer::load_file(track.key(), path, duration)
              └─> 解码线程读盘 -> symphonia 解码 -> PCM 环形缓冲 -> Sink

TUI: samewave（无参数）-> F 打开本地库
  └─> LocalLibrary::load
        ├─> o 选择目录 -> 后台 scan + save -> 自动刷新列表
        └─> 本地过滤 -> AudioPlayer::load_file
              └─> 直接读盘，不探测、不换源、不联网
```

扫描只解析新增或变更文件；标签缺失时回退文件名。导入 M3U/M3U8 时相对路径按
播放列表所在目录解析，纯文本按「歌手 - 歌名」匹配本地库。导出的播放列表只写
引用，不复制音频。TUI 内可用 `o` 逐级选择音乐文件夹并后台扫描，完成后自动
刷新曲库；CLI 的 `samewave local scan` 与 TUI 共用 `LocalLibrary::scan`，只是入口
不同。无音频设备时仍走显式降级时间轴。

### 4.6 已迁入 music-service 的聚合路径

```
music-cli / TUI  ──>  music-service::aggregate::search_all()
                 ──>  music-service::switch::resolve_playable()
                        ├─> music-service::matcher::compare()
                        └─> music-adapter（各平台）
```

CLI、TUI 与将来的 GUI 共用同一套实现，不再各写一份。`migrate` 已接入 CLI，
`session` 已实现，等待 GUI 接入。

## 五、关键设计约束

| 约束 | 原因 |
|---|---|
| 平台特化逻辑只写在平台目录内 | 三家的参数、签名、响应结构完全不同 |
| 跨平台通用逻辑沉到 `utils/` | 避免三份重复实现 |
| 播放与平台无关 | 拿到 `PlayUrl` 后，三家的音频在播放器眼里没有区别 |
| 直链不持久化 | 三家都是短时效签名，必须每次播放前重新取 |
| `Track` 用 source + source_id 作主键 | 三家的 id 体系互不兼容，无法合并 |
| 骨架文件保留完整的接口规划 | 接入真实接口时不必重新查证参数与坑 |
