//! 配置管理。
//!
//! TODO 待实现：
//! - 配置文件位置：遵循各平台惯例
//!     - macOS  ~/Library/Application Support/<app>/config.json
//!     - Windows %APPDATA%\<app>\config.json
//!     - Linux   $XDG_CONFIG_HOME/<app>/config.json
//! - 结构：默认音质、首选平台顺序、主题、代理、缓存上限、日志级别
//! - 读写：缺失时生成默认配置，字段缺失时用默认值补齐（不整份覆盖）
//! - 版本迁移：config_version 字段 + 逐版迁移函数
//! - 并发安全：单实例写入，避免多进程互相覆盖
