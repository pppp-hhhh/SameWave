//! QQ音乐 —— MV 详情与播放。
//!
//! 搜索仍由 `live/search.rs` 的 `item_mv` section 映射为 `MvItem`；
//! 详情与播放由 `live/mv.rs` 实现：详情走
//! `video.VideoDataServer/get_video_info_batch`，取流走
//! `gosrf.Stream.MvUrlProxy/GetMvUrls`。`live/mv.rs` 只对外暴露详情与
//! 短时效 mp4 直链，不持久化 URL。
