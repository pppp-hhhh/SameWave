//! 曲目、可用性、播放直链。

use super::PlatformId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artist {
    pub name: String,
    /// 平台内歌手 id；缺失时上层不得用名字猜 id。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
}

impl Artist {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            artist_id: None,
        }
    }

    pub fn with_id(name: impl Into<String>, artist_id: Option<String>) -> Self {
        Self {
            name: name.into(),
            artist_id,
        }
    }
}

/// 词曲编信息。
///
/// 各家接口给的字段名与完整度不同：能拿到就填，拿不到保持空。
/// 这里只做展示与检索辅助，不参与换源匹配。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credits {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lyricists: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub composers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arrangers: Vec<String>,
}

impl Credits {
    pub fn is_empty(&self) -> bool {
        self.lyricists.is_empty() && self.composers.is_empty() && self.arrangers.is_empty()
    }

    /// 单行摘要，例如「作词 方文山 / 作曲 周杰伦」。
    pub fn summary(&self) -> Option<String> {
        let mut parts = Vec::new();
        if !self.lyricists.is_empty() {
            parts.push(format!("作词 {}", self.lyricists.join("/")));
        }
        if !self.composers.is_empty() {
            parts.push(format!("作曲 {}", self.composers.join("/")));
        }
        if !self.arrangers.is_empty() {
            parts.push(format!("编曲 {}", self.arrangers.join("/")));
        }
        (!parts.is_empty()).then(|| parts.join(" / "))
    }
}

/// 统一曲目模型。
///
/// source + source_id 是跨平台的唯一标识 —— 三家的 id 体系互不兼容，
/// 无法合并成单一主键，只能保留「所属平台 + 该平台内的 id」这一对。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    pub source: PlatformId,
    pub source_id: String,
    pub title: String,
    pub artists: Vec<Artist>,
    pub album: Option<String>,
    /// 平台内专辑 id；缺失时播放条不提供专辑跳转。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_id: Option<String>,
    /// 时长（秒）。换源匹配的核心依据之一，务必尽量填准。
    pub duration_secs: u32,
    pub cover_url: Option<String>,
    /// 词曲编信息，缺失时为空。
    #[serde(default, skip_serializing_if = "Credits::is_empty")]
    pub credits: Credits,
}

impl Track {
    pub fn artist_names(&self) -> String {
        self.artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join("/")
    }

    /// 稳定标识，用于缓存与去重。
    pub fn key(&self) -> String {
        format!("{}:{}", self.source, self.source_id)
    }
}

/// 版权/播放可用性 —— 换源调度的唯一判据。
///
/// 判断方式来自各平台的实际探测接口：
/// - 网易云：/check/music 返回 success:false + 暂无版权，或取流带试听片段
/// - 酷狗：privilege_lite 标记不可播，或 /v5/url 返回空
/// - QQ：vkey 返回的 purl 为空字符串
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Availability {
    Playable,
    Preview { seconds: u32 },
    Unavailable { reason: String },
    NeedsAccount { hint: String },
}

impl Availability {
    pub fn is_playable(&self) -> bool {
        matches!(self, Availability::Playable)
    }

    /// 试听也算「能放一点」，换源时可以降级接受，但要记一笔。
    pub fn is_at_least_preview(&self) -> bool {
        matches!(self, Availability::Playable | Availability::Preview { .. })
    }

    pub fn describe(&self) -> String {
        match self {
            Availability::Playable => "可播放".to_string(),
            Availability::Preview { seconds } => format!("仅试听 {seconds}s"),
            Availability::Unavailable { reason } => format!("不可用: {reason}"),
            Availability::NeedsAccount { hint } => format!("需账号: {hint}"),
        }
    }
}

/// 解析好的播放直链。
///
/// 这类 URL 全是短时效签名（QQ 的 vkey、网易云与酷狗的 CDN 地址），
/// 不可持久化，必须每次播放前重新取。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayUrl {
    pub url: String,
    pub quality: super::Quality,
    /// 剩余有效期（秒），未知则为 None。
    pub expires_in: Option<u64>,
    /// 请求所需的 Referer / UA 伪装，部分 CDN 会校验。
    pub referer: Option<String>,
    pub user_agent: Option<String>,
}
