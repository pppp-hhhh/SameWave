//! TUI 渲染。

mod catalog;
mod library;
mod login;
mod player;
mod playlist;
mod search;
mod widgets;

use catalog::*;
use library::*;
use login::*;
use player::*;
use playlist::*;
use search::*;
use widgets::*;

use super::app::{
    AccountAction, App, CatalogBrowser, CatalogSection, Focus, LocalBrowser, LoginFieldKind,
    LoginFlow, LoginPickerStage, LoginState, LyricsState, Mode, PlaylistBrowser, TrackBrowser,
};
use music_core::{LoginMethodStatus, PlatformId, PlatformStatus};
use music_player::play::PlaybackState;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{
    Block, Borders, Clear, Gauge, List, ListItem, ListState, Padding, Paragraph, Wrap,
};
use ratatui::Frame;
use std::time::Duration;

const ACCENT: Color = Color::Cyan;
const DIM: Color = Color::DarkGray;
const OK: Color = Color::Green;
const WARN: Color = Color::Yellow;
const BAD: Color = Color::Red;
const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

pub(crate) fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    // 矮终端里固定高度会互相挤压并裁掉内容：按剩余高度依次牺牲底部提示与进度条，
    // 保证头部和主内容区始终可见。
    let footer_height = if area.height >= 18 {
        4
    } else if area.height >= 14 {
        3
    } else if area.height >= 11 {
        2
    } else {
        0
    };
    let progress_height = if area.height >= 11 { 3 } else { 0 };
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(progress_height),
        Constraint::Length(footer_height),
    ])
    .split(area);

    draw_header(frame, chunks[0], app);

    let main = Layout::horizontal([Constraint::Percentage(62), Constraint::Percentage(38)])
        .split(chunks[1]);
    draw_left(frame, main[0], app);
    draw_right(frame, main[1], app);

    if chunks[2].height > 0 {
        draw_progress(frame, chunks[2], app);
    }
    if chunks[3].height > 0 {
        draw_footer(frame, chunks[3], app);
    }

    if app.local_browser == LocalBrowser::DirectoryPicker {
        draw_local_directory_picker(frame, area, app);
    }
    if app.show_help {
        draw_help(frame, area, app);
    }
    if app.mode == Mode::PlaylistManageInput {
        draw_playlist_prompt(frame, area, app);
    }
    if app.login.is_visible() {
        draw_login(frame, area, app);
    }
}
fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let mode_badge = Span::styled(
        " LIVE ",
        Style::default()
            .fg(Color::Black)
            .bg(OK)
            .add_modifier(Modifier::BOLD),
    );

    let mut spans = vec![
        mode_badge,
        Span::raw("  "),
        Span::styled(mode_text(app), Style::default().fg(Color::Gray)),
        Span::styled(
            format!("  作用域 {}", app.scope_label()),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        if app.scope_locked {
            Span::styled(" 锁定", Style::default().fg(DIM))
        } else {
            Span::raw("")
        },
        Span::raw("   "),
    ];
    for (index, id) in app
        .order
        .iter()
        .filter(|id| app.platforms.contains_key(id))
        .enumerate()
    {
        if index > 0 {
            spans.push(Span::styled(" · ", Style::default().fg(DIM)));
        }
        spans.push(status_span(app, *id));
    }
    if app.status_loading {
        spans.push(Span::styled(
            format!("  {} 状态查询中", spinner(app.tick_count)),
            Style::default().fg(DIM),
        ));
    }

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(DIM))
        .title(Span::styled(
            " ♫ SameWave ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(Paragraph::new(Line::from(spans)).block(block), area);
}
fn draw_left(frame: &mut Frame, area: Rect, app: &App) {
    if app.focus == Focus::Queue {
        draw_queue(frame, area, app);
        return;
    }
    if app.track_browser != TrackBrowser::Hidden {
        draw_track_left(frame, area, app);
        return;
    }
    if app.catalog_browser != CatalogBrowser::Hidden || app.mode == Mode::CatalogSearchInput {
        draw_catalog_left(frame, area, app);
        return;
    }
    if app.playlist_browser != PlaylistBrowser::Hidden
        || app.mode == Mode::PlaylistSearchInput
        || app.mode == Mode::PlaylistManageInput
    {
        draw_playlist_left(frame, area, app);
        return;
    }
    if app.local_browser != LocalBrowser::Hidden {
        draw_local_left(frame, area, app);
        return;
    }
    let chunks = Layout::vertical([Constraint::Length(3), Constraint::Min(3)]).split(area);
    draw_search_box(frame, chunks[0], app);
    draw_results(frame, chunks[1], app);
}
fn draw_playlist_left(frame: &mut Frame, area: Rect, app: &App) {
    let chunks = Layout::vertical([Constraint::Length(3), Constraint::Min(3)]).split(area);
    draw_playlist_search_box(frame, chunks[0], app);
    if app.playlist_browser == PlaylistBrowser::Detail && app.mode != Mode::PlaylistSearchInput {
        draw_playlist_detail(frame, chunks[1], app);
    } else {
        draw_playlist_results(frame, chunks[1], app);
    }
}
fn draw_right(frame: &mut Frame, area: Rect, app: &App) {
    // 正在播放面板按实际内容伸缩：固定 8 行遇到长歌名、换源提示和错误信息
    // 叠加时会把后面的行裁掉。
    let now_height = now_playing_height(area, app);
    let chunks = Layout::vertical([Constraint::Length(now_height), Constraint::Min(3)]).split(area);
    draw_now_playing(frame, chunks[0], app);
    draw_lyrics(frame, chunks[1], app);
}

#[cfg(test)]
mod tests;
