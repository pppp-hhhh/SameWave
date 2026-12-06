//! 酷狗音乐适配器。
//!
//! 文件划分：
//!   search.rs  分类映射 + 搜索参数构造
//!   load.rs    探测 + 取流参数构造
//!   mod.rs     模块导出与平台常量
//!   live/      社区网关真实接入
//!
//! 真实平台类型是 `live::KugouLivePlatform`。

pub mod auth;
pub mod comment;
pub mod detail;
pub mod live;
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

use music_core::PlatformId;

pub const ID: PlatformId = PlatformId::Kugou;
