//! 网易云 —— MV 详情与播放。
//!
//! 真实执行在 `web/mv.rs`；这里保留端点与参数约定，便于和酷狗、QQ 的同名
//! 文件对照。网页版 MV 使用数字 id，详情参数名是 `id`。

/// MV 详情。
pub const ENDPOINT_MV_DETAIL: &str = "/api/v1/mv/detail";

/// MV 播放地址。
pub const ENDPOINT_MV_PLAY: &str = "/api/song/enhance/play/mv/url";

/// 默认请求 1080P。
pub const DEFAULT_MV_BR: u32 = 1080;

pub fn build_detail_params(mv_id: &str) -> Vec<(String, String)> {
    vec![("id".to_string(), mv_id.to_string())]
}

pub fn build_play_params(mv_id: &str, br: u32) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), mv_id.to_string()),
        ("r".to_string(), br.to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mv_detail_uses_id_not_mvid() {
        assert_eq!(
            build_detail_params("14590065"),
            vec![("id".to_string(), "14590065".into())]
        );
    }

    #[test]
    fn mv_play_uses_resolution_r() {
        assert_eq!(
            build_play_params("14590065", 720),
            vec![
                ("id".to_string(), "14590065".into()),
                ("r".to_string(), "720".into())
            ]
        );
    }
}
