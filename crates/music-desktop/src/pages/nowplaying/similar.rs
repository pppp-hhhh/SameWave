use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, px};
use music_core::Track;

use crate::app::DesktopApp;
use crate::components::{
    empty_state, error_banner, format_duration, format_reason, loading_block, track_subtitle,
};
use crate::model::LoadStatus;
use crate::pages::{TrackMenuEnv, track_menu, track_menu_env};
use crate::theme;

use super::queue::queue_cover;

impl DesktopApp {
    pub(super) fn now_similar(
        &mut self,
        track: Option<&Track>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let status = self.state.similar_view.status;
        let tracks = Arc::clone(&self.state.similar_view.tracks);
        let error = self.state.similar_view.error.clone();
        let stale = track
            .map(|track| self.state.similar_view.track_key != track.key())
            .unwrap_or(false);
        let menu_env = Arc::new(track_menu_env(self));
        let list_scroll = self
            .list_scrolls
            .entry("now-similar-list")
            .or_insert_with(gpui_kit::base::VirtualListScrollHandle::new)
            .clone();

        let head = div()
            .w_full()
            .mt(px(22.))
            .mb(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::BOLD)
                    .child("相似歌曲"),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme::text().opacity(0.66))
                    .child(if tracks.is_empty() {
                        "由当前平台按歌曲推荐".to_string()
                    } else {
                        format!("{} 首 · 来自当前平台", tracks.len())
                    }),
            );

        let body = if track.is_none() || stale {
            div()
                .flex_1()
                .child(empty_state(
                    IconName::Sparkles,
                    "还没有相似歌曲",
                    "播放一首网络平台的歌后，会按当前曲目加载相似推荐。",
                ))
                .into_any_element()
        } else if let Some(error) = error {
            div()
                .flex_1()
                .child(error_banner(format_reason(&error)))
                .into_any_element()
        } else if matches!(status, LoadStatus::Loading) && tracks.is_empty() {
            div()
                .flex_1()
                .child(loading_block("正在加载相似歌曲"))
                .into_any_element()
        } else if tracks.is_empty() {
            div()
                .flex_1()
                .child(empty_state(
                    IconName::Sparkles,
                    "没有相似推荐",
                    "平台没有为这首曲目返回相似歌曲。",
                ))
                .into_any_element()
        } else {
            let all = Arc::clone(&tracks);
            let item_sizes = Rc::new(vec![gpui_kit::size(px(0.), px(58.)); tracks.len()]);
            let view = cx.entity();
            div()
                .flex_1()
                .min_h_0()
                .pr(px(8.))
                .child(
                    gpui_kit::base::v_virtual_list(
                        view,
                        "now-similar-list",
                        item_sizes,
                        move |_, range, _, cx| {
                            range
                                .map(|index| {
                                    similar_row(
                                        index,
                                        tracks[index].clone(),
                                        Arc::clone(&all),
                                        &menu_env,
                                        cx,
                                    )
                                })
                                .collect::<Vec<_>>()
                        },
                    )
                    .track_scroll(&list_scroll),
                )
                .into_any_element()
        };

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(head)
            .child(body)
            .into_any_element()
    }
}

fn similar_row(
    index: usize,
    track: Track,
    all: Arc<[Track]>,
    menu_env: &TrackMenuEnv,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    let title = track.title.clone();
    let subtitle = track_subtitle(&track);
    let source = track.source;
    let duration = track.duration_secs;
    let seed = track.key();
    let click_track = track.clone();
    let click_all = Arc::clone(&all);
    let menu = track_menu(track.clone(), all, None, None, menu_env);
    div()
        .h(px(58.))
        .w_full()
        .px(px(10.))
        .rounded(px(12.))
        .flex()
        .items_center()
        .gap(px(12.))
        .hover(|style| style.bg(theme::text().opacity(0.08)))
        .cursor_pointer()
        .id(format!("similar-row-{index}-{}", track.key()))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.play_from_list(click_track.clone(), click_all.to_vec(), cx);
        }))
        .context_menu(menu)
        .child(queue_cover(track.cover_url.as_deref(), &seed, &title))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_ellipsis()
                        .child(title),
                )
                .child(
                    div()
                        .mt(px(2.))
                        .text_size(px(13.))
                        .text_color(theme::text().opacity(0.66))
                        .text_ellipsis()
                        .child(subtitle),
                ),
        )
        .child(
            div()
                .h(px(22.))
                .px(px(8.))
                .rounded(px(6.))
                .bg(theme::platform_color(source).opacity(0.24))
                .flex()
                .items_center()
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::platform_color(source))
                .child(source.display_name()),
        )
        .child(
            div()
                .w(px(56.))
                .flex_none()
                .text_size(px(13.))
                .text_color(theme::text().opacity(0.66))
                .text_right()
                .child(format_duration(duration)),
        )
        .into_any_element()
}
