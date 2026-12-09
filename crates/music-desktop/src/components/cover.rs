//! 列表封面。
//!
//! 有真实 `cover_url` 且已下载完成时显示图片；缺失、加载中或失败时
//! 继续显示设计渐变占位。

use crate::theme;
use gpui_kit::prelude::StyledImage;
use gpui_kit::{
    AnyElement, FontWeight, ImageSource, IntoElement, ObjectFit, ParentElement, Styled, div, img,
    px,
};

pub fn cover(url: Option<&str>, seed: &str, title: &str, size: f32) -> AnyElement {
    let radius = (size / 4.8).clamp(7., 20.);
    cover_sized(url, seed, title, size, size, radius)
}

pub fn round_cover(url: Option<&str>, seed: &str, title: &str, size: f32) -> AnyElement {
    cover_sized(url, seed, title, size, size, size / 2.)
}

pub fn cover_rect(
    url: Option<&str>,
    seed: &str,
    title: &str,
    width: f32,
    height: f32,
) -> AnyElement {
    let radius = (width.min(height) / 4.8).clamp(7., 20.);
    cover_sized(url, seed, title, width, height, radius)
}

fn cover_sized(
    url: Option<&str>,
    seed: &str,
    title: &str,
    width: f32,
    height: f32,
    radius: f32,
) -> AnyElement {
    let store = crate::artwork::covers();
    let image = store.image(url);
    store.request(url);
    if let Some(image) = image {
        return div()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .rounded(px(radius))
            .overflow_hidden()
            .bg(theme::surface_2())
            .child(
                img(ImageSource::Render(image))
                    .w(px(width))
                    .h(px(height))
                    .object_fit(ObjectFit::Cover),
            )
            .into_any_element();
    }

    let (from, to) = theme::cover_colors(seed);
    let glyph = theme::cover_glyph(title);
    let font = (width.min(height) * 0.31).clamp(11., 46.);
    div()
        .w(px(width))
        .h(px(height))
        .flex_none()
        .rounded(px(radius))
        .overflow_hidden()
        .bg(theme::gradient(150., from, to))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(font))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::text().opacity(0.28))
        .child(glyph)
        .into_any_element()
}
