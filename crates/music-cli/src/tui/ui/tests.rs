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

#[test]
fn spaced_track_items_keep_one_blank_line_between_songs() {
    let items = spaced_list_items(vec![
        ListItem::new(vec![Line::from("Song A"), Line::from("Artist A")]),
        ListItem::new(vec![Line::from("Song B"), Line::from("Artist B")]),
    ]);

    assert_eq!(items.len(), 3);
    assert_eq!(items[0].height(), 2);
    assert_eq!(items[1].height(), 1);
    assert_eq!(items[2].height(), 2);
    assert_eq!(spaced_list_index(0), 0);
    assert_eq!(spaced_list_index(1), 2);
}

#[test]
fn spaced_track_list_renders_the_gap_between_songs() {
    let list = List::new(spaced_list_items(vec![
        ListItem::new(vec![Line::from("Song A"), Line::from("Artist A")]),
        ListItem::new(vec![Line::from("Song B"), Line::from("Artist B")]),
    ]));
    let mut state = ListState::default();
    state.select(Some(0));

    let backend = ratatui::backend::TestBackend::new(30, 6);
    let mut terminal = ratatui::Terminal::new(backend).expect("创建测试终端");
    terminal
        .draw(|frame| frame.render_stateful_widget(list, frame.area(), &mut state))
        .expect("绘制曲目列表");

    let buffer = terminal.backend().buffer();
    let row_text = |y: u16| {
        (0..buffer.area.width)
            .map(|x| buffer[(x, y)].symbol())
            .collect::<String>()
            .trim()
            .to_string()
    };
    assert_eq!(row_text(1), "Artist A");
    assert_eq!(row_text(2), "");
    assert_eq!(row_text(3), "Song B");
    assert_eq!(row_text(4), "Artist B");
}
