//! QQ音乐 —— 歌词。
//!
//! LRC 歌词已由 `live/lyric.rs` 实现
//! （`PlayLyricInfo/GetPlayLyricInfo`，固定 `crypt=0`）。
//!
//! 未实现：
//! - **QRC 解密**：QQ 的逐字歌词是加密结构，需解密后解析
//!
//! 歌词检索（按歌词搜歌）已由 `live/search.rs` 实现：
//! `SearchCgiService + search_type=7`，返回 `LyricHit` 与命中片段。
//!
//! 解密后得到文本/JSON，再交给 utils/lyric_fmt 统一成 Lyric 结构。
//! 解密逻辑属于平台私有，留在本文件。
