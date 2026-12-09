//! TUI 渲染相关测试。

use super::player::lyric_window;
use super::*;
use crate::tui::TuiOptions;
use music_core::{Lyric, LyricKind, LyricLine, Playlist, Quality, Track};
use music_player::lyric_sync::LyricCursor;
use music_player::play::AudioPlayer;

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

#[test]
fn hint_text_highlights_braced_keys() {
    let line = hint_text("{Enter} 播放 · {a} 入队");

    assert_eq!(line.spans.len(), 4);
    assert_eq!(line.spans[0].content, "Enter");
    assert_eq!(line.spans[0].style.fg, Some(Color::Black));
    assert_eq!(line.spans[0].style.bg, Some(WARN));
    assert!(line.spans[0].style.add_modifier.contains(Modifier::BOLD));
    assert_eq!(line.spans[1].content, " 播放 · ");
    assert_eq!(line.spans[1].style.fg, Some(DIM));
    assert_eq!(line.spans[2].content, "a");
    assert_eq!(line.spans[3].content, " 入队");
}

#[test]
fn help_item_uses_a_highlighted_key_badge() {
    let line = help_item("Enter", "播放");

    assert_eq!(line.spans[0].content, " Enter ");
    assert_eq!(line.spans[0].style.fg, Some(Color::Black));
    assert_eq!(line.spans[0].style.bg, Some(WARN));
    assert!(line.spans[0].style.add_modifier.contains(Modifier::BOLD));
    assert_eq!(line.spans[2].content, "播放");
}

#[test]
fn rendered_hint_keys_use_the_highlight_background() {
    let backend = ratatui::backend::TestBackend::new(30, 1);
    let mut terminal = ratatui::Terminal::new(backend).expect("创建测试终端");
    terminal
        .draw(|frame| {
            frame.render_widget(
                Paragraph::new(hint_line(&[("Enter", "播放"), ("q", "退出")])),
                frame.area(),
            );
        })
        .expect("绘制提示行");

    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(0, 0)].style().bg, Some(WARN));
    assert_eq!(buffer[(0, 0)].style().fg, Some(Color::Black));
}

fn detail_app(title: &str) -> App {
    let mut app = App::new(
        std::sync::Arc::new(crate::app::Platforms::new()),
        AudioPlayer::new(),
        TuiOptions {
            initial_query: None,
            quality: Quality::High320,
            order: vec![PlatformId::Netease],
            only: None,
            kugou_live: false,
        },
    );
    app.playlist_browser = PlaylistBrowser::Detail;
    app.playlist_origin = PlaylistBrowser::Search;
    app.playlist_results.push(Playlist {
        source: PlatformId::Netease,
        playlist_id: "42".into(),
        title: title.into(),
        creator: Some("测试用户".into()),
        cover_url: None,
        track_count: Some(36),
    });
    app
}

fn collect_text(terminal: &ratatui::Terminal<ratatui::backend::TestBackend>) -> String {
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .flat_map(|y| (0..buffer.area.width).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect()
}

#[test]
fn wrap_rows_counts_wrapped_lines_by_display_width() {
    let text = hint_text("abcdefghij");

    assert_eq!(wrap_rows(&[text.clone()], 40), 1);
    assert_eq!(wrap_rows(&[text], 4), 3);
    assert_eq!(wrap_rows(&[], 10), 0);
    assert_eq!(wrap_rows(&[Line::from("")], 10), 1);
}

#[test]
fn narrow_playlist_detail_keeps_both_hint_rows_visible() {
    // 窄终端下标题换行会挤占信息区；第二排操作提示仍然必须完整可见。
    let app = detail_app("一个特别长的歌单标题，用来在窄终端里强制换行并挤占信息区的高度");
    let backend = ratatui::backend::TestBackend::new(34, 16);
    let mut terminal = ratatui::Terminal::new(backend).expect("创建测试终端");
    terminal
        .draw(|frame| draw_playlist_detail(frame, frame.area(), &app))
        .expect("绘制歌单详情");

    let text: String = collect_text(&terminal)
        .chars()
        .filter(|ch| !ch.is_whitespace() && !"│─┌┐└┘▶".contains(*ch))
        .collect();
    assert!(
        text.contains("仅自己的歌单可编辑"),
        "窄终端下第二排操作提示应完整可见，实际渲染：{text}"
    );
}

#[test]
fn playlist_track_rows_mark_liked_songs() {
    let mut app = detail_app("测试歌单");
    app.playlist_tracks = vec![Track {
        source: PlatformId::Netease,
        source_id: "ne-1".into(),
        title: "晴天".into(),
        artists: vec![music_core::Artist::new("周杰伦")],
        album: Some("叶惠美".into()),
        album_id: None,
        duration_secs: 269,
        cover_url: None,
        credits: Default::default(),
    }];
    app.track_liked_platform = Some(PlatformId::Netease);
    app.track_liked_ids.insert("ne-1".into());

    let backend = ratatui::backend::TestBackend::new(60, 10);
    let mut terminal = ratatui::Terminal::new(backend).expect("创建测试终端");
    terminal
        .draw(|frame| draw_playlist_tracks(frame, frame.area(), &app))
        .expect("绘制歌单曲目");

    let text = collect_text(&terminal);
    assert!(text.contains('♥'), "已红心的曲目应显示 ♥：{text}");
}

#[test]
fn playlist_track_rows_hide_heart_when_another_platform_is_loaded() {
    let mut app = detail_app("测试歌单");
    app.playlist_tracks = vec![Track {
        source: PlatformId::Netease,
        source_id: "ne-1".into(),
        title: "晴天".into(),
        artists: vec![music_core::Artist::new("周杰伦")],
        album: Some("叶惠美".into()),
        album_id: None,
        duration_secs: 269,
        cover_url: None,
        credits: Default::default(),
    }];
    // 红心 id 名单属于其它平台时不能拿来做标记，避免 id 碰撞误判。
    app.track_liked_platform = Some(PlatformId::QQ);
    app.track_liked_ids.insert("ne-1".into());

    let backend = ratatui::backend::TestBackend::new(60, 10);
    let mut terminal = ratatui::Terminal::new(backend).expect("创建测试终端");
    terminal
        .draw(|frame| draw_playlist_tracks(frame, frame.area(), &app))
        .expect("绘制歌单曲目");

    let text = collect_text(&terminal);
    assert!(!text.contains('♥'), "平台不匹配时不应显示红心：{text}");
}
