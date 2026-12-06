//! 本地曲库、每日推荐与红心列表。

use super::catalog::truncate_chars;
use super::*;

pub(super) fn draw_track_left(frame: &mut Frame, area: Rect, app: &App) {
    let chunks = Layout::vertical([Constraint::Length(3), Constraint::Min(3)]).split(area);
    draw_track_header(frame, chunks[0], app);
    draw_track_list(frame, chunks[1], app);
}

pub(super) fn draw_track_header(frame: &mut Frame, area: Rect, app: &App) {
    let title = format!(
        "{} · {}",
        track_view_label(app.track_browser),
        app.playlist_platform.display_name()
    );
    let (text, style) = if app.track_list_loading {
        (
            format!("{} 加载中…", spinner(app.tick_count)),
            Style::default().fg(ACCENT),
        )
    } else {
        (
            "y 每日推荐 · H 喜欢列表 · L 红心 · u 刷新 · Esc 关闭".to_string(),
            Style::default().fg(DIM),
        )
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT))
        .title(title);
    frame.render_widget(
        Paragraph::new(Line::from(text)).block(block).style(style),
        area,
    );
}

pub(super) fn draw_track_list(frame: &mut Frame, area: Rect, app: &App) {
    let title = format!(
        "{}  {} 首{}",
        track_view_label(app.track_browser),
        app.track_list.len(),
        if app.track_list_loading { "  …" } else { "" }
    );
    let block = focused_block(title, true);

    if app.track_list.is_empty() {
        let hint = if app.track_list_loading {
            format!("{} 正在加载曲目…", spinner(app.tick_count))
        } else {
            "没有可显示的曲目；登录后可查看每日推荐与喜欢列表".to_string()
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(hint, Style::default().fg(DIM))))
                .block(block)
                .alignment(Alignment::Center),
            area,
        );
        return;
    }

    let items: Vec<ListItem> = app
        .track_list
        .iter()
        .enumerate()
        .map(|(index, track)| {
            let playing = app
                .now_playing
                .as_ref()
                .is_some_and(|now| now.track.key() == track.key());
            let liked = app.track_liked_ids.contains(&track.source_id);
            let first = Line::from(vec![
                Span::styled(format!("{index:>2} "), Style::default().fg(DIM)),
                Span::styled(
                    if playing { "♪ " } else { "  " },
                    Style::default().fg(OK).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    if liked { "♥ " } else { "♡ " },
                    Style::default().fg(if liked { BAD } else { DIM }),
                ),
                Span::styled(
                    track.title.clone(),
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("  {:>5}", format_duration_secs(track.duration_secs)),
                    Style::default().fg(DIM),
                ),
            ]);
            let second = Line::from(vec![
                Span::raw("   "),
                Span::styled(track.artist_names(), Style::default().fg(Color::Gray)),
            ]);
            ListItem::new(vec![first, second])
        })
        .collect();

    let list = List::new(items)
        .block(block)
        .highlight_style(
            Style::default()
                .bg(Color::Rgb(55, 30, 30))
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");
    let mut state = ListState::default();
    state.select(Some(app.track_index.min(app.track_list.len() - 1)));
    frame.render_stateful_widget(list, area, &mut state);
}

pub(super) fn draw_local_left(frame: &mut Frame, area: Rect, app: &App) {
    let chunks = Layout::vertical([Constraint::Length(3), Constraint::Min(3)]).split(area);
    draw_local_header(frame, chunks[0], app);
    draw_local_list(frame, chunks[1], app);
}

pub(super) fn draw_local_header(frame: &mut Frame, area: Rect, app: &App) {
    let total = app
        .local_library
        .as_ref()
        .map(|library| library.len())
        .unwrap_or(app.local_tracks.len());
    let title = format!("本地音乐  {}/{} 首", app.local_tracks.len(), total);
    let (text, style) = if app.mode == Mode::LocalSearchInput {
        (
            format!("搜索: {}▏  Enter 确认 · Esc 取消", app.local_input),
            Style::default().fg(ACCENT),
        )
    } else if !app.local_query.trim().is_empty() {
        (
            format!("过滤「{}」 · / 搜索 · u 刷新 · Esc 关闭", app.local_query),
            Style::default().fg(WARN),
        )
    } else {
        (
            "/ 搜索 · u 刷新索引 · Enter 播放 · a 入队 · Esc 关闭".to_string(),
            Style::default().fg(DIM),
        )
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT))
        .title(title);
    frame.render_widget(
        Paragraph::new(Line::from(text)).block(block).style(style),
        area,
    );
}

pub(super) fn draw_local_list(frame: &mut Frame, area: Rect, app: &App) {
    let title = format!(
        "本地曲目  {} 首{}{}",
        app.local_tracks.len(),
        if !app.local_query.trim().is_empty() {
            format!(" · 过滤「{}」", app.local_query)
        } else {
            String::new()
        },
        if app.mode == Mode::LocalSearchInput {
            " · 输入中"
        } else {
            ""
        }
    );
    let block = focused_block(title, true);

    if app.local_tracks.is_empty() {
        let hint = if app.local_library.is_none() {
            "索引未加载；按 u 重试，或先运行 music local scan <目录>"
        } else if !app.local_query.trim().is_empty() {
            "没有匹配的本地曲目；按 / 修改关键词，Esc 关闭本地库"
        } else {
            "本地库为空；在终端运行 music local scan <目录> 后再按 u 刷新"
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(hint, Style::default().fg(DIM))))
                .block(block)
                .alignment(Alignment::Center),
            area,
        );
        return;
    }

    let items: Vec<ListItem> = app
        .local_tracks
        .iter()
        .enumerate()
        .map(|(index, local)| {
            let playing = app
                .now_playing
                .as_ref()
                .is_some_and(|now| now.track.key() == local.track.key());
            let first = Line::from(vec![
                Span::styled(format!("{index:>2} "), Style::default().fg(DIM)),
                Span::styled(
                    if playing { "♪ " } else { "  " },
                    Style::default().fg(OK).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    local.track.title.clone(),
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("  {:>5}", format_duration_secs(local.track.duration_secs)),
                    Style::default().fg(DIM),
                ),
            ]);
            let album = local
                .album()
                .map(|album| format!(" · {album}"))
                .unwrap_or_default();
            let second = Line::from(vec![
                Span::raw("   "),
                Span::styled(
                    truncate_chars(&format!("{}{album}", local.display_artist()), 28),
                    Style::default().fg(Color::Gray),
                ),
                Span::styled(
                    format!("  {}", truncate_chars(&local.path.to_string_lossy(), 36)),
                    Style::default().fg(DIM),
                ),
            ]);
            ListItem::new(vec![first, second])
        })
        .collect();

    let list = List::new(items)
        .block(block)
        .highlight_style(
            Style::default()
                .bg(Color::Rgb(55, 45, 20))
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");
    let mut state = ListState::default();
    state.select(Some(
        app.local_index
            .min(app.local_tracks.len().saturating_sub(1)),
    ));
    frame.render_stateful_widget(list, area, &mut state);
}
