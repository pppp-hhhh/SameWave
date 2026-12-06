//! TUI 渲染相关测试。

use super::player::lyric_window;
use super::*;
use music_core::{Lyric, LyricKind, LyricLine};
use music_player::lyric_sync::LyricCursor;

fn lyric(line_count: usize) -> Lyric {
    Lyric {
        kind: LyricKind::Line,
        lines: (0..line_count)
            .map(|index| LyricLine {
                time_ms: index as u64 * 1_000,
                duration_ms: None,
                text: format!("第 {} 行", index + 1),
                syllables: Vec::new(),
            })
            .collect(),
        translated: Vec::new(),
        romanized: Vec::new(),
    }
}

#[test]
fn lyric_window_uses_the_full_available_height() {
    let cursor = LyricCursor::new(lyric(60));
    let lines = lyric_window(&cursor, Duration::from_secs(30), 28);

    assert_eq!(lines.len(), 28);
    assert!(lines
        .iter()
        .any(|line| { line.spans.iter().any(|span| span.content.starts_with('▶')) }));
}

#[test]
fn lyric_window_does_not_pad_short_lyrics() {
    let cursor = LyricCursor::new(lyric(4));
    let lines = lyric_window(&cursor, Duration::ZERO, 28);

    assert_eq!(lines.len(), 4);
}
