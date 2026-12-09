//! 曲目行共用的身份列。

use gpui_kit::{Div, FontWeight, ParentElement, Styled, div, px};
use music_core::Track;

use crate::components::{cover::cover, track_subtitle};
use crate::theme;

pub fn song_identity(track: &Track, cover_size: f32) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .min_w_0()
        .child(cover(
            track.cover_url.as_deref(),
            &track.key(),
            &track.title,
            cover_size,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text())
                        .text_ellipsis()
                        .child(track.title.clone()),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme::text_3())
                        .text_ellipsis()
                        .child(track_subtitle(track)),
                ),
        )
}

pub fn album_cell(track: &Track) -> Div {
    div()
        .min_w_0()
        .text_size(px(13.))
        .text_color(theme::text_3())
        .text_ellipsis()
        .child(crate::components::text_or_dash(track.album.as_deref()))
}

pub fn duration_cell(seconds: u32) -> Div {
    div()
        .min_w_0()
        .text_size(px(13.))
        .text_color(theme::text_3())
        .text_right()
        .child(crate::components::format_duration(seconds))
}

pub fn wave_indicator() -> Div {
    div()
        .w(px(13.))
        .h(px(14.))
        .flex()
        .items_end()
        .gap(px(2.))
        .child(div().w(px(3.)).h(px(7.)).bg(theme::text()).rounded(px(1.)))
        .child(div().w(px(3.)).h(px(14.)).bg(theme::text()).rounded(px(1.)))
        .child(div().w(px(3.)).h(px(5.)).bg(theme::text()).rounded(px(1.)))
}
