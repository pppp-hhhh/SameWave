use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, FontWeight, ImageSource, IntoElement, ObjectFit, ParentElement, Styled,
    TimedTransformation, Transformation, div, img, px, radians, svg,
};
use music_core::{Availability, Track};

use crate::model::{NowArtwork, NowTab};
use crate::theme;

pub(super) fn now_heading(
    track: Option<&Track>,
    target: Option<&Track>,
    availability: Option<&Availability>,
) -> AnyElement {
    let (from, title, artist) = match track {
        Some(track) => {
            let from = track
                .album
                .as_deref()
                .filter(|album| !album.trim().is_empty())
                .map(|album| format!("来自《{album}》"))
                .unwrap_or_else(|| format!("来自{}", track.source.display_name()));
            (from, track.title.clone(), track.artist_names())
        }
        None => (
            "等待播放".into(),
            "还没有在播放".into(),
            "从搜索、歌单或本地库开始".into(),
        ),
    };
    let mut heading = div()
        .w_full()
        .flex_none()
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme::text().opacity(0.66))
                .child(from),
        )
        .child(
            div()
                .mt(px(8.))
                .text_size(px(40.))
                .line_height(px(46.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::text())
                .child(title),
        )
        .child(
            div()
                .mt(px(6.))
                .text_size(px(14.))
                .text_color(theme::text().opacity(0.68))
                .child(artist),
        )
        .child(
            div()
                .mt(px(18.))
                .w(px(44.))
                .h(px(2.))
                .rounded(px(2.))
                .bg(theme::text().opacity(0.32)),
        );

    if let (Some(target), Some(track)) = (target, track) {
        if target.source != track.source {
            heading = heading.child(
                div().mt(px(12.)).flex().items_center().gap(px(7.)).child(
                    div()
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text().opacity(0.76))
                        .child(format!(
                            "原曲 {} → 换源 {}",
                            target.source.display_name(),
                            track.source.display_name()
                        )),
                ),
            );
        }
    }
    match availability {
        Some(Availability::Preview { seconds }) => {
            heading = heading.child(
                div()
                    .mt(px(8.))
                    .text_size(px(11.))
                    .text_color(theme::text().opacity(0.6))
                    .child(format!("平台仅返回 {seconds} 秒试听片段")),
            );
        }
        Some(Availability::NeedsAccount { hint }) => {
            heading = heading.child(
                div()
                    .mt(px(8.))
                    .text_size(px(11.))
                    .line_height(px(17.))
                    .text_color(theme::text().opacity(0.66))
                    .child(format!("需要账号权限：{hint}")),
            );
        }
        Some(Availability::Unavailable { reason }) => {
            heading = heading.child(
                div()
                    .mt(px(8.))
                    .text_size(px(11.))
                    .line_height(px(17.))
                    .text_color(theme::text().opacity(0.66))
                    .child(format!("不可播：{reason}")),
            );
        }
        _ => {}
    }
    heading.into_any_element()
}

pub(super) fn cover_panel(
    track: Option<&Track>,
    seed: &str,
    artwork: &NowArtwork,
    size: f32,
    playing: bool,
) -> AnyElement {
    if let Some(vinyl) = artwork.vinyl.as_ref() {
        let disc = svg().data(vinyl).size(px(size));
        let disc = if playing {
            disc.with_timed_transformation(
                TimedTransformation::rotation(
                    Duration::from_millis(1_800),
                    Transformation::default(),
                )
                .with_max_fps(60.),
            )
        } else {
            disc.with_transformation(Transformation::rotate(radians(0.32)))
        };
        return div()
            .size(px(size))
            .flex_none()
            .rounded_full()
            .shadow_lg()
            .child(disc)
            .into_any_element();
    }

    if let Some(image) = artwork.image.as_ref() {
        return div()
            .size(px(size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(
                img(ImageSource::Render(image.clone()))
                    .size(px(size))
                    .object_fit(ObjectFit::Contain),
            )
            .into_any_element();
    }

    let (from, to) = theme::cover_colors(seed);
    let title = track
        .map(|track| track.title.clone())
        .unwrap_or_else(|| "合源".into());
    let album = track
        .and_then(|track| track.album.clone())
        .filter(|album| !album.trim().is_empty());
    div()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .overflow_hidden()
        .bg(theme::gradient(150., from, to))
        .shadow_lg()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(px(size * 0.42))
                .rounded_full()
                .bg(theme::bg().opacity(0.84))
                .border_1()
                .border_color(theme::text().opacity(0.12))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(4.))
                .child(
                    div()
                        .max_w(px(size * 0.3))
                        .text_size(px(24.))
                        .line_height(px(28.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::text().opacity(0.88))
                        .child(title),
                )
                .when_some(album, |block, album| {
                    block.child(
                        div()
                            .max_w(px(size * 0.28))
                            .text_size(px(11.))
                            .line_height(px(15.))
                            .text_color(theme::text().opacity(0.5))
                            .child(album),
                    )
                })
                .child(div().mt(px(6.)).size(px(7.)).rounded_full().bg(theme::bg())),
        )
        .into_any_element()
}

pub(super) fn now_tab_button(
    tab: NowTab,
    label: &'static str,
    active: bool,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .h(px(38.))
        .px(px(18.))
        .rounded_full()
        .flex()
        .items_center()
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .bg(if active {
            theme::text()
        } else {
            theme::text().opacity(0.14)
        })
        .text_color(if active { theme::bg() } else { theme::text() })
        .cursor_pointer()
        .hover(move |style| {
            if active {
                style.opacity(0.9)
            } else {
                style.bg(theme::text().opacity(0.22))
            }
        })
        .id(format!("now-tab-{tab:?}"))
        .on_click(handler)
        .child(label)
        .into_any_element()
}
