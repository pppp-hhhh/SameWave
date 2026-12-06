//! 平台适配器的公共工具。
//!
//! 与具体平台无关的东西都放这里：
//! - text       : 关键词宽松匹配
//! - cache      : 播放直链 TTL 缓存（直链短时效，必须带过期）
//! - lyric_fmt  : 已解密的歌词文本 -> 结构体（LRC / YRC）
//! - http       : HTTP 请求封装
//! - cookie     : 浏览器 Cookie 导出解析
//! - sign       : 请求签名工具            [待实现]

pub mod cache;
pub mod cookie;
pub mod http;
pub mod lyric_fmt;
pub mod sign;
pub mod text;

pub use cache::UrlCache;
pub use cookie::{cookie_header, parse_cookie_export};
pub use http::{HttpClient, HttpError};
pub use lyric_fmt::{build_syllables, parse_lrc, parse_yric};
pub use text::{any_matches, loose_contains};
