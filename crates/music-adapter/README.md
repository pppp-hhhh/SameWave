# music-adapter

平台适配层。把三家的异构接口包装成统一的 `Platform` 实现。

状态：⚠️ 部分实现。默认注册网易云网页版、酷狗公开接口与 QQ 社区 Web。
默认命令会联网，不再有模拟数据层。

## 目录组织

```
src/
├── lib.rs          注册表
├── netease/        网易云（参数构造 + web/ 网页版）
├── kugou/          酷狗（参数构造 + live/ 社区网关）
├── qq/             QQ音乐（参数构造 + live/ 社区 Web）
└── utils/          与平台无关的公共工具
```

三家平台**结构同构**，每个平台目录内的文件职责见各子目录 README。

## 对外接口

```rust
pub type PlatformMap = HashMap<PlatformId, Box<dyn Platform>>;

pub fn build_platforms() -> Result<PlatformMap, PlatformError>

pub fn build_platforms_with_overrides(
    netease_override: Option<Box<dyn Platform>>,
    qq_override: Option<Box<dyn Platform>>,
    kugou_override: Option<Box<dyn Platform>>,
) -> PlatformMap

pub fn category_matrix_of(
    platforms: &PlatformMap,
) -> Vec<(PlatformId, Vec<PlatformCategorySupport>)>
```

`build_platforms()` 构造网易云网页版、酷狗公开接口与 QQ 社区 Web。酷狗在
签名材料齐全时由适配器自动切到社区网关；`--kugou-live` / `KUGOU_LIVE=1`
仅作为兼容开关。`build_platforms_with_overrides(..)` 只注册传入的 `Some`
平台，`None` 不会补任何模拟数据。上层只通过 `Platform` trait 调用，不感知具体实现。

三个平台的 `auth::login_methods()` 都通过各自的 `Platform::login_methods()`
暴露同一份入口清单，CLI 与 TUI 共用。清单只含元数据；`Planned` 入口会被
明确拒绝执行，不会用假流程冒充可用。

## 每个平台目录的职责划分

| 文件 | 职责 | 状态 |
|---|---|---|
| `mod.rs` | 模块导出与平台常量 | ✅ |
| `search.rs` | 分类映射 + 搜索参数构造 | ✅ |
| `load.rs` | 音质映射 + 探测/取流参数构造 | ✅ |
| `detail.rs` | 歌曲/专辑/歌手详情 | ✅ 网易云参数构造 / 🔲 酷狗、QQ |
| `playlist.rs` | 歌单实体与操作 | ✅ 网易云参数构造 / 🔲 酷狗、QQ |
| `user.rs` | 账户信息、会员、收藏 | ✅ 网易云参数构造 / 🔲 酷狗、QQ |
| `auth.rs` | 登录入口声明与凭据字段；执行器在各平台 `web/` 或 `live/` 内 | ✅ 三平台 |
| `lyric.rs` | 歌词接口 + 私有格式解密 | ✅ 网易云参数构造 / 🔲 酷狗、QQ |
| `recommend.rs` | 每日推荐、私人FM | ✅ 网易云参数构造 / 🔲 酷狗、QQ |
| `comment.rs` | 评论 | ✅ 网易云参数构造 / 🔲 酷狗、QQ |
| `rank.rs` | 排行榜 | ✅ 网易云参数构造 / 🔲 酷狗、QQ |
| `suggest.rs` | 搜索建议与热搜 | ✅ 网易云参数构造 / 🔲 酷狗、QQ |
| `radio.rs` | 电台与节目 | ✅ 网易云参数构造 / 🔲 酷狗、QQ |
| `netease/web/` | 网页版：状态、搜索、单曲/专辑/歌手详情、歌词、评论、相似歌曲、探测、取流、Cookie 登录、歌单读写 | ✅ 默认 |
| `qq/live/` | 社区 Web：状态、搜索、详情、探测、取流、扫码登录 | ✅ 默认 |
| `kugou/live/` | 公开接口 + 社区网关：状态、搜索、探测、取流、扫码登录 | ✅ 默认 |

## 为什么按平台分目录而不是按功能分

三家的搜索参数、端点、音质编码、签名方式**没有一项能共用**：

| | 网易云 | 酷狗 | QQ |
|---|---|---|---|
| 搜索分类参数 | `type=1/10/100…` | `type=song/album…` | `t=0/2/1/3/12/7` |
| 搜索端点 | `/api/cloudsearch/pc` | `/v2/search/song` 等 | `SearchAdaptor/do_search_v2` |
| 取流端点 | `/api/song/enhance/player/url` | `/v5/url` + `x-router` | `musicu.fcg` + vkey |
| 音质参数 | `level=standard/exhigh/lossless` | `quality=128/320/flac` | `fileType=M500/M800/F000/RS01` |

QQ 没有独立的 24bit 档，`Flac24Bit` 与 `HiRes` 共用 `RS01`；蝰蛇与 DSD
在 QQ 没有对应资源，参数构造返回 `None`，由换源层自动降级。

按功能拆（`search.rs` 放三个平台的分支）会导致每个函数里三个 `match` 分支。

## 依赖

`music-core`。外部：`async-trait`、`anyhow`、`serde`、`tokio`、`tracing`；
测试用 `wiremock` 固定 HTTP 响应，不访问真实平台。

## 使用示例

```rust
use music_adapter::build_platforms;
use music_core::{PlatformId, SearchCategory, SearchQuery};

let platforms = build_platforms()?;
let netease = platforms.get(&PlatformId::Netease).expect("默认注册网易云");

let hits = netease
    .search(&SearchQuery::new("晴天", SearchCategory::Song, 5))
    .await?;

for hit in hits {
    println!("{}", hit.display_line());
}
```

CLI 默认就是网易云网页版 + 酷狗公开接口 + QQ Web。酷狗在外部签名材料齐全时
自动使用社区网关；公开接口继续作为后备。

## 常见改动位置

| 要改的 | 位置 |
|---|---|
| 分类参数 | 各平台 `search.rs` 的 `CATEGORIES` |
| 音质映射 | 各平台 `load.rs` 的音质参数函数 |
| 请求与解析 | 各平台 `web/` 或 `live/` |
| 通用 HTTP | `utils/http.rs` |
| 网易云网页版 Cookie / 请求 | `netease/web/config.rs`、`netease/web/client.rs` |
| 平台注册 | `lib.rs` 的 `build_platforms*` |

## 子文档

- [netease/](src/netease/README.md)
- [kugou/](src/kugou/README.md)
- [qq/](src/qq/README.md)
- [utils/](src/utils/README.md)
- [网易云接口调研](../../docs/NETEASE_RESEARCH.md)
