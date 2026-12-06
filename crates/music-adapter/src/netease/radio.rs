//! 网易云 —— 电台与节目。
//!
//! 网易云的电台体系最完整（电台 + 节目 + 主播），这里按统一模型投影。
//! 当前只保留端点与参数构造。

pub const ENDPOINT_RECOMMEND: &str = "/dj/recommend";
pub const ENDPOINT_CATELIST: &str = "/dj/catelist";
pub const ENDPOINT_CATEGORY_LIST: &str = "/dj/category/list";
/// 分类推荐。参数是 `type`，不是 `cateId`；
/// 不存在 `/dj/category/recommend` 这个路由。
pub const ENDPOINT_CATEGORY_RECOMMEND: &str = "/dj/recommend/type";
pub const ENDPOINT_RADIO_HOT: &str = "/dj/radio/hot";
pub const ENDPOINT_DETAIL: &str = "/dj/detail";
pub const ENDPOINT_PROGRAM: &str = "/dj/program";
pub const ENDPOINT_SUBLIST: &str = "/dj/sublist";
pub const ENDPOINT_PROGRAM_DETAIL: &str = "/dj/program/detail";
pub const ENDPOINT_PROGRAM_TOPLIST: &str = "/dj/program/toplist";

pub fn build_detail_params(radio_id: &str) -> Vec<(String, String)> {
    vec![("rid".to_string(), radio_id.to_string())]
}

pub fn build_program_params(radio_id: &str, limit: usize, offset: usize) -> Vec<(String, String)> {
    vec![
        ("rid".to_string(), radio_id.to_string()),
        ("limit".to_string(), limit.to_string()),
        ("offset".to_string(), offset.to_string()),
    ]
}

pub fn build_category_recommend_params(category_id: &str, limit: usize) -> Vec<(String, String)> {
    vec![
        ("type".to_string(), category_id.to_string()),
        ("limit".to_string(), limit.to_string()),
    ]
}

pub fn build_program_toplist_params(limit: usize, offset: usize) -> Vec<(String, String)> {
    vec![
        ("limit".to_string(), limit.to_string()),
        ("offset".to_string(), offset.to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_program_params() {
        assert_eq!(ENDPOINT_CATEGORY_RECOMMEND, "/dj/recommend/type");
        assert_eq!(
            build_program_params("426", 20, 0),
            vec![
                ("rid".to_string(), "426".into()),
                ("limit".to_string(), "20".into()),
                ("offset".to_string(), "0".into())
            ]
        );
        assert_eq!(
            build_category_recommend_params("2001", 10),
            vec![
                ("type".to_string(), "2001".into()),
                ("limit".to_string(), "10".into())
            ]
        );
    }
}
