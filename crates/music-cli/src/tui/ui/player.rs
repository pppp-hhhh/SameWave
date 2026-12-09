//! 正在播放、歌词与底部状态。

use super::*;

/// 正在播放面板的内容行；没有播放时返回占位提示。
fn now_playing_lines(app: &App) -> Vec<Line<'static>> {
    let Some(now) = app.now_playing.as_ref() else {
        return vec![
            Line::from(""),
            Line::from(Span::styled(
                "还没有开始播放",
                Style::default().fg(Color::Gray),
            )),
            hint_text("按 {/} 搜索，{Enter} 播放，{a} 加入队列"),
        ];
    };

    let state = app.snapshot.state;
    let icon = match state {
        PlaybackState::Playing => "▶",
        PlaybackState::Paused => "⏸",
        PlaybackState::Loading => "…",
        PlaybackState::Finished => "■",
        PlaybackState::Error => "!",
        PlaybackState::Idle => "·",
    };

    let album = now.track.album.clone().unwrap_or_else(|| "未知专辑".into());
    let availability = now
        .availability
        .as_ref()
        .map(|value| value.describe())
        .unwrap_or_else(|| {
            if app.is_restored() {
                "上次播放位置".into()
            } else {
                "探测中".into()
            }
        });
    let mut third = vec![
        Span::styled(
            format!("[{}] ", short_platform(now.track.source)),
            Style::default().fg(platform_color(now.track.source)),
        ),
        Span::styled(
            format!("{} · {}", app.quality, availability),
            Style::default().fg(Color::Gray),
        ),
    ];
    if app.snapshot.simulated {
        third.push(Span::styled(
            " · 降级进度",
            Style::default().fg(WARN).add_modifier(Modifier::BOLD),
        ));
    }

    let mut lines = vec![
        Line::from(vec![
            Span::styled(
                format!("{icon} "),
                Style::default().fg(OK).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                now.track.title.clone(),
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(now.track.artist_names(), Style::default().fg(Color::Gray)),
            Span::styled(format!(" · {album}"), Style::default().fg(DIM)),
        ]),
        Line::from(third),
    ];

    if let Some(note) = now.note.as_deref() {
        lines.push(Line::from(Span::styled(
            note.to_string(),
            Style::default().fg(ACCENT),
        )));
    }
    if let Some(warning) = app.snapshot.warning.as_deref() {
        lines.push(Line::from(Span::styled(
            warning.to_string(),
            Style::default().fg(WARN),
        )));
    }
    if let Some(error) = app.snapshot.error.as_deref() {
        lines.push(Line::from(Span::styled(
            error.to_string(),
            Style::default().fg(BAD),
        )));
    }
    if app.preparing {
        lines.push(Line::from(Span::styled(
            "正在探测版权并解析直链…",
            Style::default().fg(DIM),
        )));
    }
    lines
}

/// 正在播放面板需要的高度：按内容换行后的行数 + 边框，且给歌词留出 3 行。
pub(super) fn now_playing_height(area: Rect, app: &App) -> u16 {
    let inner_width = usize::from(area.width.saturating_sub(2));
    let rows: usize = now_playing_lines(app)
        .into_iter()
        .map(|line| wrap_line(line, inner_width).len())
        .sum();
    let max = area.height.saturating_sub(3).max(4);
    u16::try_from(rows)
        .unwrap_or(u16::MAX)
        .saturating_add(2)
        .clamp(4, max)
}

pub(super) fn draw_now_playing(frame: &mut Frame, area: Rect, app: &App) {
    let title = if app.preparing {
        format!("正在播放  {} 换源中…", spinner(app.tick_count))
    } else {
        "正在播放".to_string()
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(DIM))
        .title(title);

    // 先按显示宽度切行，行数和 `now_playing_height` 的计算口径才一致。
    let inner_width = usize::from(area.width.saturating_sub(2));
    let rows: Vec<Line<'static>> = now_playing_lines(app)
        .into_iter()
        .flat_map(|line| wrap_line(line, inner_width))
        .collect();
    let alignment = if app.now_playing.is_some() {
        Alignment::Left
    } else {
        Alignment::Center
    };
    frame.render_widget(
        Paragraph::new(Text::from(rows))
            .block(block)
            .alignment(alignment),
        area,
    );
}

