# music-matcher

> 覆盖：跨平台换源的匹配打分、规范化与切换文案。
> 代码：`crates/music-matcher/`
>
> [← API 索引](../API.md) · 相关：[music-core](core.md) · [music-adapter](adapter.md)

---

```rust
pub const DURATION_TOLERANCE_SECS: u32 = 5;

pub struct MatchScore(pub u32);
impl MatchScore {
    pub const THRESHOLD: u32 = 40;
    pub fn is_accept(self) -> bool;
}

pub fn normalize(input: &str) -> String;
pub fn artist_tokens(raw: &str) -> Vec<String>;
pub fn compare(target: &Track, candidate: &Track) -> Option<MatchScore>;
pub fn best_match(target: &Track, candidates: &[Track]) -> Option<(Track, MatchScore)>;
pub fn search_query(target: &Track) -> String;
pub fn describe_switch(from: PlatformId, to: PlatformId, score: MatchScore) -> String;
```

| 函数 | 返回 | 说明 |
|---|---|---|
| `normalize` | `String` | 去空白与常见标点、转小写 |
| `artist_tokens` | `Vec<String>` | 按 `/ & 、 , ; \|` 拆分后排序去重 |
| `compare` | `Option<MatchScore>` | `None` 表示明确不是同一首 |
| `best_match` | `Option<(Track, MatchScore)>` | 跳过同平台候选 |
| `search_query` | `String` | 标题 + 主歌手 |

