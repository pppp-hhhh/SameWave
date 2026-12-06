# music-service

聚合调度。把多个平台组合起来用，是 CLI 与将来 GUI 共用的业务层。
> ⚠️ **本 crate 目前是骨架**：只有模块划分与接口规划，没有任何实现。
> 下面的内容描述的是**设计意图**，不是可用 API。
## 职责

| 模块 | 计划职责 |
|---|---|
| `aggregate.rs` | 并发搜索多平台并合并，单平台失败不影响整体 |
| `switch.rs` | 换源调度：探测失败 → 匹配同一首歌 → 再探测 |
| `migrate.rs` | 歌单迁移：把 A 平台歌单逐首匹配到 B 平台 |
| `session.rs` | 三套账号凭据的加载、过期检测、降级 |

## 与 music-cli 的关系

`music-cli/src/app.rs` 里已经实现了 `aggregate` 与 `switch` 的逻辑，但写在 CLI 内部，
GUI 将来无法复用。迁入本 crate 后：

```
music-cli  ──> music-service::aggregate
           ──> music-service::switch
                     └─> music-adapter
                     └─> music-matcher
```

CLI 与 GUI 共用同一套实现。

## 迁移时的注意事项

`aggregate`：

- 保持现有语义：按给定平台顺序并发，单平台失败返回错误但不丢弃其他结果；
- 迁入后 `music-cli` 的 `search_all` 应删除，改为调用本 crate。

`switch`：

- 现有逻辑在 `cmd_play` 里，包含 UI 打印（`render::note`），迁移时要**把输出与逻辑分离**；
- 返回值应包含换源过程记录，供 UI 决定怎么展示。

`migrate`：

- 是**写入操作**，必须支持 dry-run；
- 建议在目标平台新建歌单，而不是往已有歌单追加，便于回滚。

## 依赖

`music-core`、`music-adapter`、`music-matcher`。