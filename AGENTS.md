# AGENTS.md

多平台音乐聚合播放器：Rust workspace，7 个 crate。登录自己的账号，做单曲换源与歌单迁移。

当前阶段已删除模拟数据层，默认走真实接入：**网易云网页版 + 酷狗公开接口 +
QQ 社区 Web**。默认搜索、探测、取流会联网。网易云固定使用网页版，不接入官方
OpenAPI。酷狗公开接口匿名可用；只有同时提供 `KUGOU_SIGN_SALT` 与
`KUGOU_URL_KEY_SALT` 时才自动切到社区网关。网页版只使用用户自己的网页 Cookie
与公开网页接口，不实现/传播社区 Web 路由的逆向签名。签名材料与设备标识只从
外部注入，代码不内置真实盐值或指纹。

## 命令

```bash
cargo build          # 必须无 warning
cargo test           # 必须全绿
cargo fmt

cargo run                            # 默认启动 TUI（自动恢复上次队列）
cargo run -- sources                  # 已注册平台登录状态
cargo run -- categories               # 官方搜索分类对照表
cargo run -- search 晴天 -c song
cargo run -- play 晴天 --from qq      # 演示多级换源
cargo run -- tui 晴天                 # 指定关键词启动 TUI（按 F 浏览本地库）
cargo run -- login                    # 网易云网页版扫码登录
cargo run -- login qq --method web-cookie  # 自动识别浏览器并选择导入
cargo run -- refresh kugou            # 酷狗 token 刷新；网易云/QQ 为复核续存
cargo run -- logout --all             # 删除三个平台的本地会话
cargo run -- local scan ~/Music       # 本地目录扫描（增量索引）
cargo run -- local play 晴天          # 本地曲目直接播放
```

## 完成标准

改完一处代码，以下全部满足才算完成：

1. `cargo build` 无 warning；
2. `cargo test` 全绿；
3. 改的是平台代码 → 三个平台的目录仍然同构且都能编译；
4. 改了公开 API 或模块状态 → `docs/API.md` 与对应 README 同步更新。

## 先读哪里

| 需要 | 文档 |
|---|---|
| 架构、依赖关系、数据流 | [docs/STRUCTURE.md](docs/STRUCTURE.md) |
| 公开 API 的准确签名 | [docs/API.md](docs/API.md) |
| 网易云官方/社区接口调研 | [docs/NETEASE_RESEARCH.md](docs/NETEASE_RESEARCH.md) |
| 酷狗官方/社区接口调研 | [docs/KUGOU_RESEARCH.md](docs/KUGOU_RESEARCH.md) |
| QQ音乐官方/社区接口调研 | [docs/QQ_RESEARCH.md](docs/QQ_RESEARCH.md) |
| 某个平台的特有坑与参数映射 | `crates/music-adapter/src/<平台>/README.md` |
| 项目定位与各 crate 状态 | [README.md](README.md) |
| 三家平台的接口调研与合规边界 | [音乐平台API调研报告.md](docs/音乐平台API调研报告.md) |

## 状态认知 —— 动手前必读

仓库里既有实现文件，也有骨架文件。骨架文件只有文档注释和 TODO，没有一行代码；
动手前先用下面的 `wc -l` 方法确认。

**有实现**：`music-core` 全部、`music-adapter` 的 `mod.rs` / `search.rs` / `load.rs`、
网易云的 `detail` / `playlist` / `user` / `auth` / `lyric` / `recommend` / `comment` / `rank` /
`suggest` / `radio`、`netease/web/`（网页版）、`kugou/live/`、`qq/live/`、
`utils` 的 `text` / `cache` / `lyric_fmt` / `http`、`music-service` 全部
（含 `matcher`）、`music-cli`、`music-player`、`music-store` 全部、`music-local` 全部。

**是骨架**：酷狗、QQ 各自的 `detail` / `playlist` / `user` / `auth` / `lyric` / `recommend` /
`comment` / `rank` / `suggest` / `radio`；`utils/sign` 仅是位置说明。

判断方法：

```bash
wc -l crates/music-adapter/src/kugou/*.rs      # 10 行左右的是骨架
```

两条禁令：

- **不要在骨架文件里写看起来能用的假实现**。骨架的 TODO 是接口规划，不是待填的空函数。
- **不要引用未实现的 API**。写调用前先确认被调方存在且不是骨架。

## 硬约束

| 约束 | 原因 |
|---|---|
| 平台特化逻辑只写在平台目录内 | 三家的参数、端点、音质编码、签名没有一项能共用 |
| 网易云固定网页版 | 使用 Cookie + 数字 id，不接入官方 OpenAPI |
| 跨平台通用逻辑才放 `utils/` | 否则三份重复实现 |
| 三个平台目录必须同构 | 加一个能力 = 三个平台各加一个同名文件 |
| 上层只依赖 `Platform` trait | 不感知底层是网页版还是社区接口 |
| `Track` 用 `source` + `source_id` 作主键 | 三家的 id 体系互不兼容 |
| 直链不持久化，缓存必带 TTL | 三家都是短时效签名，过期使用会 403 |
| 凭据不进日志、不进埋点 | |

