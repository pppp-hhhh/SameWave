# music-matcher

跨平台「同一首歌」匹配。换源功能的核心。

状态：✅ 完整实现，含 7 个单元测试。

## 职责

给定一条 `Track` 和一批候选 `Track`，判断哪一条是「同一首歌」。

国内平台普遍不暴露 ISRC，所以走模糊匹配：标题 + 歌手 + 时长。

## 对外接口

| 项 | 说明 |
|---|---|
| `DURATION_TOLERANCE_SECS` | 时长容差，常量 5 秒 |
| `MatchScore` | 匹配得分，`THRESHOLD = 40` |
| `normalize(&str) -> String` | 归一化：去空格标点、转小写 |
| `artist_tokens(&str) -> Vec<String>` | 歌手串拆分后排序去重 |
| `compare(&Track, &Track) -> Option<MatchScore>` | 比较两首歌；`None` 表示明确不是 |
| `best_match(&Track, &[Track]) -> Option<(Track, MatchScore)>` | 在候选中找最佳跨平台匹配 |
| `search_query(&Track) -> String` | 构造换源用的搜索词（标题 + 主歌手） |
| `describe_switch(from, to, score) -> String` | 生成换源提示文案 |

## 打分规则

| 维度 | 分值 | 说明 |
|---|---|---|
| 标题完全相同 | +50 | |
| 标题包含 | +25 | 双向判断 |
| 歌手完全相同 | +35 | 拆分排序后比较 |
| 歌手有交集 | +20 | |
| 专辑相同 | +15 | |
| 时长接近 | +0~10 | 每差 1 秒扣 2 分 |

两道**硬门槛**（不满足直接返回 `None`）：

1. 时长差 **> 5 秒** —— 挡翻唱、现场版、不同编曲；
2. 标题不沾边 或 歌手完全不重叠。

## 关键设计

**歌手顺序不影响匹配**：`artist_tokens` 把歌手串按 `/ & 、 , ; |` 等分隔符拆开后排序，
所以「周杰伦/费玉清」与「费玉清、周杰伦」会被视为同一组。

**`best_match` 会跳过同平台候选**，因为换源的语义是「去其他平台找」。

## 依赖

`music-core`（消费 `Track`）。

## 使用示例

```rust
use music_matcher::{best_match, compare};

// 单条比较
if let Some(score) = compare(&target, &candidate) {
    if score.is_accept() {
        println!("匹配成功，得分 {}", score.0);
    }
}

// 从候选中挑最佳
if let Some((track, score)) = best_match(&target, &candidates) {
    println!("换源到 {}（得分 {}）", track.source, score.0);
}
```

## 测试覆盖

- 归一化（标点、大小写、书名号）
- 歌手顺序无关
- 同歌跨平台匹配成功
- 时长差 11 秒被拒
- 歌手不重叠被拒
- `best_match` 跳过同平台
- 音质档位排序