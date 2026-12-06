//! 网易云 —— 评论。
//!
//! 评论属用户生成内容，播放器只做只读展示，不做批量抓取或对外提供。
//! 当前只构造参数。

/// 评论目标类型。不同端点只接受对应类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentTarget {
    Music,
    Mv,
    Playlist,
    Album,
    Program,
    Video,
}

impl CommentTarget {
    /// 列表端点。
    pub fn endpoint(self) -> &'static str {
        match self {
            CommentTarget::Music => "/comment/music",
            CommentTarget::Mv => "/comment/mv",
            CommentTarget::Playlist => "/comment/playlist",
            CommentTarget::Album => "/comment/album",
            CommentTarget::Program => "/comment/dj",
            CommentTarget::Video => "/comment/video",
        }
    }

    /// `/comment/hot` 与 `/comment` 使用的 type 参数。
    ///
    /// 社区口径：0 歌曲 / 1 MV / 2 歌单 / 3 专辑 / 4 电台节目 /
    /// 5 视频 / 6 动态 / 7 电台。当前枚举只覆盖有独立列表端点的前六类。
    pub fn hot_type(self) -> &'static str {
        match self {
            CommentTarget::Music => "0",
            CommentTarget::Mv => "1",
            CommentTarget::Playlist => "2",
            CommentTarget::Album => "3",
            CommentTarget::Program => "4",
            CommentTarget::Video => "5",
        }
    }
}

pub const ENDPOINT_HOT: &str = "/comment/hot";
pub const ENDPOINT_POST: &str = "/comment";
pub const ENDPOINT_LIKE: &str = "/comment/like";

pub fn build_params(
    _target: CommentTarget,
    target_id: &str,
    limit: usize,
    offset: usize,
) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), target_id.to_string()),
        ("limit".to_string(), limit.to_string()),
        ("offset".to_string(), offset.to_string()),
    ]
}

pub fn build_hot_params(
    target: CommentTarget,
    target_id: &str,
    limit: usize,
) -> Vec<(String, String)> {
    vec![
        ("type".to_string(), target.hot_type().to_string()),
        ("id".to_string(), target_id.to_string()),
        ("limit".to_string(), limit.to_string()),
    ]
}

pub fn build_post_params(
    target: CommentTarget,
    target_id: &str,
    content: &str,
) -> Vec<(String, String)> {
    vec![
        ("t".to_string(), "1".to_string()),
        ("type".to_string(), target.hot_type().to_string()),
        ("id".to_string(), target_id.to_string()),
        ("content".to_string(), content.to_string()),
    ]
}

pub fn build_delete_params(
    target: CommentTarget,
    target_id: &str,
    comment_id: &str,
) -> Vec<(String, String)> {
    vec![
        ("t".to_string(), "0".to_string()),
        ("type".to_string(), target.hot_type().to_string()),
        ("id".to_string(), target_id.to_string()),
        ("commentId".to_string(), comment_id.to_string()),
    ]
}

pub fn build_like_params(
    target: CommentTarget,
    target_id: &str,
    comment_id: &str,
    like: bool,
) -> Vec<(String, String)> {
    vec![
        ("type".to_string(), target.hot_type().to_string()),
        ("id".to_string(), target_id.to_string()),
        ("cid".to_string(), comment_id.to_string()),
        ("t".to_string(), if like { "1" } else { "0" }.to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_comment_params() {
        assert_eq!(
            build_hot_params(CommentTarget::Playlist, "3778678", 20),
            vec![
                ("type".to_string(), "2".into()),
                ("id".to_string(), "3778678".into()),
                ("limit".to_string(), "20".into())
            ]
        );
        assert_eq!(
            build_post_params(CommentTarget::Music, "186016", "好听"),
            vec![
                ("t".to_string(), "1".into()),
                ("type".to_string(), "0".into()),
                ("id".to_string(), "186016".into()),
                ("content".to_string(), "好听".into())
            ]
        );
        assert_eq!(
            build_delete_params(CommentTarget::Album, "18875", "9001"),
            vec![
                ("t".to_string(), "0".into()),
                ("type".to_string(), "3".into()),
                ("id".to_string(), "18875".into()),
                ("commentId".to_string(), "9001".into())
            ]
        );
        assert_eq!(
            build_like_params(CommentTarget::Program, "794062371", "9001", true),
            vec![
                ("type".to_string(), "4".into()),
                ("id".to_string(), "794062371".into()),
                ("cid".to_string(), "9001".into()),
                ("t".to_string(), "1".into())
            ]
        );
    }

    #[test]
    fn comment_type_matches_community_resource_table() {
        assert_eq!(CommentTarget::Music.hot_type(), "0");
        assert_eq!(CommentTarget::Mv.hot_type(), "1");
        assert_eq!(CommentTarget::Playlist.hot_type(), "2");
        assert_eq!(CommentTarget::Album.hot_type(), "3");
        assert_eq!(CommentTarget::Program.hot_type(), "4");
        assert_eq!(CommentTarget::Video.hot_type(), "5");
    }
}
