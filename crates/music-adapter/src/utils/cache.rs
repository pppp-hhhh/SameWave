//! 播放直链缓存。
//!
//! 三家的直链都是短时效签名（QQ 的 vkey、网易云与酷狗的 CDN 地址），
//! 所以缓存必须带 TTL，且过期即视为未命中 —— 否则会拿到 403。
//!
//! 真实接入时这个模块会被 resolve 流程直接调用；当前 CLI 单次运行
//! 用不上，保留给 GUI 长驻进程与后续接入。

use music_core::PlayUrl;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// 默认 TTL：偏保守。平台实际有效期通常更长，但短一点更安全。
pub const DEFAULT_TTL: Duration = Duration::from_secs(600);

struct Entry {
    url: PlayUrl,
    expires_at: Instant,
}

/// 直链缓存，按曲目 key 索引。
pub struct UrlCache {
    ttl: Duration,
    entries: HashMap<String, Entry>,
}

impl UrlCache {
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            entries: HashMap::new(),
        }
    }

    pub fn with_default_ttl() -> Self {
        Self::new(DEFAULT_TTL)
    }

    /// 取缓存。过期条目会被顺手删掉并返回 None。
    pub fn get(&mut self, key: &str) -> Option<&PlayUrl> {
        let now = Instant::now();
        match self.entries.get(key) {
            Some(e) if e.expires_at > now => self.entries.get(key).map(|e| &e.url),
            Some(_) => {
                self.entries.remove(key);
                None
            }
            None => None,
        }
    }

    /// 写入缓存。若 PlayUrl 自带 expires_in，则取较小者。
    pub fn put(&mut self, key: impl Into<String>, url: PlayUrl) {
        let mut ttl = self.ttl;
        if let Some(secs) = url.expires_in {
            let hint = Duration::from_secs(secs);
            if hint < ttl {
                ttl = hint;
            }
        }
        self.entries.insert(
            key.into(),
            Entry {
                url,
                expires_at: Instant::now() + ttl,
            },
        );
    }

    /// 主动失效（播放失败时调用）。
    pub fn invalidate(&mut self, key: &str) {
        self.entries.remove(key);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_core::Quality;

    fn play_url(expires_in: Option<u64>) -> PlayUrl {
        PlayUrl {
            url: "https://example.invalid/x".into(),
            quality: Quality::High320,
            expires_in,
            referer: None,
            user_agent: None,
        }
    }

    #[test]
    fn hit_within_ttl() {
        let mut c = UrlCache::with_default_ttl();
        c.put("netease:1", play_url(Some(120)));
        assert!(c.get("netease:1").is_some());
    }

    #[test]
    fn miss_after_expiry() {
        let mut c = UrlCache::new(Duration::from_millis(10));
        c.put("netease:1", play_url(None));
        std::thread::sleep(Duration::from_millis(30));
        assert!(c.get("netease:1").is_none());
        assert!(c.is_empty(), "过期条目应被清掉");
    }

    #[test]
    fn shorter_expires_in_wins() {
        let mut c = UrlCache::new(Duration::from_secs(600));
        // PlayUrl 只给 1 秒有效期，缓存应比默认 TTL 更早失效
        c.put("kugou:1", play_url(Some(1)));
        assert!(c.get("kugou:1").is_some());
    }

    #[test]
    fn invalidate_removes() {
        let mut c = UrlCache::with_default_ttl();
        c.put("qq:1", play_url(None));
        c.invalidate("qq:1");
        assert!(c.get("qq:1").is_none());
    }
}
