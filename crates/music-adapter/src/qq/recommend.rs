//! QQ音乐 —— 推荐。
//!
//! 真实实现见 `live/recommend.rs`：
//! - 每日推荐：`RecommendFeed/get_recommend_feed` + `CgiGetDiss`
//! - 私人 FM：`music.radioProxy.MbTrackRadioSvr/get_radio_track`
//! - 推荐歌单 / 首页推荐：`PlaylistSquare/GetRecommendFeed`
//!
//! 每日推荐与私人 FM 依赖登录态，未登录明确返回 `Unauthorized`。
