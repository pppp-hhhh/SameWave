//! 跨视图共用的小组件、格式化与平台样式。

use super::*;

pub(super) fn focused_block(title: String, focused: bool) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(if focused { ACCENT } else { DIM }))
        .title(title)
}

pub(super) fn login_status_style(status: &str) -> Style {
    if status.contains("已扫码") || status.contains("确认") {
        Style::default().fg(OK).add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(Color::White)
            .add_modifier(Modifier::BOLD)
    }
}

pub(super) fn status_lines(text: &str) -> Vec<Line<'static>> {
    vec![
        Line::from(""),
        Line::from(Span::styled(text.to_string(), Style::default().fg(DIM))),
    ]
}

/// 在两行曲目条目之间插入一条空白行；空白行作为独立列表项，不参与选中高亮。
pub(super) fn spaced_list_items(items: Vec<ListItem<'static>>) -> Vec<ListItem<'static>> {
    let len = items.len();
    let mut spaced = Vec::with_capacity(len.saturating_mul(2).saturating_sub(1));
    for (index, item) in items.into_iter().enumerate() {
        spaced.push(item);
        if index + 1 < len {
            spaced.push(ListItem::new(Line::from("")));
        }
    }
    spaced
}

/// 把曲目下标映射到带空白间隔的列表项下标。
pub(super) const fn spaced_list_index(index: usize) -> usize {
    index.saturating_mul(2)
}

pub(super) fn help_line(text: &str) -> Line<'static> {
    Line::from(Span::styled(
        text.to_string(),
        Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
    ))
}

/// 按键高亮：黑字 + 黄色背景，帮助页、底部提示与行内提示共用。
pub(super) fn key_style() -> Style {
    Style::default()
        .fg(Color::Black)
        .bg(WARN)
        .add_modifier(Modifier::BOLD)
}

pub(super) fn key_span(key: &str) -> Span<'static> {
    Span::styled(key.to_string(), key_style())
}

/// 带左右内边距的按键徽标。
pub(super) fn key_badge(key: &str) -> Span<'static> {
    Span::styled(format!(" {key} "), key_style())
}

pub(super) fn help_item(key: &str, text: &str) -> Line<'static> {
    let badge = key_badge(key);
    let pad = 18usize.saturating_sub(badge.content.chars().count());
    Line::from(vec![
        badge,
        Span::raw(" ".repeat(pad)),
        Span::styled(text.to_string(), Style::default().fg(Color::Gray)),
    ])
}

/// 结构化快捷键提示：按键高亮，说明保持暗色。
pub(super) fn hint_line(items: &[(&str, &str)]) -> Line<'static> {
    let mut spans = Vec::new();
    for (index, (key, label)) in items.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(key_span(key));
        spans.push(Span::raw(" "));
        spans.push(Span::styled((*label).to_string(), Style::default().fg(DIM)));
    }
    Line::from(spans)
}

/// 行内提示标记：`{Enter}` 渲染成高亮按键，其余文本使用 `base` 样式。
pub(super) fn hint_text_styled(text: &str, base: Style) -> Line<'static> {
    let mut spans = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        if start > 0 {
            spans.push(Span::styled(rest[..start].to_string(), base));
        }
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            spans.push(Span::styled(rest[start..].to_string(), base));
            rest = "";
            break;
        };
        spans.push(key_span(&after[..end]));
        rest = &after[end + 1..];
    }
    if !rest.is_empty() {
        spans.push(Span::styled(rest.to_string(), base));
    }
    Line::from(spans)
}

pub(super) fn hint_text(text: &str) -> Line<'static> {
    hint_text_styled(text, Style::default().fg(DIM))
}

pub(super) fn status_span(app: &App, id: PlatformId) -> Span<'static> {
    let name = short_platform(id);
    if let Some(status) = app.statuses.get(&id) {
        return match status {
            PlatformStatus::LoggedIn { account, vip } => Span::styled(
                format!("{name} ✓ {account}{}", if *vip { " VIP" } else { "" }),
                Style::default().fg(OK),
            ),
            PlatformStatus::LoggedOut => {
                Span::styled(format!("{name} 未登录"), Style::default().fg(WARN))
            }
            PlatformStatus::Expired => {
                Span::styled(format!("{name} 已过期"), Style::default().fg(BAD))
            }
        };
    }
    if app.status_errors.contains_key(&id) {
        Span::styled(format!("{name} 查询失败"), Style::default().fg(BAD))
    } else {
        Span::styled(format!("{name} 查询中"), Style::default().fg(DIM))
    }
}

pub(super) fn mode_text(app: &App) -> String {
    app.order
        .iter()
        .filter(|id| app.platforms.contains_key(id))
        .map(|id| match id {
            PlatformId::Netease => "网易云 网页版",
            PlatformId::Kugou => "酷狗",
            PlatformId::QQ => "QQ Web",
            PlatformId::Local => "本地音乐",
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

pub(super) fn playlist_view_label(view: PlaylistBrowser) -> &'static str {
    match view {
        PlaylistBrowser::Search => "歌单搜索",
        PlaylistBrowser::Mine => "我的歌单",
        PlaylistBrowser::Square => "歌单广场",
        PlaylistBrowser::Toplist => "官方榜单",
        PlaylistBrowser::Detail => "歌单详情",
        PlaylistBrowser::Hidden => "歌单",
    }
}

pub(super) fn track_view_label(view: TrackBrowser) -> &'static str {
    match view {
        TrackBrowser::Daily => "每日推荐",
        TrackBrowser::Liked => "我喜欢的音乐",
        TrackBrowser::Hidden => "账号曲目",
    }
}

pub(super) fn short_platform(id: PlatformId) -> &'static str {
    match id {
        PlatformId::Netease => "网易云",
        PlatformId::Kugou => "酷狗",
        PlatformId::QQ => "QQ",
        PlatformId::Local => "本地",
    }
}

pub(super) fn platform_color(id: PlatformId) -> Color {
    match id {
        PlatformId::Netease => Color::Red,
        PlatformId::Kugou => Color::Blue,
        PlatformId::QQ => Color::Green,
        PlatformId::Local => Color::Yellow,
    }
}

pub(super) fn spinner(tick: u64) -> &'static str {
    SPINNER[(tick as usize / 2) % SPINNER.len()]
}

pub(super) fn format_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub(super) fn format_duration_secs(seconds: u32) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub(super) fn compact_count(count: u64) -> String {
    if count >= 10_000 {
        format!("{:.1}万", count as f64 / 10_000.0)
    } else {
        count.to_string()
    }
}

pub(super) fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub(super) fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vertical = Layout::vertical([
        Constraint::Percentage((100 - percent_y) / 2),
        Constraint::Percentage(percent_y),
        Constraint::Percentage((100 - percent_y) / 2),
    ])
    .split(area);
    Layout::horizontal([
        Constraint::Percentage((100 - percent_x) / 2),
        Constraint::Percentage(percent_x),
        Constraint::Percentage((100 - percent_x) / 2),
    ])
    .split(vertical[1])[1]
}
