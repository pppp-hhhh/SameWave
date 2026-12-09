//! 通用曲目合集：每日推荐全部、喜欢列表、私人 FM 等。

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, px};
use std::sync::Arc;

use crate::app::DesktopApp;
use crate::components::{empty_state, format_duration};
use crate::pages::{back_button, total_minutes, track_menu_env, virtual_track_list};
use crate::theme;

impl DesktopApp {
    pub fn page_collection(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let title = self.state.collection_view.title.clone();
        let kicker = self.state.collection_view.kicker.clone();
        let tracks = Arc::clone(&self.state.collection_view.tracks);
        let current_key = self.current_track().map(|track| track.key());
        let menu_env = Arc::new(track_menu_env(self));
        let track_scroll = self
            .list_scrolls
            .entry("collection-track-list")
            .or_insert_with(gpui_kit::base::VirtualListScrollHandle::new)
            .clone();
        let first = tracks.first().cloned();
        let cover_url = tracks.first().and_then(|track| track.cover_url.clone());
        let queue = Arc::clone(&tracks);
        let play_queue = Arc::clone(&queue);
        let amount = total_minutes(&tracks);

        let mut page = div()
            .id("page-collection")
            .size_full()
            .px(px(32.))
            .pt(px(40.))
            .pb(px(104.))
            .flex()
            .flex_col();
        page = page.child(div().mb(px(14.)).child(back_button(cx)));
        page = page.child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(24.))
                .child(crate::components::cover::cover(
                    cover_url.as_deref(),
                    &format!("collection-{title}"),
                    &title,
                    180.,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme::text_3())
                                .child(kicker.clone()),
                        )
                        .child(
                            div()
                                .mt(px(7.))
                                .text_size(px(38.))
                                .line_height(px(42.))
                                .font_weight(FontWeight::BOLD)
                                .child(title.clone()),
                        )
                        .child(
                            div()
                                .mt(px(10.))
                                .text_size(px(13.))
                                .text_color(theme::text_3())
                                .child(format!(
                                    "{} 首 · {} · 点击曲目自动跨平台换源",
                                    tracks.len(),
                                    amount
                                )),
                        )
                        .child(
                            div()
                                .mt(px(18.))
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .child(
                                    div()
                                        .h(px(38.))
                                        .px(px(18.))
                                        .rounded_full()
                                        .bg(theme::text())
                                        .text_color(theme::bg())
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .flex()
                                        .items_center()
                                        .gap(px(7.))
                                        .cursor_pointer()
                                        .hover(|style| style.opacity(0.9))
                                        .id("collection-play")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(track) = first.clone() {
                                                this.play_from_list(track, play_queue.to_vec(), cx);
                                            }
                                        }))
                                        .child(Icon::new(IconName::Play).size(px(14.)))
                                        .child("播放全部"),
                                )
                                .child(
                                    div()
                                        .h(px(38.))
                                        .px(px(15.))
                                        .rounded_full()
                                        .bg(theme::surface())
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::text_2())
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(Icon::new(IconName::Shuffle).size(px(13.))),
                                ),
                        ),
                ),
        );

        if tracks.is_empty() {
            page = page.child(div().mt(px(28.)).child(empty_state(
                IconName::ListMusic,
                "没有曲目",
                "平台没有返回可展示的曲目。",
            )));
        } else {
            page = page.child(
                div()
                    .mt(px(30.))
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .h(px(34.))
                            .px(px(10.))
                            .border_b_1()
                            .border_color(theme::line())
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .text_size(px(12.))
                            .text_color(theme::text_3())
                            .child(div().w(px(28.)).flex_none().text_center().child("#"))
                            .child(div().flex_1().child("标题"))
                            .child(div().w(px(220.)).flex_none().child("专辑"))
                            .child(div().w(px(110.)).flex_none().child("来源"))
                            .child(div().w(px(60.)).flex_none().text_right().child("时长")),
                    )
                    .child(div().flex_1().min_h_0().child(virtual_track_list(
                        "collection-track-list",
                        Arc::clone(&queue),
                        current_key,
                        Arc::clone(&menu_env),
                        None,
                        &track_scroll,
                        cx,
                    )))
                    .child(
                        div()
                            .pt(px(8.))
                            .text_size(px(11.))
                            .text_color(theme::text_3())
                            .child(format!(
                                "共 {} 首 · 总时长 {}",
                                queue.len(),
                                format_duration(
                                    queue.iter().map(|track| track.duration_secs).sum::<u32>()
                                )
                            )),
                    ),
            );
        }

        page.into_any_element()
    }
}
