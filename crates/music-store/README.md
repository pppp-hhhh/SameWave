# music-store

本地状态层：配置、持久化、凭据。整个应用的**地基**。

状态：⚠️ 部分实现。`persist` 已提供 TUI 播放会话快照；`config` 与 `credential`
仍是骨架，只有模块划分与接口规划。公开 API 见 [docs/api/store.md](../../docs/api/store.md)。

## 为什么需要它

播放器启动要读配置；登录后要存凭据；播放要记历史；退出要存队列。
没有这一层，所有状态只能硬编码或散落在各 crate 里。

## 模块

| 文件 | 状态 | 职责 |
|---|---|---|
| `config.rs` | 🔲 骨架 | 配置文件读写、默认值补齐、`config_version` 迁移 |
| `persist.rs` | ✅ | TUI 播放会话快照：队列、当前曲目、进度、音量、循环、随机 |
| `credential.rs` | 🔲 骨架 | 三套账号凭据的安全存储 |

## 当前已实现：TUI 播放会话

默认路径：`~/.config/music-player/tui-session.json`。TUI 启动时读取并恢复为暂停态，
按 `Space` 时重新取流并 seek 到旧进度；运行中每 5 秒保存一次，退出时再保存。

```rust
pub use music_store::persist::{
    PlaybackSession, RepeatMode, clear, default_session_path, load_from, save_to,
};
```

会话字段：`version`、`queue`、`current`、`selected`、`position_secs`、`volume`、
`repeat`、`shuffle`。

- 只保存曲目元数据（`Track`）与播放位置；
- **不保存播放直链、Cookie 或账号凭据**；直链每次播放前重新获取；
- 临时文件 + rename 原子写入；
- Unix 下文件权限 `0600`，新建父目录 `0700`；
- 队列为空时清除旧会话。

## 配置文件的平台惯例路径

| 系统 | 路径 |
|---|---|
| macOS | `~/Library/Application Support/<app>/config.json` |
| Windows | `%APPDATA%\<app>\config.json` |
| Linux | `$XDG_CONFIG_HOME/<app>/config.json` |

## 凭据存储的三个原则

1. **一账号一条记录**，多账号隔离；
2. **只存必要字段**，不存整条原始 cookie 串；
3. **绝不进日志**、不进崩溃上报、不进埋点。

后端优先级：系统钥匙串 > 加密文件 > 明文（并明确告警）。

⚠️ 如果系统没有可用钥匙串，**必须显式告知用户**，不能静默降级为明文存储。

## 各平台需要持久化的字段

详见各平台 `auth.rs` 的文档注释：

| 平台 | 核心字段 | 特别注意 |
|---|---|---|
| 网易云 | `MUSIC_U`、`__csrf` | `__csrf` 参与 weapi 请求签名 |
| 酷狗 | `token`、`userid`、`dfid`、`mid`、`uuid` | **设备字段参与签名**，丢了会报签名错误 |
| 酷狗 | `vip_token`、`vip_type`、`t1` | 决定能否取高音质 |
| QQ | `uin`、`qqmusic_key`/`skey`、`guid` | `g_tk` 由 skey 计算，不是独立字段 |

## 持久化的数据表（规划）

| 表 | 内容 |
|---|---|
| `play_history` | 曲目、来源、播放时间、播放时长 |
| `favorites` | 收藏的曲目与时间 |
| `queue` | ✅ TUI 播放队列快照（JSON，重启恢复） |
| `search_history` | 搜索历史 |
| `settings_kv` | 通用键值 |

存储选型建议 SQLite（支持查询与增量更新），简化版可用 JSON。

## 依赖

`music-core`。
