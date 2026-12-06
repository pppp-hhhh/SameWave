//! 网易云 —— 搜索建议与热搜。
//!
//! 当前只保留端点和参数构造。

pub const ENDPOINT_SUGGEST: &str = "/search/suggest";
pub const ENDPOINT_SUGGEST_PC: &str = "/search/suggest/pc";
pub const ENDPOINT_SUGGEST_MOBILE: &str = "/search/suggest/mobile";
pub const ENDPOINT_HOT: &str = "/search/hot";
pub const ENDPOINT_HOT_DETAIL: &str = "/search/hot/detail";
pub const ENDPOINT_DEFAULT: &str = "/search/default";

/// 搜索建议参数。`type=mobile` 时官方返回结构更精简。
pub fn build_suggest_params(keyword: &str) -> Vec<(String, String)> {
    vec![
        ("keywords".to_string(), keyword.to_string()),
        ("type".to_string(), "mobile".to_string()),
    ]
}

/// PC 端建议。参数名是 `keyword`。
pub fn build_suggest_pc_params(keyword: &str) -> Vec<(String, String)> {
    vec![("keyword".to_string(), keyword.to_string())]
}

/// 移动端建议。参数名是 `keyword`，传 `keywords`/`s` 会返回 400。
pub fn build_suggest_mobile_params(keyword: &str) -> Vec<(String, String)> {
    vec![("keyword".to_string(), keyword.to_string())]
}

pub fn build_hot_params() -> Vec<(String, String)> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_suggest_params() {
        assert_eq!(
            build_suggest_params("晴天"),
            vec![
                ("keywords".to_string(), "晴天".into()),
                ("type".to_string(), "mobile".into())
            ]
        );
        assert_eq!(
            build_suggest_pc_params("海阔天空"),
            vec![("keyword".to_string(), "海阔天空".into())]
        );
        assert_eq!(
            build_suggest_mobile_params("如果呢"),
            vec![("keyword".to_string(), "如果呢".into())]
        );
    }
}
