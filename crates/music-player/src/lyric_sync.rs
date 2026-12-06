//! 歌词时间轴同步。
//!
//! 输入是 `music-core` 的统一 `Lyric`，不解析任何平台私有格式。
//! 定位使用二分查找；偏移只作用于运行时，不写回歌词。

use music_core::{Lyric, LyricLine};
use std::time::Duration;

/// 歌词时间轴游标。
#[derive(Debug, Clone)]
pub struct LyricCursor {
    lyric: Lyric,
    offset_ms: i64,
}

impl LyricCursor {
    pub fn new(lyric: Lyric) -> Self {
        Self {
            lyric,
            offset_ms: 0,
        }
    }

    pub fn lyric(&self) -> &Lyric {
        &self.lyric
    }

    pub fn is_empty(&self) -> bool {
        self.lyric.lines.is_empty()
    }

    pub fn offset_ms(&self) -> i64 {
        self.offset_ms
    }

    /// 手动校正，正数表示歌词提前显示。
    pub fn set_offset_ms(&mut self, offset_ms: i64) {
        self.offset_ms = offset_ms;
    }

    pub fn nudge_offset_ms(&mut self, delta_ms: i64) {
        self.offset_ms += delta_ms;
    }

    fn effective_ms(&self, elapsed: Duration) -> i64 {
        (elapsed.as_millis() as i64 + self.offset_ms).max(0)
    }

    /// 当前行下标。每行显示到下一行开始，最后一行一直保持到曲终。
    pub fn line_index_at(&self, elapsed: Duration) -> Option<usize> {
        index_at(&self.lyric.lines, self.effective_ms(elapsed))
    }

    pub fn line_at(&self, elapsed: Duration) -> Option<&LyricLine> {
        self.line_index_at(elapsed)
            .and_then(|index| self.lyric.lines.get(index))
    }

    pub fn translated_at(&self, elapsed: Duration) -> Option<&LyricLine> {
        self.line_index_at(elapsed)
            .and_then(|index| self.lyric.translated.get(index))
    }

    pub fn romanized_at(&self, elapsed: Duration) -> Option<&LyricLine> {
        self.line_index_at(elapsed)
            .and_then(|index| self.lyric.romanized.get(index))
    }

    /// 当前行进度（0.0 ~ 1.0）。没有下一行也没有时长时返回 0。
    pub fn line_progress(&self, elapsed: Duration) -> f32 {
        let Some(index) = self.line_index_at(elapsed) else {
            return 0.0;
        };
        let Some(line) = self.lyric.lines.get(index) else {
            return 0.0;
        };
        let effective = self.effective_ms(elapsed);
        let start = line.time_ms as i64;
        let end = self
            .lyric
            .lines
            .get(index + 1)
            .map(|next| next.time_ms as i64)
            .or_else(|| line.duration_ms.map(|duration| start + duration as i64));
        let Some(end) = end.filter(|end| *end > start) else {
            return 0.0;
        };
        ((effective - start) as f32 / (end - start) as f32).clamp(0.0, 1.0)
    }

    /// 当前行已唱到的逐字单元数量；行级歌词返回 0。
    pub fn visible_syllables(&self, elapsed: Duration) -> usize {
        let Some(index) = self.line_index_at(elapsed) else {
            return 0;
        };
        let Some(line) = self.lyric.lines.get(index) else {
            return 0;
        };
        let relative = (self.effective_ms(elapsed) - line.time_ms as i64).max(0) as u64;
        line.syllables
            .iter()
            .filter(|syllable| syllable.offset_ms <= relative)
            .count()
    }
}

fn index_at(lines: &[LyricLine], effective_ms: i64) -> Option<usize> {
    if lines.is_empty() {
        return None;
    }
    let index = lines.partition_point(|line| line.time_ms as i64 <= effective_ms);
    if index == 0 {
        return None;
    }
    Some(index - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_core::{LyricKind, Syllable};
    use std::time::Duration;

    fn line(ms: u64, text: &str) -> LyricLine {
        LyricLine {
            time_ms: ms,
            duration_ms: None,
            text: text.to_string(),
            syllables: Vec::new(),
        }
    }

    fn lyric() -> Lyric {
        Lyric {
            kind: LyricKind::Line,
            lines: vec![
                line(1_000, "第一行"),
                line(5_000, "第二行"),
                line(9_000, "第三行"),
            ],
            translated: vec![line(1_000, "one"), line(5_000, "two")],
            romanized: Vec::new(),
        }
    }

    #[test]
    fn locates_line_by_binary_search() {
        let cursor = LyricCursor::new(lyric());
        assert!(cursor.line_at(Duration::from_millis(999)).is_none());
        assert_eq!(
            cursor
                .line_at(Duration::from_millis(1_000))
                .map(|l| l.text.as_str()),
            Some("第一行")
        );
        assert_eq!(
            cursor
                .line_at(Duration::from_millis(8_999))
                .map(|l| l.text.as_str()),
            Some("第二行")
        );
        assert_eq!(
            cursor
                .line_at(Duration::from_millis(90_000))
                .map(|l| l.text.as_str()),
            Some("第三行")
        );
    }

    #[test]
    fn offset_moves_the_timeline() {
        let mut cursor = LyricCursor::new(lyric());
        cursor.set_offset_ms(-3_000);
        assert_eq!(
            cursor
                .line_at(Duration::from_millis(7_000))
                .map(|l| l.text.as_str()),
            Some("第一行")
        );
        cursor.nudge_offset_ms(1_500);
        assert_eq!(
            cursor
                .line_at(Duration::from_millis(7_000))
                .map(|l| l.text.as_str()),
            Some("第二行")
        );
    }

    #[test]
    fn computes_line_and_syllable_progress() {
        let mut second = line(1_000, "逐字");
        second.duration_ms = Some(2_000);
        second.syllables = vec![
            Syllable {
                offset_ms: 0,
                duration_ms: 1_000,
                text: "逐".into(),
            },
            Syllable {
                offset_ms: 1_000,
                duration_ms: 1_000,
                text: "字".into(),
            },
        ];
        let lyric = Lyric {
            kind: LyricKind::Syllable,
            lines: vec![line(0, "开头"), second],
            translated: Vec::new(),
            romanized: Vec::new(),
        };
        let cursor = LyricCursor::new(lyric);
        assert_eq!(cursor.visible_syllables(Duration::from_millis(1_400)), 1);
        assert_eq!(cursor.visible_syllables(Duration::from_millis(2_100)), 2);
        let progress = cursor.line_progress(Duration::from_millis(2_000));
        assert!((progress - 0.5).abs() < 0.001);
    }

    #[test]
    fn empty_lyric_is_safe() {
        let cursor = LyricCursor::new(Lyric::empty());
        assert!(cursor.is_empty());
        assert!(cursor.line_at(Duration::from_secs(1)).is_none());
        assert_eq!(cursor.line_progress(Duration::from_secs(1)), 0.0);
    }
}