pub(super) fn draw_lyrics(frame: &mut Frame, area: Rect, app: &App) {
    let offset = match &app.lyrics {
        LyricsState::Ready(cursor) => cursor.offset_ms(),
        _ => 0,
    };
    let title = if matches!(app.lyrics, LyricsState::Ready(_)) {
        format!("歌词  偏移 {:+.1}s  [,/.] 校正", offset as f32 / 1000.0)
    } else {
        "歌词".to_string()
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(DIM))
        .title(title);

    let lines = match &app.lyrics {
        LyricsState::None => status_lines("暂无歌词"),
        LyricsState::Loading => vec![Line::from(Span::styled(
            format!("{} 歌词加载中…", spinner(app.tick_count)),
            Style::default().fg(DIM),
        ))],
        LyricsState::Empty => status_lines("该曲暂无歌词"),
        LyricsState::Unsupported => status_lines("该平台歌词接口尚未接入"),
        LyricsState::Failed(error) => vec![Line::from(Span::styled(
            format!("歌词获取失败: {error}"),
            Style::default().fg(BAD),
        ))],
        LyricsState::Ready(cursor) if cursor.is_empty() => status_lines("该曲暂无歌词"),
        LyricsState::Ready(cursor) => lyric_window(
            cursor,
            app.snapshot.position,
            area.height.saturating_sub(2),
            area.width.saturating_sub(2),
        ),
    };

    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(block)
            .alignment(Alignment::Center),
        area,
    );
}

pub(super) fn lyric_window(
    cursor: &music_player::lyric_sync::LyricCursor,
    position: Duration,
    height: u16,
    width: u16,
) -> Vec<Line<'static>> {
    let lyric = cursor.lyric();
    let current = cursor.line_index_at(position);
    let available = usize::from(height.max(1));
    let intro_rows = usize::from(current.is_none());
    let translated_rows = current
        .and_then(|index| lyric.translated.get(index))
        .filter(|line| !line.text.trim().is_empty())
        .map(|_| 1)
        .unwrap_or(0);
    let window_size = available
        .saturating_sub(intro_rows + translated_rows)
        .max(1);
    let mut start = current
        .unwrap_or(0)
        .saturating_sub(window_size.saturating_sub(1) / 2);
    if start + window_size > lyric.lines.len() {
        start = lyric.lines.len().saturating_sub(window_size);
    }
    let end = (start + window_size).min(lyric.lines.len());

    let width = usize::from(width.max(1));
    let mut lines = Vec::new();
    let mut used = 0usize;
    // 逐行按显示宽度展开并计数：长歌词或译文换行后仍不能超出可视高度，
    // 否则底部行会被裁掉。
    let push = |line: Line<'static>, lines: &mut Vec<Line<'static>>, used: &mut usize| {
        for row in wrap_line(line, width) {
            if *used >= available {
                return;
            }
            *used += 1;
            lines.push(row);
        }
    };
    if current.is_none() {
        push(
            Line::from(Span::styled("… 前奏 …", Style::default().fg(DIM))),
            &mut lines,
            &mut used,
        );
    }
    for index in start..end {
        let Some(line) = lyric.lines.get(index) else {
            continue;
        };
        if used >= available {
            break;
        }
        let is_current = current == Some(index);
        let style = if is_current {
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        };
        push(
            Line::from(Span::styled(
                format!("{}{}", if is_current { "▶ " } else { "" }, line.text),
                style,
            )),
            &mut lines,
            &mut used,
        );
        if is_current {
            if let Some(translated) = lyric.translated.get(index) {
                if !translated.text.trim().is_empty() {
                    push(
                        Line::from(Span::styled(
                            translated.text.clone(),
                            Style::default().fg(DIM),
                        )),
                        &mut lines,
                        &mut used,
                    );
                }
            }
        }
    }
    lines
}

