# music-core::model

领域模型，按实体分组。所有类型都是纯数据结构 + 少量便捷方法，不含 IO。

状态：✅ 完整。

## 文件划分

| 文件 | 类型 | 说明 |
|---|---|---|
| `platform.rs` | `PlatformId`、`Quality` | 平台标识与音质归一化 |
| `track.rs` | `Track`、`Artist`、`Availability`、`PlayUrl` | 曲目与播放相关 |
| `search.rs` | `SearchCategory`、`SearchQuery`、`SearchHit` | 搜索相关 |
| `entity.rs` | `Album`、`ArtistItem`、`Playlist`、`PlaylistDetail`、`MvItem`、`LyricHit` | 各类实体 |
| `lyric.rs` | `Lyric`、`LyricLine`、`Syllable`、`LyricKind` | 歌词 |
| `comment.rs` | `Comment` | 评论 |
| `radio.rs` | `Radio`、`RadioProgram` | 电台 |
| `rank.rs` | `RankingBoard` | 排行榜 |
| `account.rs` | `Account`、`VipStatus` | 账户与会员 |
| `login.rs` | `LoginMethod`、`LoginMethodKind`、`LoginMethodStatus`、`AccountSlot` | 登录入口与多账号槽位 |
| `mod.rs` | — | 统一导出 |

## 关键类型的设计理由

### Track —— 为什么用 source + source_id

三家的歌曲主键互不兼容：

| 平台 | 主键 | 形态 |
|---|---|---|
| 网易云 | `id` | 纯数字，如 `186016` |
| 酷狗 | `hash` | 32 位十六进制串 |
| QQ | `songmid` | 字母数字混合，如 `003OUlho2HcRHC` |
| 本地 | 绝对路径 | 如 `/Users/me/Music/晴天.flac` |

无法合并成单一主键，只能保留「所属平台 + 该平台内的 id」这一对。
`Track::key()` 返回 `"netease:186016"` 形式的稳定标识，用于缓存与去重。
本地曲目使用 `PlatformId::Local`，`key()` 形如 `local:/Users/me/Music/晴天.flac`；
`PlatformId::all()` 不包含 `Local`，避免 adapter 注册表把本地文件当网络平台遍历。

### Quality —— 为什么只有五档

各平台的音质档位数量与命名都不同（网易云 8 档、酷狗 10 档、QQ 5 档），
统一成五档后，映射表放在各平台的 `load.rs` 里。

### Availability —— 换源的唯一判据

```rust
pub enum Availability {
    Playable,
    Preview { seconds: u32 },
    Unavailable { reason: String },
    NeedsAccount { hint: String },
}
```

对应三家的实际探测结果：

| 平台 | 探测方式 | 对应变体 |
|---|---|---|
| 网易云 | `/check/music` 返回 `success:false` | `Unavailable` |
| 网易云 | 取流返回试听区间 | `Preview` |
| 酷狗 | `privilege_lite` 标记不可播 | `Unavailable` |
| QQ | vkey 返回 `purl` 为空 | `NeedsAccount` |

### Lyric —— 为什么翻译与罗马音分开存

三家都返回 `tlyric` 与 `rlyric`，时间轴与主歌词对应但内容不同。
渲染时是「主行 + 副行」两层，拼在一起会丢结构。

逐字歌词用 `syllables` 承载，行级歌词时该字段为空。

### LoginMethod / AccountSlot —— 平台与登录方式解耦

`LoginMethod` 只描述入口：稳定 `id`、交互类型、展示名、状态与说明，不保存
密码、验证码、Cookie 或 token。`Available` 表示已有真实执行器；`Planned`
表示接口已预留但尚未接入，上层不得启动假流程。

`AccountSlot` 用 `platform + method_id + slot_id` 作为多账号逻辑隔离键。现有
单账号文件对应 `slot_id = "default"`；存储层尚未读写槽位，真正多账号需要等
`music-store` 凭据实现接入。

## 依赖

仅 `serde`。同目录内的文件之间通过 `super::` 引用。
