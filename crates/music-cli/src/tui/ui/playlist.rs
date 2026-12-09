//! 歌单浏览与歌单管理。

use super::*;

pub(super) fn playlist_nav_hint(app: &App) -> String {
    let capabilities = app.capabilities_for(app.playlist_platform);
    let mut hints = vec!["{p} 搜索"];
    if capabilities.my_playlists {
        hints.push("{m} 我的");
    }
    if capabilities.playlist_square {
        hints.push("{f} 广场");
    }
    if capabilities.toplist {
        hints.push("{t} 榜单");
    }
    hints.push("{u} 刷新");
    hints.push("{a} 整单入队");
    hints.push("{Ctrl+R} 替换队列");
    hints.join(" · ")
}

pub(super) fn draw_playlist_search_box(frame: &mut Frame, area: Rect, app: &App) {
    let editing = app.mode == Mode::PlaylistSearchInput;
    let platform = app.playlist_platform.display_name();
    let title = match app.playlist_browser {
        PlaylistBrowser::Search => format!("歌单搜索 · {platform}"),
        PlaylistBrowser::Mine => format!("我的歌单 · {platform}"),
        PlaylistBrowser::Square => format!("歌单广场 · 全部/热门 · {platform}"),
        PlaylistBrowser::Toplist => format!("官方榜单 · {platform}"),
        PlaylistBrowser::Detail => format!("歌单详情 · {platform}"),
        PlaylistBrowser::Hidden => format!("歌单 · {platform}"),
    };
    let line = if editing {
        Line::from(Span::styled(
            app.playlist_input
                .display_windowed(usize::from(area.width.saturating_sub(2))),
            Style::default().fg(Color::White),
        ))
    } else if app.playlist_loading {
        Line::from(Span::styled(
            format!("{} 加载中…", spinner(app.tick_count)),
            Style::default().fg(ACCENT),
        ))
    } else if app.playlist_browser == PlaylistBrowser::Search {
        if app.playlist_query.is_empty() {
            hint_text(&format!("按 {{p}} 搜索{platform}歌单"))
        } else {
            Line::from(Span::styled(
                app.playlist_query.clone(),
                Style::default().fg(Color::Gray),
            ))
        }
    } else {
        hint_text(&playlist_nav_hint(app))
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
            format!("歌单搜索 · {platform}（Enter 确认 / Esc 取消）")
        } else {
            title
        });
    frame.render_widget(Paragraph::new(line).block(block), area);
}

