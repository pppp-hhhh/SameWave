//! 电台与节目。
//!
//! 三家都有电台体系，但形态差异大：
//! - 网易云：电台 + 节目 + 主播，结构最完整
//! - 酷狗：FM + 长音频（longaudio_*）
//! - QQ：radio 频道

use super::{Artist, PlatformId};
use serde::{Deserialize, Serialize};

/// 电台。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Radio {
    pub source: PlatformId,
    pub radio_id: String,
    pub name: String,
    pub host: Option<String>,
    pub cover_url: Option<String>,
    pub program_count: Option<u32>,
    pub description: Option<String>,
}

/// 电台节目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RadioProgram {
    pub source: PlatformId,
    pub program_id: String,
    pub radio_id: String,
    pub title: String,
    pub duration_secs: u32,
    pub cover_url: Option<String>,
    /// 节目里的音乐（部分节目是纯语音，则为空）。
    pub main_track: Option<Artist>,
    pub time_ms: u64,
}
