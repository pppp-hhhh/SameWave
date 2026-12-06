//! 酷狗 —— 评论。
//!
//! 本文件保留接口规划；实际实现见 `live/comment.rs`。
//!
//! 规划中的能力：
//! - 歌曲评论：comment_music
//! - 专辑评论：comment_album
//! - 歌单评论：comment_playlist
//! - 评论楼层：comment_floor
//! - 评论数：comment_count
//! - 评论热词：comment_music_hotword
//!
//! 说明：评论是异步加载的，且需要分页；只读展示即可。
