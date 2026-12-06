//! 网易云 —— 推荐。
//!
//! 每日推荐与私人 FM 需要登录态；未登录时真实接口只返回通用推荐。
//! 当前只保留参数构造。

pub const ENDPOINT_DAILY_SONGS: &str = "/recommend/songs";
pub const ENDPOINT_DAILY_PLAYLISTS: &str = "/recommend/resource";
pub const ENDPOINT_PERSONAL_FM: &str = "/personal/fm";
pub const ENDPOINT_INTELLIGENCE: &str = "/playmode/intelligence/list";

pub fn build_daily_songs_params() -> Vec<(String, String)> {
    Vec::new()
}

pub fn build_daily_playlists_params() -> Vec<(String, String)> {
    Vec::new()
}

pub fn build_fm_params(limit: usize) -> Vec<(String, String)> {
    vec![("limit".to_string(), limit.to_string())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_fm_params() {
        assert_eq!(build_fm_params(5), vec![("limit".to_string(), "5".into())]);
    }
}
