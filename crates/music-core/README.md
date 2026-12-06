# music-core

领域模型与平台抽象。整个项目的最底层，**不依赖任何其他内部 crate**。

状态：✅ 完整（类型定义层面）。所有模型与 trait 均已定义，不含任何平台实现。

## 职责

1. 定义跨平台的**统一数据模型**，把三家的异构数据压平；
2. 定义 `Platform` trait，规定每家平台必须提供的能力；
3. 定义统一的错误类型、登录状态、登录方式声明与账号槽位。

## 模块

| 文件 | 内容 |
|---|---|
| `src/lib.rs` | 统一导出 |
| `src/platform.rs` | `Platform` trait、`PlatformCapabilities`、`PlatformError`、`PlatformStatus`、`PlatformCategorySupport` |
| `src/model/` | 领域模型，按实体分组，详见 [model/README.md](src/model/README.md) |

## 对外接口

### 模型（`model/`）

| 类型 | 说明 |
|---|---|
| `PlatformId` | 平台标识：`Netease` / `Kugou` / `QQ` / `Local`；`all()` 仍只返回三个网络平台 |
| `Quality` | 归一化音质：`Low128` / `High320` / `Flac` / `Flac24Bit` / `HiRes` |
| `Track` | 曲目，`source` + `source_id` 为跨平台唯一标识 |
| `Artist` | 歌手 |
| `Availability` | 可用性：`Playable` / `Preview` / `Unavailable` / `NeedsAccount` |
| `PlayUrl` | 播放直链（短时效） |
| `SearchCategory` | 搜索分类：`Song` / `Album` / `Artist` / `Playlist` / `Mv` / `Lyric` |
| `SearchQuery` | 搜索请求 |
| `SearchHit` | 搜索结果枚举 |
| `Album` / `ArtistItem` / `Playlist` / `MvItem` / `LyricHit` | 各类实体 |
| `Lyric` / `LyricLine` / `Syllable` / `LyricKind` | 歌词（行级与逐字） |
| `Comment` / `Radio` / `RadioProgram` / `RankingBoard` / `Account` / `VipStatus` | 其他实体 |
| `LoginMethod` / `LoginMethodKind` / `LoginMethodStatus` | 登录入口元数据；`Available` / `Planned` / `Unavailable` |
| `AccountSlot` | 多账号逻辑槽位，`platform + method_id + slot_id`；不含凭据 |

### 平台抽象（`platform.rs`）

```rust
#[async_trait]
pub trait Platform: Send + Sync {
    fn id(&self) -> PlatformId;
    fn category_support(&self) -> Vec<PlatformCategorySupport>;
    fn capabilities(&self) -> PlatformCapabilities;
    fn login_methods(&self) -> Vec<LoginMethod>;
    async fn status(&self) -> Result<PlatformStatus, PlatformError>;
    async fn search(&self, query: &SearchQuery) -> Result<Vec<SearchHit>, PlatformError>;
    async fn probe(&self, track: &Track) -> Result<Availability, PlatformError>;
    async fn play_url(&self, track: &Track, quality: Quality) -> Result<PlayUrl, PlatformError>;
}
```

| 方法 | 语义 |
|---|---|
| `id` | 平台标识 |
| `category_support` | 该平台官方支持的分类及其参数映射 |
| `capabilities` | 可选能力表；界面在进入歌单广场/榜单/写操作/详情前预检 |
| `login_methods` | 登录入口声明；只返回元数据，`Planned` 不得执行 |
| `status` | 登录状态（未登录 / 已登录 + 是否 VIP / 已过期） |
| `search` | 按统一分类搜索 |
| `probe` | 探测某首歌在当前账号下能否播放 |
| `play_url` | 取播放直链（短时效，不可缓存为长期状态） |

`PlatformCapabilities` 默认全部关闭；`read_only_playlists()` 打开歌单搜索与
“我的歌单”。网易云网页版声明全部能力；酷狗声明歌单读写与每日推荐等能力；
QQ 声明歌单读写、红心、榜单、专辑/歌手详情与每日推荐。TUI 用它统一生成入口
提示和打开前预检，避免先展示功能、执行后才报 `NotImplemented`。

`login_methods()` 默认返回空列表，三个平台都显式声明。它把“平台”和“登录方式”
分开：同一平台可以有二维码、Cookie 导入、手机密码、短信验证码、邮箱密码或
第三方授权等多种入口。`LoginMethod::id` 是 CLI `--method` 与账号槽位使用的稳定
标识；`Available` 必须有真实执行器，`Planned` 只表示接口已预留。

### 错误类型

`PlatformError` 的变体：

| 变体 | 触发场景 |
|---|---|
| `Network` | 超时、连接失败、HTTP 非 2xx |
| `Unauthorized` | 未登录或登录过期 |
| `BadResponse` | 响应结构异常 |
| `RiskControl` | 验证码、设备验证、频率限制 |
| `Config` | 本地配置或签名材料错误 |
| `UnsupportedCategory` | 该平台不支持该分类 |
| `NotImplemented` | 尚未接入 |

## 依赖

无内部依赖。外部依赖：`serde`、`thiserror`、`async-trait`。

## 使用示例

```rust
use music_core::{SearchCategory, SearchQuery, Track, Artist};

// 构造搜索请求
let query = SearchQuery::new("晴天", SearchCategory::Song, 5);

// 构造曲目
let track = Track {
    source: music_core::PlatformId::Netease,
    source_id: "186016".to_string(),
    title: "晴天".to_string(),
    artists: vec![Artist::new("周杰伦")],
    album: Some("叶惠美".to_string()),
    duration_secs: 269,
    cover_url: None,
};
assert_eq!(track.key(), "netease:186016");
```

## 上层如何用它

`music-adapter` 实现 `Platform`；`music-service` 消费 `Track` 做聚合、匹配与换源；
`music-cli` 把它们串起来。任何需要「统一曲目」概念的地方，都应该用这里的
`Track` 而不是各平台原始结构。
