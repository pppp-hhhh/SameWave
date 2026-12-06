//! 专辑、歌手与 MV 详情。

use super::*;

pub(super) fn draw_catalog_left(frame: &mut Frame, area: Rect, app: &App) {
    let chunks = Layout::vertical([Constraint::Length(3), Constraint::Min(3)]).split(area);
    draw_catalog_search_box(frame, chunks[0], app);
    if app.catalog_browser.is_detail() {
        draw_catalog_detail(frame, chunks[1], app);
    } else {
        draw_catalog_results(frame, chunks[1], app);
    }
}

pub(super) fn draw_catalog_search_box(frame: &mut Frame, area: Rect, app: &App) {
    let editing = app.mode == Mode::CatalogSearchInput;
    let label = match app.catalog_browser {
        CatalogBrowser::AlbumSearch | CatalogBrowser::AlbumDetail => "专辑",
        CatalogBrowser::ArtistSearch | CatalogBrowser::ArtistDetail => "歌手",
        CatalogBrowser::MvSearch | CatalogBrowser::MvDetail => "MV",
        CatalogBrowser::Hidden => "专辑",
    };
    let title = match app.catalog_browser {
        CatalogBrowser::AlbumSearch => "专辑搜索".to_string(),
        CatalogBrowser::ArtistSearch => "歌手搜索".to_string(),
        CatalogBrowser::MvSearch => "MV 搜索".to_string(),
        CatalogBrowser::AlbumDetail => "专辑详情".to_string(),
        CatalogBrowser::ArtistDetail => "歌手详情".to_string(),
        CatalogBrowser::MvDetail => "MV 详情".to_string(),
        CatalogBrowser::Hidden => format!("{label}搜索"),
    };
    let (text, style) = if editing {
        (
            format!("{}█", app.catalog_input),
            Style::default().fg(Color::White),
        )
    } else if app.catalog_loading || app.catalog_detail_loading {
        (
            format!("{} 加载中…", spinner(app.tick_count)),
            Style::default().fg(ACCENT),
        )
    } else if app.catalog_browser.is_detail() {
        let name = app
            .selected_album
            .as_ref()
            .map(|detail| detail.album.title.clone())
            .or_else(|| {
                app.selected_artist
                    .as_ref()
                    .map(|detail| detail.artist.name.clone())
            })
            .or_else(|| {
                app.selected_mv
                    .as_ref()
                    .map(|detail| detail.mv.title.clone())
            })
            .unwrap_or_else(|| app.catalog_query.clone());
        (name, Style::default().fg(Color::Gray))
    } else if app.catalog_query.is_empty() {
        (
            "按 / 统一搜索；V 搜 MV".to_string(),
            Style::default().fg(DIM),
        )
    } else {
        (app.catalog_query.clone(), Style::default().fg(Color::Gray))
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
            format!("{title}（Enter 确认 / Esc 取消）")
        } else {
            format!("{title} · V 搜 MV / / 统一搜索")
        });
    frame.render_widget(
        Paragraph::new(Line::from(text)).block(block).style(style),
        area,
    );
}

