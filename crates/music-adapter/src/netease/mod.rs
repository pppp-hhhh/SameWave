//! 网易云音乐适配器。
//!
//! 文件划分：
//!   search.rs  分类映射 + 搜索参数构造（官方 type 参数）
//!   load.rs    探测 + 取流参数构造（官方 level 参数）
//!   detail.rs / playlist.rs / user.rs / auth.rs / lyric.rs
//!   recommend.rs / comment.rs / rank.rs / suggest.rs / radio.rs
//!              详情、歌单、账户、登录、歌词、推荐、评论、榜单、建议、电台
//!   mod.rs     模块导出与平台常量
//!   web/       网页版真实接入（默认，Cookie 会话）
//!
//! 只走网页版真实接入；网页版与社区封装路由的差异见 `docs/NETEASE_RESEARCH.md`。

pub mod auth;
pub mod comment;
pub mod detail;
pub mod load;
pub mod lyric;
pub mod mv;
pub mod playlist;
pub mod radio;
pub mod rank;
pub mod recommend;
pub mod search;
pub mod suggest;
pub mod user;
pub mod web;

use music_core::PlatformId;

pub const ID: PlatformId = PlatformId::Netease;
