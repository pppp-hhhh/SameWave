//! QQ音乐 —— 评论。
//!
//! 歌曲评论实现见 `live/comment.rs`：
//! - 读取：`music.globalComment.CommentRead` 的热门/最新评论；
//! - 写操作：旧版 H5 `fcg_global_comment_h5.fcg` 发表/删除，
//!   `fcg_global_comment_praise_h5.fcg` 点赞/取消赞；
//! - 楼层回复不在本项目范围。
//!
//! 注意：QQ 音乐的评论接口对 topid 的类型敏感，
//! 传 songmid 会返回空结果 —— 这是常见坑。
