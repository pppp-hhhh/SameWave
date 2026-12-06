//! QQ音乐 —— MV 详情与播放。
//!
//! TODO 待实现：MV 搜索已在 `live/search.rs` 的 `item_mv` section 映射为
//! `MvItem`；详情候选是官方 OpenAPI 的命令字
//! `fcg_music_custom_get_mv_info.fcg`，当前社区 Web 的对应 module/method
//! 与清晰度列表尚未核实。
//!
//! 播放直链必须重新实测社区 vkey/CDN 参数；在确认前
//! `Platform::mv_detail` / `Platform::mv_play_url` 保持默认 `NotImplemented`，
//! 不伪造详情或直链。
