//! QQ音乐 —— 详情（歌曲 / 专辑 / 歌手）。
//!
//! 只负责单个实体的信息，歌单见 playlist.rs，账户见 user.rs。
//!
//! 歌曲详情已由 `live/detail.rs` 实现
//! （`music.pf_song_detail_svr/get_song_detail_yqq`），本文件保留后续规划：
//! - 专辑详情与专辑曲目
//! - 歌手详情、歌手热门歌曲、相似歌手
//!
//! 注意：QQ音乐的歌曲主键是 songmid（字母数字串），专辑是 albummid；
//! 专辑封面需用 albummid 拼图片 URL。
