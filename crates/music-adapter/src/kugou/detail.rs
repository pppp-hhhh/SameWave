//! 酷狗 —— 详情（歌曲 / 专辑 / 歌手）。
//!
//! 只负责单个实体的信息，歌单见 playlist.rs，账户见 user.rs。
//!
//! 本文件保留接口规划；实际实现见 `live/detail.rs`，由 `KugouLivePlatform` 调用。
//!
//! 规划中的能力：
//! - 歌曲详情：audio、album_audio
//! - 专辑详情：album_detail、album_songs
//! - 歌手详情：artist_detail、artist_songs
//!
//! 注意：酷狗的歌曲主键是 32 位 FileHash，不是数字 id；
//! 详情接口往往同时需要 hash 与 album_audio_id。
