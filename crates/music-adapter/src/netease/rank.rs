//! 网易云 —— 排行榜。
//!
//! 当前只保留端点与参数构造。

pub const ENDPOINT_LIST: &str = "/toplist";
/// 排行榜详情。排行榜也是歌单，统一走歌单详情；
/// `/top/list` 已废弃，不要再用。
pub const ENDPOINT_DETAIL: &str = "/playlist/detail";
pub const ENDPOINT_ARTIST: &str = "/toplist/artist";

pub fn build_detail_params(board_id: &str) -> Vec<(String, String)> {
    vec![("id".to_string(), board_id.to_string())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_detail_params() {
        assert_eq!(ENDPOINT_DETAIL, "/playlist/detail", "榜单也是歌单");
        assert_eq!(
            build_detail_params("3779629"),
            vec![("id".to_string(), "3779629".into())]
        );
    }
}
