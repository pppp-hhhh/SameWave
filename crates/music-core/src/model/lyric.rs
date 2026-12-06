//! 歌词（行级与逐字）。
//!
//! 三家给的粒度不同：
//! - LRC：整行时间戳（三家通用基线）
//! - 网易云 YRC：逐字，明文
//! - 酷狗 KRC：逐字，二进制加密
//! - QQ QRC：逐字，加密 JSON
//!
//! 解密在各自平台的 lyric.rs，解析在 adapter/utils/lyric_fmt，
//! 解析结果统一成这里的 Lyric 结构，上层不再关心来源。

use serde::{Deserialize, Serialize};

/// 歌词粒度。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LyricKind {
    /// 行级：每行一个时间点，无逐字信息。
    Line,
    /// 逐字：行内每个字带起止时间，可做卡拉OK 高亮。
    Syllable,
}

/// 逐字单元。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Syllable {
    /// 相对本行起始的偏移（毫秒）。
    pub offset_ms: u64,
    pub duration_ms: u32,
    pub text: String,
}

/// 一行歌词。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricLine {
    /// 起始时间（毫秒）。
    pub time_ms: u64,
    /// 本行持续时长；行级歌词可能为 None。
    pub duration_ms: Option<u32>,
    pub text: String,
    /// 逐字信息；行级歌词为空。
    pub syllables: Vec<Syllable>,
}

/// 完整歌词。
///
/// 翻译与罗马音是独立轨道，时间轴与主歌词对应但内容不同，
/// 渲染时是「主行 + 副行」两层，不能拼在一起。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lyric {
    pub kind: LyricKind,
    pub lines: Vec<LyricLine>,
    /// 翻译歌词。
    pub translated: Vec<LyricLine>,
    /// 罗马音。
    pub romanized: Vec<LyricLine>,
}

impl Lyric {
    pub fn empty() -> Self {
        Self {
            kind: LyricKind::Line,
            lines: Vec::new(),
            translated: Vec::new(),
            romanized: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}