pub(super) fn draw_progress(frame: &mut Frame, area: Rect, app: &App) {
    let duration = app.snapshot.duration;
    let position = app.snapshot.position.min(duration);
    let ratio = if duration.is_zero() {
        0.0
    } else {
        (position.as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0)
    };
    let state = app.snapshot.state.label();
    let title = if app.snapshot.simulated {
        "播放进度 · 降级"
    } else {
        "播放进度"
    };
    let label = format!(
        "{} / {}   {}   {}%",
        format_duration(position),
        format_duration(duration),
        state,
        (ratio * 100.0).round() as u32
    );
    let gauge = Gauge::default()
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(DIM))
                .title(title),
        )
        .gauge_style(
            Style::default()
                .fg(if app.snapshot.simulated { WARN } else { ACCENT })
                .bg(Color::Rgb(30, 30, 30)),
        )
        .ratio(ratio)
        .label(label);
    frame.render_widget(gauge, area);
}

pub(super) fn draw_footer(frame: &mut Frame, area: Rect, app: &App) {
    let capabilities = app.capabilities_for(app.playlist_platform);
    let mut hints = vec![("/", "统一搜索"), ("F", "本地"), ("V", "MV"), ("p", "歌单")];
    if capabilities.my_playlists {
        hints.push(("m", "我的"));
    }
    if capabilities.playlist_square {
        hints.push(("f", "广场"));
    }
    if capabilities.toplist {
        hints.push(("t", "榜单"));
    }
    if capabilities.daily_recommendations {
        hints.push(("y", "每日"));
    }
    if capabilities.liked_songs {
        hints.push(("H", "喜欢"));
    }
    if capabilities.liked_write {
        hints.push(("L", "红心"));
    }
    hints.push(("c", "作用域"));
    let hints1 = hint_line(&hints);
    let hints2 = hint_line(&[
        ("Enter", "播放/详情"),
        ("n/b", "切歌"),
        ("[ ]", "结果列"),
        ("Tab", "搜索↔队列"),
        ("l", "登录"),
        ("s/R", "循环"),
        ("+/-", "音量"),
        ("?", "帮助"),
        ("q", "退出"),
    ]);
    let status = if let Some(error) = app.error.as_deref() {
        Line::from(Span::styled(format!("! {error}"), Style::default().fg(BAD)))
    } else if app.local_scanning {
        Line::from(Span::styled(
            format!(
                "{} 正在扫描本地文件夹 {}…",
                spinner(app.tick_count),
                app.local_scan_root
                    .as_deref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_default()
            ),
            Style::default().fg(ACCENT),
        ))
    } else if app.search_loading {
        Line::from(Span::styled(
            format!("{} 搜索中…", spinner(app.tick_count)),
            Style::default().fg(ACCENT),
        ))
    } else if app.catalog_loading {
        Line::from(Span::styled(
            format!("{} 正在搜索专辑 / 歌手 / MV…", spinner(app.tick_count)),
            Style::default().fg(ACCENT),
        ))
    } else if app.catalog_detail_loading {
        Line::from(Span::styled(
            format!("{} 正在加载专辑 / 歌手 / MV 详情…", spinner(app.tick_count)),
            Style::default().fg(ACCENT),
        ))
    } else if app.mv_playing {
        Line::from(Span::styled(
            format!("{} 正在获取 MV 直链…", spinner(app.tick_count)),
            Style::default().fg(ACCENT),
        ))
    } else if app.preparing {
        Line::from(Span::styled(
            format!("{} 换源中…", spinner(app.tick_count)),
            Style::default().fg(ACCENT),
        ))
    } else if app.track_list_loading {
        Line::from(Span::styled(
            format!("{} 正在加载账号曲目…", spinner(app.tick_count)),
            Style::default().fg(ACCENT),
        ))
    } else if app.track_like_running {
        Line::from(Span::styled(
            format!("{} 正在更新红心…", spinner(app.tick_count)),
            Style::default().fg(ACCENT),
        ))
    } else if app.playlist_action_running {
        Line::from(Span::styled(
            format!("{} 正在提交歌单操作…", spinner(app.tick_count)),
            Style::default().fg(ACCENT),
        ))
    } else {
        let log = app.logs.last().map(String::as_str).unwrap_or("就绪");
        Line::from(vec![
            Span::styled(log.to_string(), Style::default().fg(Color::Gray)),
            Span::styled(
                format!(
                    "   音量 {}% · {} · 随机{}",
                    (app.snapshot.volume * 100.0).round() as u32,
                    app.queue.repeat().label(),
                    if app.queue.shuffle() { "开" } else { "关" }
                ),
                Style::default().fg(DIM),
            ),
        ])
    };

    // 矮终端里底部只剩一两行时，优先保住状态行与第二排常用键。
    let mut footer_lines = Vec::with_capacity(3);
    if area.height >= 3 {
        footer_lines.push(hints1);
    }
    if area.height >= 2 {
        footer_lines.push(hints2);
    }
    footer_lines.push(status);
    frame.render_widget(Paragraph::new(footer_lines), area);
}