pub(super) fn draw_playlist_results(frame: &mut Frame, area: Rect, app: &App) {
    let title = format!(
        "{}  {} 个{}  · a 整单入队 · Ctrl+R 替换队列",
        playlist_view_label(app.playlist_browser),
        app.playlist_results.len(),
        if app.playlist_loading { "  …" } else { "" }
    );
    let block = focused_block(title, true);

    if app.playlist_results.is_empty() {
        let platform = app.playlist_platform.display_name();
        let hint = if app.playlist_loading {
            format!("正在加载{platform}歌单…")
        } else if app.playlist_browser == PlaylistBrowser::Search && app.playlist_query.is_empty() {
            "按 {p} 输入关键词搜索歌单".to_string()
        } else {
            match app.playlist_browser {
                PlaylistBrowser::Mine => "没有我的歌单；登录后可查看",
                PlaylistBrowser::Square => "歌单广场暂无结果",
                PlaylistBrowser::Toplist => "暂无官方榜单",
                _ => "没有歌单结果",
            }
            .to_string()
        };
        frame.render_widget(
            Paragraph::new(hint_text(&hint))
                .block(block)
                .alignment(Alignment::Center),
            area,
        );
        return;
    }

    let items: Vec<ListItem> = app
        .playlist_results
        .iter()
        .enumerate()
        .map(|(index, playlist)| {
            let first = Line::from(vec![
                Span::styled(format!("{index:>2} "), Style::default().fg(DIM)),
                Span::styled("♫ ", Style::default().fg(platform_color(playlist.source))),
                Span::styled(
                    playlist.title.clone(),
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(
                        "  {} 首",
                        playlist
                            .track_count
                            .map(|count| count.to_string())
                            .unwrap_or_else(|| "?".into())
                    ),
                    Style::default().fg(DIM),
                ),
            ]);
            let second = Line::from(vec![
                Span::raw("   "),
                Span::styled(
                    playlist
                        .creator
                        .clone()
                        .unwrap_or_else(|| "未知创建者".into()),
                    Style::default().fg(Color::Gray),
                ),
                Span::styled(
                    format!(" · id {}", playlist.playlist_id),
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
                .bg(Color::Rgb(55, 30, 30))
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");
    let mut state = ListState::default();
    state.select(Some(app.playlist_index.min(app.playlist_results.len() - 1)));
    frame.render_stateful_widget(list, area, &mut state);
}

pub(super) fn draw_playlist_detail(frame: &mut Frame, area: Rect, app: &App) {
    // 信息区按内容实际占用的行数伸缩：窄终端下标题、标签、描述换行后，
    // 固定的 8 行会把第二排操作提示挤出边框，导致提示完全看不见。
    let height = playlist_info_height(area, app);
    let chunks = Layout::vertical([Constraint::Length(height), Constraint::Min(3)]).split(area);
    draw_playlist_info(frame, chunks[0], app);
    draw_playlist_tracks(frame, chunks[1], app);
}

/// 信息区高度：内容换行后的行数 + 边框，至少 4 行，且给曲目列表留出 3 行。
fn playlist_info_height(area: Rect, app: &App) -> u16 {
    let Some((info, hint)) = playlist_info_lines(app) else {
        return 4;
    };
    let inner_width = area.width.saturating_sub(2);
    // 多留一行：Paragraph 按词边界换行，可能比按显示宽度硬切多用一行。
    let rows = wrap_rows(&info, inner_width) + wrap_rows(&hint, inner_width) + 1;
    let max = area.height.saturating_sub(3).max(4);
    u16::try_from(rows)
        .unwrap_or(u16::MAX)
        .saturating_add(2)
        .clamp(4, max)
}

/// 一组文本行在指定宽度下按显示宽度换行后占用的行数（空行按一行计）。
pub(super) fn wrap_rows(lines: &[Line<'static>], width: u16) -> usize {
    if width == 0 {
        return 0;
    }
    let width = usize::from(width);
    lines
        .iter()
        .map(|line| {
            let cells: usize = line.spans.iter().map(Span::width).sum();
            cells.max(1).div_ceil(width)
        })
        .sum()
}

pub(super) fn draw_playlist_info(frame: &mut Frame, area: Rect, app: &App) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT))
        .title(format!(
            "歌单详情 · {}",
            app.playlist_platform.display_name()
        ));

    let Some((info, hint)) = playlist_info_lines(app) else {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                if app.playlist_detail_loading {
                    "正在加载歌单详情…"
                } else {
                    "没有歌单详情"
                },
                Style::default().fg(DIM),
            )))
            .block(block)
            .alignment(Alignment::Center),
            area,
        );
        return;
    };

    let inner = block.inner(area);
    frame.render_widget(block, area);
    // 操作提示贴底固定渲染，信息再长也只压缩上半部分，提示不会被裁掉。
    let hint_height = if hint.is_empty() {
        0
    } else {
        u16::try_from(wrap_rows(&hint, inner.width).saturating_add(1))
            .unwrap_or(u16::MAX)
            .min(inner.height)
    };
    let body = Layout::vertical([Constraint::Min(0), Constraint::Length(hint_height)]).split(inner);
    frame.render_widget(
        Paragraph::new(Text::from(info)).wrap(Wrap { trim: true }),
        body[0],
    );
    if hint_height > 0 {
        frame.render_widget(
            Paragraph::new(Text::from(hint)).wrap(Wrap { trim: true }),
            body[1],
        );
    }
}

