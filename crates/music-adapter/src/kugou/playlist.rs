//! 酷狗 —— 歌单。
//!
//! 职责：歌单实体本身，不涉及账号收藏关系（那在 user.rs）。
//!
//! 本文件保留接口规划；实际实现见 `live/playlist.rs` 与
//! `live/playlist_write.rs`。
//!
//! 规划中的能力：
//! - 歌单详情：playlist/detail
//! - 歌单全量曲目：playlist/track/all、playlist_track_all_new
//! - 精选歌单：sheet_detail、sheet_hot、sheet_list
//! - 创建歌单：playlist_add
//! - 删除歌单：playlist_del
//! - 歌单增删歌曲：playlist_tracks_add、playlist_tracks_del
