//! 聚合调度 —— 与平台无关。
//!
//! 这一层把多个平台组合起来用，是 CLI 与将来 GUI 共用的业务层。
//!
//! 模块：
//! - aggregate : 并发搜索多平台并合并结果
//! - switch    : 换源调度（探测失败 -> 匹配同一首歌 -> 再探测）
//! - session   : 三套账号凭据的加载、过期检测与降级

pub mod aggregate;
pub mod migrate;
pub mod session;
pub mod switch;
