//! 网易云 —— 账户信息。
//!
//! 职责：登录之后「我是谁、我有什么」，与 auth.rs（怎么登录）分开。
//! 当前只保留参数构造。

pub const ENDPOINT_ACCOUNT: &str = "/user/account";
pub const ENDPOINT_DETAIL: &str = "/user/detail";
pub const ENDPOINT_SUBCOUNT: &str = "/user/subcount";
pub const ENDPOINT_LEVEL: &str = "/user/level";
pub const ENDPOINT_PLAYLIST: &str = "/user/playlist";
pub const ENDPOINT_LIKELIST: &str = "/likelist";
pub const ENDPOINT_LIKE: &str = "/like";
pub const ENDPOINT_RECORD: &str = "/user/record";
pub const ENDPOINT_ARTIST_SUBLIST: &str = "/artist/sublist";

/// 听歌记录时间范围。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordType {
    Week,
    All,
}

impl RecordType {
    pub fn as_param(self) -> &'static str {
        match self {
            RecordType::Week => "1",
            RecordType::All => "0",
        }
    }
}

pub fn build_account_params() -> Vec<(String, String)> {
    Vec::new()
}

pub fn build_detail_params(uid: &str) -> Vec<(String, String)> {
    vec![("uid".to_string(), uid.to_string())]
}

pub fn build_subcount_params() -> Vec<(String, String)> {
    Vec::new()
}

pub fn build_level_params() -> Vec<(String, String)> {
    Vec::new()
}

pub fn build_playlist_params(uid: &str, limit: usize, offset: usize) -> Vec<(String, String)> {
    vec![
        ("uid".to_string(), uid.to_string()),
        ("limit".to_string(), limit.to_string()),
        ("offset".to_string(), offset.to_string()),
    ]
}

pub fn build_likelist_params(uid: &str) -> Vec<(String, String)> {
    vec![("uid".to_string(), uid.to_string())]
}

pub fn build_like_params(track_id: &str, like: bool) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), track_id.to_string()),
        (
            "like".to_string(),
            if like { "true" } else { "false" }.to_string(),
        ),
    ]
}

pub fn build_record_params(uid: &str, record_type: RecordType) -> Vec<(String, String)> {
    vec![
        ("uid".to_string(), uid.to_string()),
        ("type".to_string(), record_type.as_param().to_string()),
    ]
}

pub fn build_artist_sublist_params(limit: usize, offset: usize) -> Vec<(String, String)> {
    vec![
        ("limit".to_string(), limit.to_string()),
        ("offset".to_string(), offset.to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_record_and_like_params() {
        assert_eq!(
            build_record_params("10001", RecordType::Week),
            vec![
                ("uid".to_string(), "10001".into()),
                ("type".to_string(), "1".into())
            ]
        );
        assert_eq!(
            build_like_params("186016", true),
            vec![
                ("id".to_string(), "186016".into()),
                ("like".to_string(), "true".into())
            ]
        );
    }
}