/// 歌单信息行与操作提示行分开返回，便于两者按各自高度布局。
fn playlist_info_lines(app: &App) -> Option<(Vec<Line<'static>>, Vec<Line<'static>>)> {
    let playlist = app
        .selected_playlist
        .as_ref()
        .map(|detail| &detail.playlist)
        .or_else(|| app.playlist_results.get(app.playlist_index))?;

    let mut info = Vec::new();
    info.push(Line::from(Span::styled(
        playlist.title.clone(),
        Style::default()
            .fg(Color::White)
            .add_modifier(Modifier::BOLD),
    )));

    let mut meta = vec![Span::styled(
        playlist
            .creator
            .clone()
            .unwrap_or_else(|| "未知创建者".into()),
        Style::default().fg(Color::Gray),
    )];
    if let Some(count) = playlist.track_count {
        let loaded = app.playlist_tracks.len();
        let suffix = if app.playlist_browser == PlaylistBrowser::Detail && count as usize > loaded {
            format!(" · 已加载 {loaded}")
        } else {
            String::new()
        };
        meta.push(Span::styled(
            format!(" · {count} 首{suffix}"),
            Style::default().fg(DIM),
        ));
    }
    if let Some(play_count) = app
        .selected_playlist
        .as_ref()
        .and_then(|detail| detail.play_count)
    {
        meta.push(Span::styled(
            format!(" · 播放 {}", compact_count(play_count)),
            Style::default().fg(DIM),
        ));
    }
    info.push(Line::from(meta));

    if let Some(detail) = app.selected_playlist.as_ref() {
        let mut badges = Vec::new();
        badges.push(if detail.subscribed {
            "已收藏"
        } else {
            "未收藏"
        });
        if detail.is_private {
            badges.push("私密");
        }
        info.push(Line::from(Span::styled(
            badges.join(" · "),
            Style::default().fg(if detail.subscribed { OK } else { DIM }),
        )));
        if !detail.tags.is_empty() {
            info.push(Line::from(vec![
                Span::styled("标签 ", Style::default().fg(DIM)),
                Span::styled(detail.tags.join(" / "), Style::default().fg(ACCENT)),
            ]));
        }
        if let Some(desc) = detail
            .description
            .as_deref()
            .map(str::trim)
            .filter(|desc| !desc.is_empty())
        {
            info.push(Line::from(Span::styled(
                desc.to_string(),
                Style::default().fg(Color::Gray),
            )));
        }
    }

    let mut hint = Vec::new();
    if app.playlist_detail_loading {
        info.push(Line::from(Span::styled(
            format!("{} 正在拉取全部曲目…", spinner(app.tick_count)),
            Style::default().fg(ACCENT),
        )));
    } else if app.can_manage_current_playlist() {
        hint.push(hint_text(
            "{Enter} 播放 · {a} 入队 · {Ctrl+A} 整单入队 · {Ctrl+R} 替换队列 · {x} 移除曲目 · {Esc} 返回",
        ));
        hint.push(hint_text(
            "{e} 改名 · {i} 描述 · {T} 标签 · {A} 加歌 · {S} 收藏 · {D} 删除",
        ));
    } else {
        hint.push(hint_text(
            "{Enter} 播放 · {a} 入队 · {Ctrl+A} 整单入队 · {Ctrl+R} 替换队列 · {Esc} 返回",
        ));
        hint.push(hint_text("{S} 收藏 / 取消收藏 · 仅自己的歌单可编辑"));
    }

    Some((info, hint))
}

pub(super) fn draw_playlist_tracks(frame: &mut Frame, area: Rect, app: &App) {
    let loaded = app.playlist_tracks.len();
    let expected = app
        .selected_playlist
        .as_ref()
        .and_then(|detail| detail.playlist.track_count)
        .map(|count| count as usize)
        .unwrap_or(loaded);
    let title = if expected > loaded {
        format!(
            "歌单曲目  {loaded} 首（{} 首下架/无音源）",
            expected - loaded
        )
    } else {
        format!("歌单曲目  {loaded} 首")
    };
    let block = focused_block(title, true);

    if app.playlist_tracks.is_empty() {
        let hint = if app.playlist_detail_loading {
            format!("{} 正在加载曲目…", spinner(app.tick_count))
        } else {
            "歌单没有曲目".to_string()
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
        .playlist_tracks
        .iter()
        .enumerate()
        .map(|(index, track)| {
            let playing = app
                .now_playing
                .as_ref()
                .is_some_and(|now| now.track.key() == track.key());
            // 只有当前平台的红心 id 列表已加载时才标记，避免把别家 id 误判成本曲红心。
            let liked = app.track_liked_platform == Some(track.source)
                && app.track_liked_ids.contains(&track.source_id);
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
    state.select(Some(
        app.playlist_track_index.min(app.playlist_tracks.len() - 1),
    ));
    frame.render_stateful_widget(list, area, &mut state);
}

pub(super) fn draw_playlist_prompt(frame: &mut Frame, area: Rect, app: &App) {
    let Some(kind) = app.playlist_prompt.as_ref() else {
        return;
    };
    let width = area.width.min(68);
    let height = 8.min(area.height);
    let modal = Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    };
    frame.render_widget(Clear, modal);

    let deleting = matches!(
        kind,
        crate::tui::app::PlaylistPromptKind::Delete { .. }
            | crate::tui::app::PlaylistPromptKind::RemoveTrack { .. }
    );
    let border = if deleting { BAD } else { ACCENT };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border))
        .title(Span::styled(
            format!(" {} ", kind.title()),
            Style::default().fg(border).add_modifier(Modifier::BOLD),
        ));
    let lines = vec![
        Line::from(Span::styled(
            kind.hint().to_string(),
            Style::default().fg(Color::Gray),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("> ", Style::default().fg(border)),
            Span::styled(
                app.playlist_prompt_input
                    .display_windowed(usize::from(modal.width.saturating_sub(4))),
                Style::default().fg(Color::White),
            ),
        ]),
        Line::from(""),
        hint_text("{Enter} 确认 · {Esc} 取消 · {Ctrl+U} 清空"),
    ];
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(block)
            .wrap(Wrap { trim: false }),
        modal,
    );
}
