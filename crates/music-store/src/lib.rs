//! 本地状态层：配置、持久化、凭据。
//!
//! 这是整个应用的地基 —— 播放历史、收藏、队列、搜索历史、
//! 账号凭据都要落在这里，否则所有状态都无处安放。
//!
//! 模块：
//! - config     : 配置文件读写、默认值、版本迁移
//! - persist    : TUI 播放会话快照（队列 / 当前曲目 / 进度 / 播放设置）
//! - credential : 账号凭据的安全存储（系统钥匙串优先）
//!
//! 当前只有 `persist` 可用；`config` / `credential` 仍是骨架。

pub mod config;
pub mod credential;
pub mod persist;
