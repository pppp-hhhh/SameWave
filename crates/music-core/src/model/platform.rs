//! 平台标识与音质档位。

use serde::{Deserialize, Serialize};
use std::fmt;

/// 平台标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlatformId {
    Netease,
    Kugou,
    QQ,
    Local,
}

impl PlatformId {
    /// 命令行与配置文件里使用的短名。
    pub fn as_str(self) -> &'static str {
        match self {
            PlatformId::Netease => "netease",
            PlatformId::Kugou => "kugou",
            PlatformId::QQ => "qq",
            PlatformId::Local => "local",
        }
    }

    /// 三个网络平台。本地音乐不是网络平台，不参与适配器遍历。
    pub fn all() -> [PlatformId; 3] {
        [PlatformId::Netease, PlatformId::Kugou, PlatformId::QQ]
    }

    /// 是否为本地文件来源。
    pub fn is_local(self) -> bool {
        matches!(self, PlatformId::Local)
    }

    /// 人类可读的展示名。
    pub fn display_name(self) -> &'static str {
        match self {
            PlatformId::Netease => "网易云音乐",
            PlatformId::Kugou => "酷狗音乐",
            PlatformId::QQ => "QQ音乐",
            PlatformId::Local => "本地音乐",
        }
    }
}

impl fmt::Display for PlatformId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for PlatformId {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "netease" | "163" | "wy" | "网易云" => Ok(PlatformId::Netease),
            "kugou" | "kg" | "酷狗" => Ok(PlatformId::Kugou),
            "qq" | "tx" | "qqmusic" | "qq音乐" => Ok(PlatformId::QQ),
            "local" | "file" | "本地" | "本地音乐" => Ok(PlatformId::Local),
            other => Err(format!("未知平台: {other}（可用: netease|kugou|qq|local）")),
        }
    }
}

/// 归一化音质档位。
///
/// 各平台内部编码不同，对外统一成这些档位；映射表放在各自的 adapter 里。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Quality {
    Low128,
    High320,
    Flac,
    Flac24Bit,
    HiRes,
    ViperAtmos,
    ViperClear,
    ViperTape,
    Dsd,
}

impl Quality {
    pub fn as_str(self) -> &'static str {
        match self {
            Quality::Low128 => "128k",
            Quality::High320 => "320k",
            Quality::Flac => "flac",
            Quality::Flac24Bit => "flac24bit",
            Quality::HiRes => "hires",
            Quality::ViperAtmos => "viper_atmos",
            Quality::ViperClear => "viper_clear",
            Quality::ViperTape => "viper_tape",
            Quality::Dsd => "dsd",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "128" | "128k" | "standard" | "low" => Some(Quality::Low128),
            "320" | "320k" | "high" | "higher" | "exhigh" => Some(Quality::High320),
            "flac" | "lossless" => Some(Quality::Flac),
            "flac24bit" | "24bit" => Some(Quality::Flac24Bit),
            "hires" | "hi-res" | "master" | "jymaster" => Some(Quality::HiRes),
            "viper_atmos" | "viperatmos" | "atmos" | "臻品音质" => Some(Quality::ViperAtmos),
            "viper_clear" | "viperclear" | "clear" | "臻品母带" => Some(Quality::ViperClear),
            "viper_tape" | "vipertape" | "tape" | "磁带" => Some(Quality::ViperTape),
            "dsd" | "super" | "sacd" => Some(Quality::Dsd),
            _ => None,
        }
    }

    pub fn all() -> [Quality; 9] {
        [
            Quality::Low128,
            Quality::High320,
            Quality::Flac,
            Quality::Flac24Bit,
            Quality::HiRes,
            Quality::ViperAtmos,
            Quality::ViperClear,
            Quality::ViperTape,
            Quality::Dsd,
        ]
    }
}

impl fmt::Display for Quality {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
