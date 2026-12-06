//! QQ音乐 —— 账户信息。
//!
//! 职责：登录之后「我是谁、我有什么」，与 auth.rs（怎么登录）分开。
//!
//! 只读实现见 `live/user.rs`：
//! - 昵称与头像：`music.UserInfo.userInfoServer/GetLoginUserInfo`；
//! - VIP：`VipLogin.VipLoginInter/vip_login_base`；
//! - 歌单数与“我喜欢”数量：`GetPlaylistByUin`；
//! - 关注歌手数：`music.concern.RelationList/GetFollowSingerList`。
//!
//! 收藏的专辑/MV 尚未接入；写操作同样不在本阶段范围内。
//
//! 注意：QQ 音乐的账户接口大多依赖 cookie 中的 uin 与 skey，
//! 匿名状态下只能拿到公开信息。