## 常见改动去哪

| 改动 | 位置 |
|---|---|
| 搜索分类参数 | `crates/music-adapter/src/<平台>/search.rs` 的 `CATEGORIES` |
| 音质档位映射 | `crates/music-adapter/src/<平台>/load.rs` |
| 端点或路由头常量 | 同上两个文件的 `ENDPOINT*` / `ROUTER_HEADER` |
| 新增实体模型 | `crates/music-core/src/model/` 下新建文件 + 在 `mod.rs` 导出 |
| 换源匹配规则 | `crates/music-service/src/matcher.rs` |
| CLI 命令 | `crates/music-cli/src/main.rs`（定义）+ `app.rs`（实现）+ `render.rs`（输出） |
| TUI 界面 | `crates/music-cli/src/tui/`（`app.rs` 状态、`ui.rs` 绘制） |
| 网易云网页版搜索 / 取流 | `crates/music-adapter/src/netease/web/search.rs`、`load.rs` |
| 网易云网页版 Cookie / 登录 | `crates/music-adapter/src/netease/web/config.rs`、`login.rs` |
| 酷狗 live 配置 / 签名注入 | `crates/music-adapter/src/kugou/live/config.rs` |

## 代码风格

- 异步：`async-trait` + `tokio`；
- 错误：库层用 `PlatformError`（`thiserror`），CLI 层用 `anyhow`；
- 注释与文档字符串用中文，标识符用英文；
- 骨架文件的 TODO 要写明具体接口路径与平台差异，不要只写「待实现」。

## 已知坑（写代码前记住）

| 平台 | 坑 |
|---|---|
| QQ | 128k/320k 的 vkey 前缀是 `M500`/`M800`（**MP3**）；AAC 走 `C400`，格式按实际返回前缀判断 |
| QQ | vkey 文件名：无 `media_mid` 时 songmid 出现两次；有 `media_mid` 时用 `M500{media_mid}.mp3`，接入前实测 |
| QQ | 无权限表现为 `purl` 为空字符串，不是错误码 |
| 酷狗 | `dfid`/`mid`/`uuid` 参与请求签名，丢了会报签名错误 |
| 酷狗 | 歌曲主键是 32 位 hash，不是数字 id |
| 酷狗 | 真实搜索字段大小写混用：`AuthorId` / `MvID` / `Duration` / `SingerName` |
| 酷狗 | 匿名或随机设备下 `/v5/url` 可能被 SSA 设备验证拦截，不绕过 |
| 网易云网页版 | 歌单详情只返回 10 首；`trackIds` 完整，全量按它分批走 `/api/v3/song/detail` |
| 网易云网页版 | 榜单列表走 `/api/toplist`，详情仍走 `/api/v6/playlist/detail` |
| 网易云 | 评论 type 顺序是 0 歌曲 / 1 MV / 2 歌单 / 3 专辑 / 4 节目 / 5 视频 |
| 网易云 | 相似歌单的种子是歌曲 id，不是歌单 id |
| 网易云 | `/like` 的参数是 `id`，不是 `trackId` |
| 网易云 | 电台分类推荐用 `/dj/recommend/type` + `type` |
| 网易云网页版 | 歌单标签用 `;` 分隔；平台标签库外的标签可能返回 `code=200` 但不保存 |
| 网易云网页版 | `__csrf` 参与歌单写操作，不能丢 |
| 网易云网页版 | 搜索直连 `POST /api/cloudsearch/pc`，匿名即可用；不是社区封装的 `/cloudsearch` |
| 网易云网页版 | 扫码 key/poll 走 `interface.music.163.com` 的表单 POST `type=3`；二维码内容是 `https://music.163.com/login?codekey=<unikey>` |
| 网易云网页版 | 匿名播放付费曲会返回空 URL + `code=-110`，必须显式判成需登录/会员，不能当成功 |
| 网易云网页版 | 登录态看 `MUSIC_U`，`__csrf` 参与写操作；Cookie 文件 Unix 权限必须是 `0600` |
| 通用 | 「不可播」常表现为空值/空串，需要显式判断而不是等报错 |

## 合规红线

这是个人自用工具。以下不做：

- 分发账号凭据、做账号池或共享会员；
- 把音频转存/缓存后对外提供；
- 在公开文档或代码里写入真实密钥、盐值、设备指纹或破解方法；
  酷狗 live 的签名算法只保留在 `kugou/live/`，真实材料由外部环境注入。
- 网易云网页版只使用用户自己的登录 Cookie，不绕过付费/会员；空播放 URL 明确报 `NeedsAccount` / `Unavailable`。
- 酷狗 live 不内置真实盐值、设备指纹或 `kg-*` 指纹头，签名材料只从环境变量注入。

边界细节见 [音乐平台API调研报告.md](docs/音乐平台API调研报告.md) 第 4 节。