pub(super) fn draw_catalog_results(frame: &mut Frame, area: Rect, app: &App) {
    let label = app
        .catalog_browser
        .kind()
        .map(|kind| kind.display_name())
        .unwrap_or("专辑");
    let title = format!(
        "{label}结果  {} 条{}",
        app.catalog_results.len(),
        if app.catalog_loading { "  …" } else { "" }
    );
    let block = focused_block(title, true);

    if app.catalog_results.is_empty() {
        let hint = if app.catalog_loading {
            format!("{} 正在搜索{label}…", spinner(app.tick_count))
        } else if app.catalog_query.is_empty() {
            "按 / 统一搜索；V 搜 MV".to_string()
        } else {
            format!("没有{label}结果")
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
        .catalog_results
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let first = Line::from(vec![
                Span::styled(format!("{index:>2} "), Style::default().fg(DIM)),
                Span::styled("♫ ", Style::default().fg(platform_color(item.source()))),
                Span::styled(
                    item.title().to_string(),
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
            ]);
            let second = Line::from(vec![
                Span::raw("   "),
                Span::styled(item.subtitle(), Style::default().fg(Color::Gray)),
                Span::styled(
                    format!(" · [{}] · id {}", short_platform(item.source()), item.id()),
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
    state.select(Some(app.catalog_index.min(app.catalog_results.len() - 1)));
    frame.render_stateful_widget(list, area, &mut state);
}

pub(super) fn draw_catalog_detail(frame: &mut Frame, area: Rect, app: &App) {
    if app.catalog_browser == CatalogBrowser::MvDetail {
        let chunks = Layout::vertical([Constraint::Percentage(52), Constraint::Min(4)]).split(area);
        draw_catalog_info(frame, chunks[0], app);
        draw_mv_qualities(frame, chunks[1], app);
        return;
    }
    let chunks = Layout::vertical([Constraint::Percentage(45), Constraint::Min(4)]).split(area);
    draw_catalog_info(frame, chunks[0], app);
    if app.catalog_browser == CatalogBrowser::ArtistDetail
        && app.catalog_section == CatalogSection::Albums
    {
        draw_catalog_albums(frame, chunks[1], app);
    } else {
        draw_catalog_tracks(frame, chunks[1], app);
    }
}

pub(super) fn draw_catalog_info(frame: &mut Frame, area: Rect, app: &App) {
    if let Some(detail) = app.selected_mv.as_ref() {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT))
            .title(format!("MV 详情 · {}", detail.mv.source.display_name()));
        let mut lines = vec![
            Line::from(Span::styled(
                detail.mv.title.clone(),
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(vec![
                Span::styled(
                    if detail.mv.artists.is_empty() {
                        "未知歌手".to_string()
                    } else {
                        detail
                            .mv
                            .artists
                            .iter()
                            .map(|artist| artist.name.as_str())
                            .collect::<Vec<_>>()
                            .join("/")
                    },
                    Style::default().fg(Color::Gray),
                ),
                Span::styled(
                    format!(
                        " · MV · {}{}",
                        format_duration_secs(detail.mv.duration_secs),
                        detail
                            .publish_date
                            .as_deref()
                            .map(|date| format!(" · {date}"))
                            .unwrap_or_default()
                    ),
                    Style::default().fg(DIM),
                ),
            ]),
        ];
        let stats = [
            detail
                .play_count
                .map(|count| format!("播放 {}", compact_count(count))),
            detail
                .subscribed_count
                .map(|count| format!("收藏 {}", compact_count(count))),
            detail
                .share_count
                .map(|count| format!("分享 {}", compact_count(count))),
            detail
                .comment_count
                .map(|count| format!("评论 {}", compact_count(count))),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
        if !stats.is_empty() {
            lines.push(Line::from(Span::styled(
                stats.join(" · "),
                Style::default().fg(Color::Gray),
            )));
        }
        if let Some(description) = detail.description.as_deref() {
            lines.extend(summary_lines(description, 3, 72));
        }
        frame.render_widget(
            Paragraph::new(Text::from(lines))
                .block(block)
                .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }

    if let Some(detail) = app.selected_album.as_ref() {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT))
            .title(format!("专辑详情 · {}", detail.album.source.display_name()));
        let mut lines = vec![
            Line::from(Span::styled(
                detail.album.title.clone(),
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(vec![
                Span::styled(
                    detail
                        .album
                        .artists
                        .iter()
                        .map(|artist| artist.name.as_str())
                        .collect::<Vec<_>>()
                        .join("/"),
                    Style::default().fg(Color::Gray),
                ),
                Span::styled(
                    format!(
                        " · {} 首{}",
                        detail
                            .album
                            .song_count
                            .unwrap_or(detail.tracks.len() as u32),
                        detail
                            .publish_time_ms
                            .map(|ms| format!(" · {}", format_date_ms(ms)))
                            .unwrap_or_default()
                    ),
                    Style::default().fg(DIM),
                ),
            ]),
        ];
        if !detail.aliases.is_empty() {
            lines.push(Line::from(Span::styled(
                detail.aliases.join(" / "),
                Style::default().fg(ACCENT),
            )));
        }
        if let Some(company) = detail.company.as_deref() {
            lines.push(Line::from(Span::styled(
                format!("发行公司 {company}"),
                Style::default().fg(DIM),
            )));
        }
        if let Some(description) = detail.description.as_deref() {
            lines.extend(summary_lines(description, 2, 72));
        }
        frame.render_widget(
            Paragraph::new(Text::from(lines))
                .block(block)
                .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }

    if let Some(detail) = app.selected_artist.as_ref() {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT))
            .title(format!(
                "歌手详情 · {}",
                detail.artist.source.display_name()
            ));
        let mut lines = vec![
            Line::from(Span::styled(
                detail.artist.name.clone(),
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(vec![
                Span::styled(
                    detail
                        .music_count
                        .map(|count| format!("歌曲 {count}"))
                        .unwrap_or_else(|| "歌曲 ?".into()),
                    Style::default().fg(Color::Gray),
                ),
                Span::styled(
                    format!(
                        " · 专辑 {} · MV {} · {}",
                        detail
                            .album_count
                            .map(|count| count.to_string())
                            .unwrap_or_else(|| "?".into()),
                        detail
                            .mv_count
                            .map(|count| count.to_string())
                            .unwrap_or_else(|| "?".into()),
                        if detail.followed {
                            "已关注"
                        } else {
                            "未关注"
                        }
                    ),
                    Style::default().fg(DIM),
                ),
            ]),
        ];
        if !detail.aliases.is_empty() {
            lines.push(Line::from(Span::styled(
                detail.aliases.join(" / "),
                Style::default().fg(ACCENT),
            )));
        }
        if !detail.albums.is_empty() {
            let shown = detail
                .albums
                .iter()
                .take(3)
                .map(|album| album.title.as_str())
                .collect::<Vec<_>>()
                .join(" / ");
            let more = if detail.albums.len() > 3 || detail.albums_more {
                " …"
            } else {
                ""
            };
            lines.push(Line::from(Span::styled(
                format!("热门专辑：{shown}{more}"),
                Style::default().fg(Color::Gray),
            )));
        }
        if let Some(description) = detail.description.as_deref() {
            lines.extend(summary_lines(description, 3, 72));
        }
        frame.render_widget(
            Paragraph::new(Text::from(lines))
                .block(block)
                .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(DIM))
        .title("专辑 / 歌手 / MV 详情");
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            if app.catalog_detail_loading {
                format!("{} 正在加载详情…", spinner(app.tick_count))
            } else {
                "没有详情，按 Esc 返回".into()
            },
            Style::default().fg(DIM),
        )))
        .block(block)
        .alignment(Alignment::Center),
        area,
    );
}

pub(super) fn draw_catalog_tracks(frame: &mut Frame, area: Rect, app: &App) {
    let label = if app.catalog_browser == CatalogBrowser::ArtistDetail {
        "热门歌曲"
    } else {
        "专辑曲目"
    };
    let hint = if app.catalog_browser == CatalogBrowser::ArtistDetail {
        "Enter 播放 · a 入队 · Tab 专辑"
    } else {
        "Enter 播放 · a 入队"
    };
    let title = format!("{label}  {} 首 · {hint}", app.catalog_tracks.len());
    let block = focused_block(title, true);

    if app.catalog_tracks.is_empty() {
        let hint = if app.catalog_detail_loading {
            format!("{} 正在加载曲目…", spinner(app.tick_count))
        } else {
            format!("没有{label}")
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
        .catalog_tracks
        .iter()
        .enumerate()
        .map(|(index, track)| {
            let playing = app
                .now_playing
                .as_ref()
                .is_some_and(|now| now.track.key() == track.key());
            let first = Line::from(vec![
                Span::styled(format!("{index:>2} "), Style::default().fg(DIM)),
                Span::styled(
                    if playing { "♪ " } else { "  " },
                    Style::default().fg(OK).add_modifier(Modifier::BOLD),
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
    let items = spaced_list_items(items);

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
    state.select(Some(spaced_list_index(
        app.catalog_track_index.min(app.catalog_tracks.len() - 1),
    )));
    frame.render_stateful_widget(list, area, &mut state);
}

pub(super) fn draw_mv_qualities(frame: &mut Frame, area: Rect, app: &App) {
    let qualities = app
        .selected_mv
        .as_ref()
        .map(|detail| detail.qualities.as_slice())
        .unwrap_or(&[]);
    let title = format!(
        "清晰度  {} 档 · j/k 选择 · Enter 系统播放器{}",
        qualities.len(),
        if app.mv_playing { "  …" } else { "" }
    );
    let block = focused_block(title, true);

    if qualities.is_empty() {
        let hint = if app.catalog_detail_loading {
            format!("{} 正在加载清晰度…", spinner(app.tick_count))
        } else {
            "上游没有返回清晰度列表".to_string()
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(hint, Style::default().fg(DIM))))
                .block(block)
                .alignment(Alignment::Center),
            area,
        );
        return;
    }

    let items: Vec<ListItem> = qualities
        .iter()
        .enumerate()
        .map(|(index, quality)| {
            let size = quality
                .size
                .map(|bytes| format!(" · {}", format_bytes(bytes)))
                .unwrap_or_default();
            ListItem::new(vec![
                Line::from(vec![
                    Span::styled(format!("{index:>2} "), Style::default().fg(DIM)),
                    Span::styled(
                        format!("{:>4}P", quality.br),
                        Style::default()
                            .fg(Color::White)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        if quality.br >= 1080 { "  高清" } else { "" },
                        Style::default().fg(OK),
                    ),
                ]),
                Line::from(vec![
                    Span::raw("   "),
                    Span::styled(size, Style::default().fg(DIM)),
                ]),
            ])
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
    state.select(Some(app.mv_quality_index.min(qualities.len() - 1)));
    frame.render_stateful_widget(list, area, &mut state);
}

pub(super) fn draw_catalog_albums(frame: &mut Frame, area: Rect, app: &App) {
    let albums = app
        .selected_artist
        .as_ref()
        .map(|artist| artist.albums.as_slice())
        .unwrap_or(&[]);
    let title = format!(
        "热门专辑  {} 张{} · Enter 打开 · Tab 歌曲",
        albums.len(),
        if app.catalog_detail_loading {
            "  …"
        } else {
            ""
        }
    );
    let block = focused_block(title, true);

    if albums.is_empty() {
        let hint = if app.catalog_detail_loading {
            format!("{} 正在加载专辑…", spinner(app.tick_count))
        } else {
            "没有热门专辑".to_string()
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(hint, Style::default().fg(DIM))))
                .block(block)
                .alignment(Alignment::Center),
            area,
        );
        return;
    }

    let items: Vec<ListItem> = albums
        .iter()
        .enumerate()
        .map(|(index, album)| {
            let first = Line::from(vec![
                Span::styled(format!("{index:>2} "), Style::default().fg(DIM)),
                Span::styled("◎ ", Style::default().fg(platform_color(album.source))),
                Span::styled(
                    album.title.clone(),
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
            ]);
            let count = album
                .song_count
                .map(|count| format!(" · {count} 首"))
                .unwrap_or_default();
            let second = Line::from(vec![
                Span::raw("   "),
                Span::styled(
                    album
                        .artists
                        .iter()
                        .map(|artist| artist.name.as_str())
                        .collect::<Vec<_>>()
                        .join("/"),
                    Style::default().fg(Color::Gray),
                ),
                Span::styled(
                    format!(
                        "{count} · [{}] · id {}",
                        short_platform(album.source),
                        album.album_id
                    ),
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
    state.select(Some(app.catalog_album_index.min(albums.len() - 1)));
    frame.render_stateful_widget(list, area, &mut state);
}

pub(super) fn summary_lines(text: &str, max_lines: usize, max_chars: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if lines.len() >= max_lines {
            lines.push(Line::from(Span::styled("…", Style::default().fg(DIM))));
            break;
        }
        lines.push(Line::from(Span::styled(
            truncate_chars(line, max_chars),
            Style::default().fg(Color::Gray),
        )));
    }
    lines
}

pub(super) fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

pub(super) fn format_date_ms(ms: u64) -> String {
    let seconds = (ms / 1000).saturating_add(8 * 3600);
    let days = (seconds / 86_400) as i64;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    format!("{year:04}-{month:02}-{day:02}")
}
