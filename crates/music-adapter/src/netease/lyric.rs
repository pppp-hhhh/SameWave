//! 网易云 —— 歌词。
//!
//! - 普通歌词：`/lyric`，返回 LRC；
//! - 逐字歌词：`/lyric/new`，返回 yrc；
//! - 翻译与罗马音：同一响应里的 tlyric / romalrc。
//!
//! 网易云的逐字歌词是明文 YRC，解析交给 utils/lyric_fmt。

pub const ENDPOINT_LRC: &str = "/lyric";
pub const ENDPOINT_YRC: &str = "/lyric/new";

/// 构造歌词请求参数。`-1` 表示由平台自动决定返回哪一档。
pub fn build_params(song_id: &str) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), song_id.to_string()),
        ("lv".to_string(), "-1".to_string()),
        ("tv".to_string(), "-1".to_string()),
        ("rv".to_string(), "-1".to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_lyric_params_with_auto_levels() {
        assert_eq!(
            build_params("186016"),
            vec![
                ("id".to_string(), "186016".into()),
                ("lv".to_string(), "-1".into()),
                ("tv".to_string(), "-1".into()),
                ("rv".to_string(), "-1".into())
            ]
        );
    }
}
