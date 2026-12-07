//! 搜索结果与播放队列。

use super::catalog::truncate_chars;
use super::*;

pub(super) fn draw_search_box(frame: &mut Frame, area: Rect, app: &App) {
    let editing = app.mode == Mode::SearchInput;
    let line = if editing {
        Line::from(Span::styled(
            app.input.display(),
            Style::default().fg(Color::White),
        ))
    } else if app.search_loading {
        Line::from(Span::styled(
            format!("{} 搜索中…", spinner(app.tick_count)),
            Style::default().fg(ACCENT),
        ))
    } else if app.query.is_empty() {
        hint_text("按 {/} 输入关键词")
    } else {
        Line::from(Span::styled(
            app.query.clone(),
            Style::default().fg(Color::Gray),
        ))
    };
    let border = if editing {
        Style::default().fg(ACCENT)
    } else {
        Style::default().fg(DIM)
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border)
        .title(if editing {
            format!("搜索 · {}（Enter 确认 / Esc 取消）", app.scope_label())
        } else {
            format!("搜索 · 作用域 {}", app.scope_label())
        });
    frame.render_widget(Paragraph::new(line).block(block), area);
}

pub(super) fn draw_results(frame: &mut Frame, area: Rect, app: &App) {
    let columns = app.result_columns();
    if columns.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "没有注册可用的搜索平台",
                Style::default().fg(DIM),
            )))
            .alignment(Alignment::Center),
            area,
        );
        return;
    }

    let spinner_text = if app.search_loading {
        format!("  {} 搜索中…", spinner(app.tick_count))
    } else {
        String::new()
    };
    let column_hint = if app.platform_scope.is_none() && columns.len() > 1 {
        " · [ ] 切列"
    } else {
        ""
    };
    let title = format!(
        "统一搜索  {} 条 · 作用域 {}{spinner_text}{column_hint}",
        app.search_items.len(),
        app.scope_label()
    );
    let chunks = Layout::vertical([Constraint::Length(1), Constraint::Min(3)]).split(area);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            title,
            Style::default()
                .fg(if app.focus == Focus::Results {
                    ACCENT
                } else {
                    DIM
                })
                .add_modifier(Modifier::BOLD),
        ))),
        chunks[0],
    );

    let constraints = (0..columns.len())
        .map(|_| Constraint::Ratio(1, columns.len() as u32))
        .collect::<Vec<_>>();
    let areas = Layout::horizontal(constraints).split(chunks[1]);
    let active = app.active_result_platform();

    for (column_index, id) in columns.iter().copied().enumerate() {
        let column_area = areas[column_index];
        let count = app.result_count_for_platform(id);
        let is_active = app.focus == Focus::Results && active == Some(id);
        let in_scope = app.platform_scope.is_none() || app.platform_scope == Some(id);
        let marker = if is_active { "▶ " } else { "  " };
        let title = format!("{marker}{} {count}", id.display_name());
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(if is_active { ACCENT } else { DIM }))
            .title(Span::styled(
                title,
                Style::default()
                    .fg(platform_color(id))
                    .add_modifier(Modifier::BOLD),
            ));

        if count == 0 {
            let hint = if app.search_loading && in_scope {
                "搜索中…"
            } else if !in_scope {
                "未在当前作用域"
            } else if app.query.is_empty() {
                "—"
            } else {
                "无结果"
            };
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(hint, Style::default().fg(DIM))))
                    .block(block)
                    .alignment(Alignment::Center),
                column_area,
            );
            continue;
        }

        let items: Vec<ListItem> = app
            .results_for_platform(id)
            .enumerate()
            .map(|(index, item)| {
                let playing = item.as_track().is_some_and(|track| {
                    app.now_playing
                        .as_ref()
                        .is_some_and(|now| now.track.key() == track.key())
                });
                let category_color = match item.category_label() {
                    "曲" => ACCENT,
                    "辑" => WARN,
                    _ => OK,
                };
                let duration = item
                    .duration_secs()
                    .map(|seconds| format!(" {:>4}", format_duration_secs(seconds)))
                    .unwrap_or_default();
                let first = Line::from(vec![
                    Span::styled(format!("{index:>2} "), Style::default().fg(DIM)),
                    Span::styled(
                        if playing { "♪ " } else { "  " },
                        Style::default().fg(OK).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("{} ", item.category_label()),
                        Style::default()
                            .fg(category_color)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        truncate_chars(item.title(), 11),
                        Style::default()
                            .fg(Color::White)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(duration, Style::default().fg(DIM)),
                ]);
                let second = Line::from(vec![
                    Span::raw("   "),
                    Span::styled(
                        truncate_chars(&item.subtitle(), 18),
                        Style::default().fg(Color::Gray),
                    ),
                ]);
                ListItem::new(vec![first, second])
            })
            .collect();

        let list = List::new(items)
            .block(block)
            .highlight_style(
                Style::default()
                    .bg(Color::Rgb(25, 55, 75))
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("▶ ");
        let mut state = ListState::default();
        state.select(Some(
            app.result_index_for_platform(id)
                .min(count.saturating_sub(1)),
        ));
        frame.render_stateful_widget(list, column_area, &mut state);
    }
}

pub(super) fn draw_queue(frame: &mut Frame, area: Rect, app: &App) {
    let title = format!("播放队列  {} 首 · d/Delete 移除", app.queue.len());
    let block = focused_block(title, app.focus == Focus::Queue);

    if app.queue.is_empty() {
        frame.render_widget(
            Paragraph::new(hint_text(
                "播放队列为空：按 {/} 搜索并 {Enter} 播放，或按 {p} 浏览歌单",
            ))
            .block(block)
            .alignment(Alignment::Center),
            area,
        );
        return;
    }

    let current = app.queue.current_index();
    let items: Vec<ListItem> = app
        .queue
        .items()
        .iter()
        .enumerate()
        .map(|(index, track)| {
            let playing = current == Some(index) && app.snapshot.state != PlaybackState::Idle;
            ListItem::new(Line::from(vec![
                Span::styled(format!("{index:>2} "), Style::default().fg(DIM)),
                Span::styled(
                    if playing { "▶ " } else { "  " },
                    Style::default().fg(OK).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    track.title.clone(),
                    Style::default().fg(if playing { Color::White } else { Color::Gray }),
                ),
                Span::styled(
                    format!("  {}", track.artist_names()),
                    Style::default().fg(DIM),
                ),
                Span::raw(" "),
                Span::styled(
                    format!("[{}]", short_platform(track.source)),
                    Style::default().fg(platform_color(track.source)),
                ),
            ]))
        })
        .collect();

    let list = List::new(items)
        .block(block)
        .highlight_style(
            Style::default()
                .bg(Color::Rgb(25, 55, 75))
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    let mut state = ListState::default();
    state.select(Some(app.queue_index.min(app.queue.len() - 1)));
    frame.render_stateful_widget(list, area, &mut state);
}
