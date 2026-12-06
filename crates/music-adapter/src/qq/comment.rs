//! QQ音乐 —— 评论。
//!
//! 歌曲评论只读实现见 `live/comment.rs`
//! （`music.globalComment.CommentRead` 的热门/最新评论）。
//! 本文件保留后续规划：
//! - 楼层回复、评论写操作（不在本项目范围）
//!
//! 注意：QQ 音乐的评论接口对 topid 的类型敏感，
//! 传 songmid 会返回空结果 —— 这是常见坑。