pub(super) fn draw_help(frame: &mut Frame, area: Rect, app: &App) {
    // 帮助内容远高于一屏；用近乎全屏的面板，既少露底层文字，也少占一屏的滚动。
    let area = centered_rect(96, 100, area);
    frame.render_widget(Clear, area);
    let playlist_platform = app.playlist_platform.display_name();
    let capabilities = app.capabilities_for(app.playlist_platform);
    let mut playlist_keys = Vec::new();
    if capabilities.my_playlists {
        playlist_keys.push("m 我的");
    }
    if capabilities.playlist_square {
        playlist_keys.push("f 广场");
    }
    if capabilities.toplist {
        playlist_keys.push("t 榜单");
    }
    playlist_keys.push(if capabilities.playlist_write {
        "写操作已接入"
    } else {
        "只读"
    });
    let playlist_keys = playlist_keys.join(" / ");
    let playlist_hint = format!("{playlist_platform} · 作用域 {}", app.scope_label(),);
    let lines = vec![
        help_line("搜索与浏览"),
        help_item("/", "统一搜索歌曲 / 专辑 / 歌手；Enter 搜索"),
        help_item("Enter 结果", "歌曲开始播放；专辑 / 歌手打开详情"),
        help_item("曲 / 辑 / 人", "统一结果中的歌曲 / 专辑 / 歌手标记"),
        help_item("p", &format!("搜索{playlist_platform}歌单")),
        help_item("y / H", "每日推荐 / 我喜欢的音乐"),
        help_item("Tab / 1 / 2", "切换搜索结果与播放队列"),
        help_item(
            "c",
            "切换全局平台作用域（全部 / 网易云 / 酷狗 / QQ）；--only 时锁定",
        ),
        help_item("[ / ]", "全部平台时切换搜索结果列"),
        help_item("三列结果", "网易云 / 酷狗 / QQ 分列展示，各自记住选择位置"),
        help_item("j / k / ↑ / ↓", "移动选择"),
        help_line("专辑 / 歌手 / MV 详情"),
        help_item("V", "单独搜索 MV；专辑 / 歌手从统一搜索结果打开"),
        help_item("Enter", "打开详情；播放曲目、打开热门专辑或播放 MV"),
        help_item("j / k", "选择专辑、歌手、MV、曲目、热门专辑或清晰度"),
        help_item("Tab", "歌手详情中切换热门歌曲 / 热门专辑"),
        help_item("MV Enter", "取真实 mp4 直链并调起系统播放器"),
        help_item("a", "把热门歌曲加入播放队列"),
        help_item("u", "刷新当前专辑/歌手/MV 搜索或详情"),
        help_item("Esc", "热门专辑返回歌手；其余返回结果；再开关闭浏览"),
        help_line("账号曲目"),
        help_item("y / H", "打开每日推荐 / 我喜欢的音乐"),
        help_item("L", "搜索结果、歌单曲目或播放队列中切换选中曲目的红心"),
        help_item("u", "刷新当前账号曲目列表"),
        help_item("Enter / a", "播放 / 加入播放队列"),
        help_item("Esc", "关闭账号曲目浏览"),
        help_line("本地音乐"),
        help_item("F / o", "打开本地库 / 选择并扫描音乐文件夹"),
        help_item("/ / u", "按标题、歌手、专辑或路径过滤 / 重新读取索引"),
        help_item("Enter / a / Esc", "直接读盘播放 / 加入队列 / 关闭"),
        help_item(
            "目录选择",
            "Enter 进入 · Space 扫描选中 · s 扫描当前 · h 上一级",
        ),
        help_line("歌单浏览"),
        help_item("平台", &playlist_hint),
        help_item("p", "打开歌单搜索；Enter 搜索"),
        help_item("m / f / t", &playlist_keys),
        help_item("u", "刷新当前歌单列表或详情"),
        help_item("Enter", "歌单结果中打开详情；详情中直接播放"),
        help_item("j / k", "选择歌单或曲目"),
        help_item("a", "歌单列表直接整单追加；详情中把选中曲目加入队列"),
        help_item("Ctrl+A", "歌单详情中把整张歌单追加到播放队列"),
        help_item("Ctrl+R", "歌单列表/详情中用整张歌单替换播放队列"),
        help_item("d / Delete", "仅用于播放队列移除选中项"),
        help_item("Tab", "切换搜索结果与播放队列"),
        help_item("Esc", "详情返回来源列表；再按关闭歌单浏览"),
        help_line("歌单管理"),
        help_item("N / P", "新建公开 / 私密歌单"),
        help_item("e / i / T", "改名 / 改描述 / 改标签（仅自己的歌单）"),
        help_item("A / x", "添加歌曲 / 移除选中曲目（仅自己的歌单）"),
        help_item("S", "收藏 / 取消收藏当前歌单"),
        help_item("D", "删除当前歌单（仅自己的歌单，输入 yes 确认）"),
        help_line("播放"),
        help_item("Enter", "播放选中歌曲（自动探测版权、必要时换源）"),
        help_item("a", "把选中的歌曲结果加入队列"),
        help_item("d / Delete", "在播放队列中移除选中项"),
        help_item("Space", "暂停 / 继续"),
        help_item("n / b", "下一首 / 上一首"),
        help_item("← / →", "后退 / 前进 5 秒"),
        help_item("+ / -", "调整音量"),
        help_item("r", "重新探测并刷新当前直链"),
        help_item("s / R", "随机播放 / 切换循环模式"),
        help_item("l", "统一登录入口：选择网易云 / 酷狗 / QQ"),
        help_item(
            "登录方式列表",
            "打开入口会自动检测登录态；账号操作可退出登录，浏览器导入会先选择来源",
        ),
        help_item("r / Esc", "扫码弹窗内重新获取 / 取消"),
        help_line("歌词与退出"),
        help_item(", / .", "歌词偏移 -0.5s / +0.5s"),
        help_item("q / Ctrl+C", "退出播放器"),
        Line::from(""),
        Line::from(Span::styled(
            "无音频设备时使用降级时间轴；真实直链会下载到内存后解码，不落盘。",
            Style::default().fg(DIM),
        )),
    ];
    // 先按显示宽度切成最终显示行，行数才是准确的；滚动偏移依赖它。
    let inner_width = usize::from(area.width.saturating_sub(2));
    let rows: Vec<Line<'static>> = lines
        .into_iter()
        .flat_map(|line| wrap_line(line, inner_width))
        .collect();
    let viewport = usize::from(area.height.saturating_sub(2));
    let max_scroll = rows.len().saturating_sub(viewport);
    let scroll = app.help_scroll.min(max_scroll);
    let title = if max_scroll > 0 {
        format!(
            "快捷键  第 {}/{} 行 · j/k 滚动  (? 或 Esc 关闭)",
            scroll + 1,
            rows.len()
        )
    } else {
        "快捷键  (? 或 Esc 关闭)".to_string()
    };
    frame.render_widget(
        Paragraph::new(Text::from(rows))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(ACCENT))
                    .title(title),
            )
            .style(Style::default().bg(Color::Black))
            .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0)),
        area,
    );
}
