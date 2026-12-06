//! 文本处理工具。
//!
//! 关键词匹配的归一化规则集中在这里，和 music-matcher 的换源匹配
//! 保持一致的思路：都做大小写与包含关系上的宽松处理，只是不做标点剔除
//! （搜索关键词需要保留原样交给平台）。

/// 宽松包含匹配：任一方向包含即算命中（忽略大小写）。
///
/// 之所以双向判断，是为了让「周杰伦」能搜到「周杰伦」，
/// 也能让「周杰伦 晴天」命中标题「晴天」。
pub fn loose_contains(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let h = haystack.to_lowercase();
    let n = needle.to_lowercase();
    h.contains(&n) || n.contains(&h)
}

/// 在多个候选文本里做宽松匹配。
pub fn any_matches<I, S>(haystack: I, needle: &str) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    haystack
        .into_iter()
        .any(|h| loose_contains(h.as_ref(), needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loose_contains_both_directions() {
        assert!(loose_contains("晴天", "晴天"));
        assert!(loose_contains("周杰伦 晴天 live", "晴天"));
        assert!(loose_contains("晴天", "周杰伦晴天"));
        assert!(!loose_contains("夜曲", "晴天"));
    }

    #[test]
    fn loose_contains_ignores_case() {
        assert!(loose_contains("Hello World", "hello"));
        assert!(loose_contains("HELLO", "hello"));
    }

    #[test]
    fn empty_needle_never_matches() {
        assert!(!loose_contains("晴天", ""));
    }

    #[test]
    fn any_matches_over_slice() {
        let artists = ["周杰伦", "费玉清"];
        assert!(any_matches(artists, "费玉清"));
        assert!(!any_matches(artists, "陈奕迅"));
    }
}
