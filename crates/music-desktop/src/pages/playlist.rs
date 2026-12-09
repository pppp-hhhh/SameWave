//! 歌单详情：曲目列表与歌单级操作。
//!
//! 点击歌单卡片只进入这里，不会直接换掉播放队列；播放全部、加入队列与
//! 单曲播放都由本页显式触发。编辑、收藏与删除沿用平台的真实写接口。

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, px};

use crate::app::DesktopApp;
use crate::components::{empty_state, error_banner, format_count, loading_block};
use crate::model::LoadStatus;
use crate::pages::{back_button, track_menu_env, virtual_track_list};
use crate::theme;

impl DesktopApp {
    pub fn page_playlist(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let summary = self.state.playlist_view.summary.clone();
        let detail = self.state.playlist_view.detail.clone();
        let tracks = Arc::clone(&self.state.playlist_view.tracks);
        let status = self.state.playlist_view.status;
        let error = self.state.playlist_view.error.clone();
        let current_key = self.current_track().map(|track| track.key());
        let menu_env = Arc::new(track_menu_env(self));
        let scroll = self
            .list_scrolls
            .entry("playlist-track-list")
            .or_insert_with(gpui_kit::base::VirtualListScrollHandle::new)
            .clone();

        let Some(summary) = summary else {
            return page_shell()
                .child(empty_state(
                    IconName::ListMusic,
                    "还没有打开歌单",
                    "从音乐库、发现或搜索结果里点开一张歌单。",
                ))
                .into_any_element();
        };

        let can_write = self
            .platforms
            .get(&summary.source)
            .is_some_and(|platform| platform.capabilities().playlist_write);
        let subscribed = detail.as_ref().is_some_and(|detail| detail.subscribed);
        let is_private = detail.as_ref().is_some_and(|detail| detail.is_private);
        let creator = summary
            .creator
            .clone()
            .or_else(|| {
                detail
                    .as_ref()
                    .and_then(|detail| detail.playlist.creator.clone())
            })
            .filter(|creator| !creator.trim().is_empty());
        let description = detail
            .as_ref()
            .and_then(|detail| detail.description.clone())
            .filter(|description| !description.trim().is_empty());
        let tags = detail
            .as_ref()
            .map(|detail| detail.tags.clone())
            .unwrap_or_default();
        let total_seconds: u32 = tracks.iter().map(|track| track.duration_secs).sum();
        let playlist_context = Some((summary.playlist_id.clone(), summary.title.clone()));
        let cover_seed = format!("{}:{}", summary.source, summary.playlist_id);

        let play_first = tracks.first().cloned();
        let play_queue = Arc::clone(&tracks);
        let enqueue_queue = Arc::clone(&tracks);
        let has_tracks = !tracks.is_empty();

        let mut page = page_shell();
        page = page.child(div().mt(px(16.)).child(back_button(cx)));
        page = page.child(
            div()
                .mt(px(20.))
                .flex()
                .items_end()
                .gap(px(22.))
                .child(crate::components::cover::cover(
                    summary.cover_url.as_deref(),
                    &cover_seed,
                    &summary.title,
                    168.,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme::text_3())
                                .child(format!(
                                    "歌单 · {}{}",
                                    summary.source.display_name(),
                                    if is_private { " · 私密" } else { "" }
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(42.))
                                .line_height(px(46.))
                                .font_weight(FontWeight::BOLD)
                                .text_ellipsis()
                                .child(summary.title.clone()),
                        )
                        .when_some(creator, |block, creator| {
                            block.child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme::text_2())
                                    .child(format!("by {creator}")),
                            )
                        })
                        .when_some(description, |block, description| {
                            block.child(
                                div()
                                    .max_w(px(720.))
                                    .text_size(px(12.))
                                    .line_height(px(19.))
                                    .text_color(theme::text_3())
                                    .child(description),
                            )
                        })
                        .when(!tags.is_empty(), |block| {
                            block.child(div().flex().flex_wrap().gap(px(6.)).children(
                                tags.iter().map(|tag| {
                                    div()
                                        .h(px(24.))
                                        .px(px(10.))
                                        .rounded_full()
                                        .bg(theme::surface_2())
                                        .text_size(px(11.))
                                        .text_color(theme::text_2())
                                        .flex()
                                        .items_center()
                                        .child(tag.clone())
                                }),
                            ))
                        })
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme::text_3())
                                .child(format!(
                                    "{} 首 · {} 分 {} 秒",
                                    tracks.len(),
                                    total_seconds / 60,
                                    total_seconds % 60
                                )),
                        )
                        .child(
                            div()
                                .mt(px(10.))
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    crate::components::pill()
                                        .id("playlist-play-all")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let Some(first) = play_first.clone() else {
                                                this.state.notice =
                                                    Some("歌单里没有可播放的曲目".into());
                                                cx.notify();
                                                return;
                                            };
                                            this.play_from_playlist(first, play_queue.to_vec(), cx);
                                            this.open_now_playing(crate::model::NowTab::Queue, cx);
                                        }))
                                        .child(Icon::new(IconName::Play).size(px(14.)))
                                        .child("播放全部"),
                                )
                                .child(secondary_button(
                                    "playlist-enqueue",
                                    IconName::ListPlus,
                                    "加入队列",
                                    has_tracks,
                                    cx.listener(move |this, _, _, cx| {
                                        this.enqueue_all(enqueue_queue.to_vec(), cx);
                                    }),
                                ))
                                .when(can_write, |row| {
                                    row.child(secondary_button(
                                        "playlist-subscribe",
                                        IconName::Heart,
                                        if subscribed { "已收藏" } else { "收藏" },
                                        true,
                                        cx.listener(|this, _, _, cx| {
                                            this.toggle_playlist_subscribed(cx);
                                        }),
                                    ))
                                    .child(secondary_button(
                                        "playlist-edit",
                                        IconName::SquarePen,
                                        "编辑",
                                        true,
                                        cx.listener(move |this, _, window, cx| {
                                            this.open_edit_playlist(window, cx);
                                        }),
                                    ))
                                }),
                        ),
                ),
        );

        if let Some(error) = error {
            page = page.child(div().mt(px(16.)).child(error_banner(error)));
        }

        page = page.child(
            div()
                .mt(px(26.))
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(table_header())
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .when(
                            matches!(status, LoadStatus::Loading) && tracks.is_empty(),
                            |area| area.child(loading_block("正在读取歌单曲目")),
                        )
                        .when(
                            !matches!(status, LoadStatus::Loading) && tracks.is_empty(),
                            |area| {
                                area.child(empty_state(
                                    IconName::ListMusic,
                                    "歌单没有可显示的曲目",
                                    "平台可能返回了下架、无音源或空歌单；已按真实结果显示。",
                                ))
                            },
                        )
                        .when(!tracks.is_empty(), |area| {
                            area.child(virtual_track_list(
                                "playlist-track-list",
                                Arc::clone(&tracks),
                                current_key.clone(),
                                Arc::clone(&menu_env),
                                playlist_context.clone(),
                                &scroll,
                                cx,
                            ))
                        }),
                )
                .child(
                    div()
                        .pt(px(8.))
                        .text_size(px(11.))
                        .text_color(theme::text_3())
                        .child(format!(
                            "共 {} 首 · 总时长 {} 分 {} 秒",
                            format_count(tracks.len()),
                            total_seconds / 60,
                            total_seconds % 60
                        )),
                ),
        );

        page.into_any_element()
    }
}

fn page_shell() -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id("page-playlist")
        .size_full()
        .px(px(32.))
        .pt(px(24.))
        .pb(px(104.))
        .flex()
        .flex_col()
}

fn table_header() -> AnyElement {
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
        .child(div().w(px(60.)).flex_none().text_right().child("时长"))
        .into_any_element()
}

fn secondary_button(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    enabled: bool,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    let mut button = div()
        .h(px(36.))
        .px(px(14.))
        .rounded_full()
        .bg(theme::surface_2())
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if enabled {
            theme::text_2()
        } else {
            theme::text_3()
        })
        .flex()
        .items_center()
        .gap(px(6.))
        .id(id);
    if enabled {
        button = button
            .cursor_pointer()
            .hover(|style| style.bg(theme::surface_3()).text_color(theme::text()))
            .on_click(handler);
    }
    button
        .child(Icon::new(icon).size(px(13.)))
        .child(label)
        .into_any_element()
}
