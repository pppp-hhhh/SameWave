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

/// 单个字符在终端中的显示宽度：CJK 汉字、假名、全角符号与 emoji 占 2 列。
///
/// 实现与 `TextInput` 的光标定位共用同一份宽度判定，避免两处口径漂移。
pub(super) use crate::tui::app::{char_width as char_display_width, text_width as display_width};
// 视图标签与字节格式化只保留 app 层一份，避免同一句文案两处维护。
pub(super) use crate::tui::app::{format_bytes, playlist_view_label, track_view_label};

/// 按显示宽度截断；超宽时留一格放省略号，避免裁在半个汉字上。
pub(super) fn truncate_display(text: &str, max: usize) -> String {
    if display_width(text) <= max {
        return text.to_string();
    }
    let budget = max.saturating_sub(1);
    let mut out = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let width = char_display_width(ch);
        if used + width > budget {
            break;
        }
        out.push(ch);
        used += width;
    }
    out.push('…');
    out
}

/// 把一行按显示宽度硬切成多行，保留每个 span 的样式。
///
/// 帮助页需要精确的行数才能做滚动，因此先把内容切成最终显示行，
/// 再交给 `Paragraph` 渲染（不再依赖它自己的 `wrap`）。
pub(super) fn wrap_line(line: Line<'static>, width: usize) -> Vec<Line<'static>> {
    if width == 0 {
        return vec![line];
    }
    let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new()];
    let mut column = 0usize;
    for span in line.spans {
        let style = span.style;
        let mut chunk = String::new();
        for ch in span.content.chars() {
            let char_width = char_display_width(ch);
            if column > 0 && column + char_width > width {
                if !chunk.is_empty() {
                    rows.last_mut()
                        .expect("至少存在一行")
                        .push(Span::styled(std::mem::take(&mut chunk), style));
                }
                rows.push(Vec::new());
                column = 0;
            }
            chunk.push(ch);
            column += char_width;
        }
        if !chunk.is_empty() {
            rows.last_mut()
                .expect("至少存在一行")
                .push(Span::styled(chunk, style));
        }
    }
    rows.into_iter().map(Line::from).collect()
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
