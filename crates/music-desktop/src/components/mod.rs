//! 桌面端共享的小部件。

pub mod cover;
pub mod playbar;
pub mod rail;
pub mod row;

pub use row::wave_indicator;

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::{Div, FontWeight, ParentElement, Styled, div, px};
use music_core::{PlatformId, Track};
use std::time::Duration;

use crate::theme;

pub fn pill() -> Div {
    div()
        .h(px(36.))
        .px(px(18.))
        .rounded(theme::full_radius())
        .bg(theme::text())
        .text_color(theme::bg())
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .flex()
        .items_center()
        .gap(px(7.))
        .cursor_pointer()
        .hover(|style| style.opacity(0.9))
}

pub fn platform_dots(found: [bool; 3]) -> Div {
    let mut row = div().flex().items_center().gap(px(3.));
    for (index, platform) in PlatformId::all().into_iter().enumerate() {
        let active = found.get(index).copied().unwrap_or(false);
        row = row.child(
            div()
                .size(px(18.))
                .flex_none()
                .rounded(px(5.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.))
                .font_weight(FontWeight::BOLD)
                .bg(if active {
                    theme::platform_color(platform)
                } else {
                    theme::text().opacity(0.07)
                })
                .text_color(if active { theme::bg() } else { theme::text_3() })
                .child(theme::platform_short(platform)),
        );
    }
    row
}

pub fn error_banner(message: impl Into<String>) -> Div {
    div()
        .w_full()
        .rounded(theme::radius(theme::R_MD))
        .bg(theme::danger().opacity(0.12))
        .border_1()
        .border_color(theme::danger().opacity(0.25))
        .px(px(16.))
        .py(px(12.))
        .text_size(px(13.))
        .text_color(theme::danger())
        .child(message.into())
}

pub fn loading_block(message: impl Into<String>) -> Div {
    div()
        .w_full()
        .h(px(120.))
        .rounded(theme::radius(theme::R_CARD))
        .bg(theme::surface())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .text_color(theme::text_3())
        .text_size(px(13.))
        .child(Icon::new(IconName::LoaderCircle).size(px(16.)))
        .child(message.into())
}

pub fn empty_state(icon: IconName, title: impl Into<String>, body: impl Into<String>) -> Div {
    div()
        .w_full()
        .py(px(54.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .child(
            div()
                .size(px(52.))
                .rounded(theme::full_radius())
                .bg(theme::surface_2())
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::text_2())
                .child(Icon::new(icon).size(px(21.))),
        )
        .child(
            div()
                .text_size(px(17.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text())
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(460.))
                .text_center()
                .text_size(px(13.))
                .line_height(px(21.))
                .text_color(theme::text_3())
                .child(body.into()),
        )
}

pub fn track_subtitle(track: &Track) -> String {
    match track.album.as_deref().filter(|album| !album.is_empty()) {
        Some(album) => format!("{} · {album}", track.artist_names()),
        None => track.artist_names(),
    }
}

pub fn format_duration(seconds: u32) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub fn format_clock(duration: Duration) -> String {
    let seconds = duration.as_secs();
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub fn format_count(value: usize) -> String {
    let raw = value.to_string();
    let mut out = String::with_capacity(raw.len() + raw.len() / 3);
    for (index, ch) in raw.chars().enumerate() {
        if index > 0 && (raw.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn format_reason(error: &str) -> String {
    error.lines().next().unwrap_or(error).trim().to_string()
}

pub fn divider() -> Div {
    div().h(px(1.)).w_full().bg(theme::line())
}

pub fn text_or_dash(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| "—".into())
}
