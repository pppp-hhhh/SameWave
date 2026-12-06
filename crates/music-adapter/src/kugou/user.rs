//! 酷狗 —— 账户信息。
//!
//! 职责：登录之后「我是谁、我有什么」，与 auth.rs（怎么登录）分开。
//!
//! 本文件保留接口规划；实际实现见 `live/user.rs`。
//!
//! 规划中的能力：
//! - 用户详情：user/detail
//! - 用户额外信息：user/extra
//! - **会员信息**：user_vip_detail（kugouvip.kugou.com/v1/get_union_vip）
//!   会员状态直接决定能否取 320k 以上音质
//! - 我的歌单：user/playlist
//! - 听歌记录：user_history、lastest_songs_listen
//! - 云盘：user_cloud、user_cloud_url
//! - 关注/粉丝：artist_follow、user_follow
