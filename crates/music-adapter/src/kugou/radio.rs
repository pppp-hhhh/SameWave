//! 酷狗 —— 电台与长音频。
//!
//! 本文件保留接口规划；实际实现见 `live/radio.rs`。
//!
//! 规划中的能力：
//! - FM 分类：fm_class
//! - FM 推荐：fm_recommend、personal_fm
//! - FM 歌曲：fm_songs
//! - 广播电台：pc_diantai
//! - 长音频：longaudio_album_detail、longaudio_album_audios、longaudio_daily_recommend
//!
//! 注意：酷狗把「电台」和「长音频（有声书/播客）」分成两套接口族。
