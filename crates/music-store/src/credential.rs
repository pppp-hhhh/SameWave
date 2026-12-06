//! 账号凭据的安全存储。
//!
//! 这是本层最敏感的部分，原则：
//! - 一账号一条记录，多账号隔离
//! - 只存必要字段，不存整条原始 cookie 串
//! - 绝不进日志、不进崩溃上报、不进埋点
//!
//! TODO 待实现：
//! - 后端优先级：系统钥匙串 > 加密文件 > 明文（并明确告警）
//!     - macOS   Keychain
//!     - Windows DPAPI
//!     - Linux   Secret Service / KWallet
//! - 各平台需要的字段见 adapter 各平台目录下的 auth.rs
//!     - 网易云：MUSIC_U、__csrf、NMTID
//!     - 酷狗：token、userid、dfid、mid、uuid、vip_token、vip_type、t1
//!     - QQ：uin、qqmusic_key/skey、guid
//! - 可用性检测：如果系统没有可用钥匙串，必须显式告知用户，不能静默降级为明文
//! - 过期标记：凭据失效时只标记，不自动删除（避免误清）
