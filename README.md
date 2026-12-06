<p align="center"><img src="assets/branding/samewave-icon.png" width="112" alt="SameWave 图标"></p>

# SameWave

**SameWave** 是一个用 Rust 编写的多平台音乐聚合播放器。它把网易云、酷狗和 QQ 音乐的搜索、播放、歌单与账号能力统一到一套领域模型中，让应用层只依赖 `Platform` trait，不感知各平台的接口差异。

![SameWave architecture diagram](docs/architecture.svg)

高分辨率 PNG 版本见 [architecture.png](docs/architecture.png)。

## ✨ 核心能力

- **跨平台搜索与播放**：统一搜索分类、音质档位和播放地址探测。
- **单曲换源**：当当前平台不可播时，按标题、歌手和时长匹配其他平台曲目。
- **MV 与长音频**：MV 详情/清晰度/直链；QQ 长音频播客列表与节目。
- **评论与歌单管理**：QQ 评论发表/删除/点赞，三平台歌单读取与写操作。
- **歌单迁移**：跨平台读取歌单、去重并写入目标平台。
- **终端交互**：无参数启动 Ratatui TUI，脚本化命令共用同一个 `samewave` 二进制。
- **本地曲库**：扫描本地目录、读取标签、维护索引并直接播放；TUI 内可直接
  选择歌曲文件夹并后台扫描。
- **浏览器登录导入**：自动识别本机浏览器与 profile，选择后读取网易云 / QQ Cookie。
- **凭据安全**：优先使用系统钥匙串，Cookie 文件使用 `0600` 权限，凭据不进入日志。
- **短时效直链处理**：播放 URL 只在带 TTL 的内存缓存中使用，不写入持久化存储。

## 🚀 快速开始

### 环境要求

- Rust 1.75 或更高版本
- macOS / Linux / Windows
- 可访问网易云、酷狗和 QQ 音乐的网络环境

### 安装与构建

```bash
git clone https://github.com/pppp-hhhh/SameWave.git
cd SameWave
cargo build --release
```

构建产物位于 `target/release/samewave`。也可以直接安装到当前 Cargo 的
可执行目录：

```bash
cargo install --path crates/music-cli
```

### Beta 预发布

预发布包由 GitHub Actions 构建，支持 macOS Apple Silicon / Intel、Linux x86_64
和 Windows x86_64。可从 [GitHub Releases](https://github.com/pppp-hhhh/SameWave/releases)
下载，包含未签名二进制与 SHA-256 校验文件。Beta 接口与体验可能继续变化；
发布与校验流程见 [docs/RELEASING.md](docs/RELEASING.md)。

### 常用命令

```bash
cargo run --release --                  # 默认启动 TUI，并恢复上次播放队列
cargo run --release -- --help
cargo run --release -- sources
cargo run --release -- categories
cargo run --release -- search "晴天" --category song
cargo run --release -- play "晴天" --from qq
cargo run --release -- tui "晴天"
cargo run --release -- login
cargo run --release -- login qq --method web-cookie
cargo run --release -- refresh kugou
cargo run --release -- logout --all
cargo run --release -- local scan ~/Music
cargo run --release -- local play "晴天"
```

安装或用 Release 包解压后，命令名统一为 `samewave`：

```bash
samewave
samewave sources
samewave search "晴天"
```

## 🧱 架构

SameWave 是一个 Rust workspace，由 7 个 crate 组成。依赖方向自上而下，下层不反向依赖上层。

| Crate             | 职责                                                     |
| ----------------- | -------------------------------------------------------- |
| `music-core`    | 领域模型、`Platform` trait、平台 ID、音质与错误语义    |
| `music-adapter` | 网易云网页版、酷狗公开接口、QQ 社区 Web 的统一平台适配层 |
| `music-service` | 聚合搜索、单曲换源、歌单迁移与会话编排                   |
| `music-store`   | 配置、凭据、播放状态等本地持久化                         |
| `music-local`   | 本地音乐扫描、标签解析、索引与导入导出                   |
| `music-player`  | 播放队列、歌词同步、音频输出与播放控制                   |
| `music-cli`     | CLI 与 Ratatui TUI 入口                                  |

### 平台边界

| 平台    | 接入方式                 | 说明                                                     |
| ------- | ------------------------ | -------------------------------------------------------- |
| 网易云  | 网页版接口 + 用户 Cookie | 不接入官方 OpenAPI；扫码登录后复用自己的 Cookie          |
| 酷狗    | 公开接口；可选社区网关   | 匿名公开接口默认可用；签名材料仅由外部注入               |
| QQ 音乐 | 社区 Web 接口            | 只使用用户自己的登录材料；无权限时显式返回不可播或需登录 |

## 📦 状态

| 模块                                      | 状态                               |
| ----------------------------------------- | ---------------------------------- |
| 领域模型 / 匹配器 / 本地曲库 / CLI / TUI  | 可用                               |
| 网易云网页版 / 酷狗公开接口 / QQ 社区 Web | 已接入，受平台可用性与账号权限影响 |
| 聚合 / 换源 / 迁移 / 会话服务             | 已实现应用编排层                   |
| 配置 / 加密凭据 / 播放状态存储            | 已实现基础能力                     |
| 音效均衡器                                | 仍为规划骨架                       |

实际能力以 `cargo test` 与 CLI/TUI 运行结果为准。平台接口可能随时变化。

## 🔐 安全与合规

SameWave 定位为个人自用工具，不做账号池、不共享会员、不对外提供音频或凭据服务。

- 不在代码或文档中内置真实盐值、设备指纹、密钥或账号 Cookie。
- 酷狗社区网关签名材料只从环境变量或系统钥匙串注入。
- 网易云固定使用网页版，仅使用用户自己的 Cookie，不绕过付费或会员限制。
- 浏览器 Cookie 只在本机只读、仅在内存中拼接并交给登录校验，不打印、不写日志。
- 播放直链带短时效签名，只在内存中缓存并设置 TTL。
- 凭据写入文件时使用最小权限，并优先接入系统钥匙串。

更多边界细节见 [`音乐平台API调研报告.md`](docs/音乐平台API调研报告.md)。

## 🧪 开发

```bash
cargo fmt
cargo build
cargo test
```

提交前请确保：

- `cargo build` 无 warning；
- `cargo test` 全绿；
- 平台代码保持三平台目录同构；
- 公开 API 或模块状态变化时同步更新 `docs/API.md` 与对应 README。

### 文档导航

- [架构与数据流](docs/STRUCTURE.md)
- [公开 API](docs/API.md)
- [网易云调研](docs/NETEASE_RESEARCH.md)
- [酷狗调研](docs/KUGOU_RESEARCH.md)
- [QQ 音乐调研](docs/QQ_RESEARCH.md)
- [接口调研总报告](docs/音乐平台API调研报告.md)

## 📄 许可证

本项目使用 [MIT License](LICENSE)。
