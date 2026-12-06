//! 聚合调度 —— 与平台无关。
//!
//! 这一层把多个平台组合起来用，是 CLI 与将来 GUI 共用的业务层。
//!
//! 模块：
//! - aggregate : 并发搜索多平台并合并结果
//! - matcher   : 跨平台同一首歌的归一化与打分
//! - switch    : 换源调度（探测失败 -> 匹配同一首歌 -> 再探测）
//! - migrate   : 歌单迁移（读取源歌单 -> 匹配目标平台 -> 新建目标歌单）
//! - session   : 三套账号登录态的并发巡检与降级提示

pub mod aggregate;
pub mod matcher;
pub mod migrate;
pub mod session;
pub mod switch;
