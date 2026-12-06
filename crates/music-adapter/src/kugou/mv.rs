//! 酷狗 —— MV 详情与播放。
//!
//! 本文件保留接口规划；实际实现见 `live/mv.rs`。
//!
//! MV 搜索在 `live/search.rs` 走 `GET /api/v3/search/mv`，并映射
//! `MvID` / `MvName` 为 `MvItem`；详情与清晰度取流使用社区网关的
//! `/v1/video` 与 `/v2/interface/index`，缺签名材料时明确报配置错误。
