use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, px};
use music_core::Track;
use music_player::queue::RepeatMode;

use crate::app::DesktopApp;
use crate::components::{empty_state, format_duration, track_subtitle, wave_indicator};
use crate::pages::{TrackMenuEnv, track_menu, track_menu_env};
use crate::theme;

impl DesktopApp {
    pub(super) fn now_queue(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let items = self.queue_snapshot();
        let menu_env = Arc::new(track_menu_env(self));
        let playlist_summary = self.state.playlist_view.summary.clone();
        let playlist_context = playlist_summary
            .as_ref()
            .map(|playlist| (playlist.playlist_id.clone(), playlist.title.clone()));
        let clear_armed = self.state.queue_clear_armed;
        let list_scroll = self
            .list_scrolls
            .entry("now-queue-list")
            .or_insert_with(gpui_kit::base::VirtualListScrollHandle::new)
            .clone();
        let current = self.queue.current_index();
        let repeat = self.queue.repeat();
        let shuffle = self.queue.shuffle();
        let mode_icon = if shuffle {
            IconName::Shuffle
        } else {
            match repeat {
                RepeatMode::One => IconName::Repeat1,
                RepeatMode::All => IconName::Repeat,
                RepeatMode::Off => IconName::ListOrdered,
            }
        };
        let mode_label = if shuffle {
            "随机播放"
        } else {
            repeat.label()
        };
        let remaining: u32 = items
            .iter()
            .skip(current.map_or(0, |index| index + 1))
            .map(|track| track.duration_secs)
            .sum();
        let remaining_count = items
            .len()
            .saturating_sub(current.map_or(0, |index| index + 1));
        let loaded = items.len();

        let head = div()
            .w_full()
            .mt(px(22.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::BOLD)
                    .child("接下来"),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme::text().opacity(0.66))
                    .child(format!(
                        "{loaded} 首 · 剩余 {remaining_count} 首 · {}",
                        format_span(remaining)
                    )),
            )
            .child(div().flex_1())
            .child(now_tool_button(
                "now-queue-mode",
                mode_icon,
                mode_label,
                if shuffle || repeat != RepeatMode::Off {
                    ToolTone::Accent
                } else {
                    ToolTone::Neutral
                },
                cx.listener(|this, _, _, cx| this.cycle_play_mode(cx)),
            ))
            .child(now_tool_button(
                "now-queue-clear",
                IconName::Trash,
                if clear_armed {
                    "确认清空"
                } else {
                    "清空"
                },
                if clear_armed {
                    ToolTone::Danger
                } else {
                    ToolTone::Neutral
                },
                cx.listener(|this, _, _, cx| this.request_clear_queue(cx)),
            ));

        // 歌单上下文独立成行：它是“当前队列从哪来”的入口，点击回到歌单详情，
        // 不再把编辑按钮混进队列操作里。
        let playlist_bar = playlist_summary.map(|playlist| {
            let open = playlist.clone();
            let cover_seed = format!("{}:{}", playlist.source, playlist.playlist_id);
            div()
                .w_full()
                .mt(px(10.))
                .h(px(40.))
                .px(px(8.))
                .rounded(px(12.))
                .bg(theme::surface())
                .flex()
                .items_center()
                .gap(px(9.))
                .cursor_pointer()
                .hover(|style| style.bg(theme::surface_2()))
                .id("now-queue-open-playlist")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_playlist(open.clone(), cx);
                }))
                .child(crate::components::cover::cover(
                    playlist.cover_url.as_deref(),
                    &cover_seed,
                    &playlist.title,
                    24.,
                ))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(theme::text().opacity(0.5))
                        .child("歌单"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_ellipsis()
                        .child(playlist.title.clone()),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(theme::text_2())
                        .child("打开歌单"),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(theme::text_3())
                        .child(Icon::new(IconName::ChevronRight).size(px(13.))),
                )
        });

        let body = if items.is_empty() {
            div()
                .flex_1()
                .child(empty_state(
                    IconName::ListMusic,
                    "播放队列是空的",
                    "从搜索、歌单或本地库播放一首歌后，队列会出现在这里。",
                ))
                .into_any_element()
        } else {
            let current_index = current;
            let all = Arc::clone(&items);
            let item_sizes = Rc::new(vec![gpui_kit::size(px(0.), px(56.)); items.len()]);
            let view = cx.entity();
            div()
                .flex_1()
                .min_h_0()
                .mt(px(8.))
                .pr(px(8.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .w_full()
                        .px(px(10.))
                        .py(px(8.))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text().opacity(0.62))
                        .child("正在播放"),
                )
                .child(
                    div().flex_1().min_h_0().child(
                        gpui_kit::base::v_virtual_list(
                            view,
                            "now-queue-list",
                            item_sizes,
                            move |_, range, _, cx| {
                                range
                                    .map(|index| {
                                        queue_row(
                                            index,
                                            items[index].clone(),
                                            current_index == Some(index),
                                            Arc::clone(&all),
                                            &menu_env,
                                            playlist_context.clone(),
                                            cx,
                                        )
                                    })
                                    .collect::<Vec<_>>()
                            },
                        )
                        .track_scroll(&list_scroll),
                    ),
                )
                .into_any_element()
        };

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(head)
            .when_some(playlist_bar, |layout, bar| layout.child(bar))
            .child(body)
            .into_any_element()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolTone {
    Neutral,
    Accent,
    Danger,
}

fn now_tool_button(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    tone: ToolTone,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    let (background, foreground) = match tone {
        ToolTone::Neutral => (theme::text().opacity(0.), theme::text_2()),
        ToolTone::Accent => (theme::text().opacity(0.16), theme::text()),
        ToolTone::Danger => (theme::danger().opacity(0.16), theme::danger()),
    };
    div()
        .h(px(30.))
        .px(px(11.))
        .rounded_full()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .bg(background)
        .text_color(foreground)
        .cursor_pointer()
        .hover(move |style| match tone {
            ToolTone::Neutral => style
                .bg(theme::text().opacity(0.08))
                .text_color(theme::text()),
            ToolTone::Accent => style.bg(theme::text().opacity(0.24)),
            ToolTone::Danger => style.bg(theme::danger().opacity(0.26)),
        })
        .id(id)
        .on_click(handler)
        .child(Icon::new(icon).size(px(13.)))
        .child(label)
        .into_any_element()
}

fn queue_row(
    index: usize,
    track: Track,
    playing: bool,
    queue: Arc<[Track]>,
    menu_env: &TrackMenuEnv,
    playlist: Option<(String, String)>,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    let title = track.title.clone();
    let subtitle = track_subtitle(&track);
    let source = track.source;
    let duration = track.duration_secs;
    let seed = track.key();
    let length = queue.len();
    let menu = track_menu(track.clone(), queue, Some(index), playlist, menu_env);
    div()
        .h(px(56.))
        .w_full()
        .px(px(10.))
        .rounded(px(12.))
        .flex()
        .items_center()
        .gap(px(12.))
        .bg(if playing {
            theme::text().opacity(0.16)
        } else {
            theme::text().opacity(0.)
        })
        .hover(|style| style.bg(theme::text().opacity(0.08)))
        .cursor_pointer()
        .id(format!("queue-row-{index}-{}", track.key()))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.play_queue_index(index, cx);
        }))
        .context_menu(menu)
        .child(
            div()
                .w(px(28.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(if playing {
                    wave_indicator().into_any_element()
                } else {
                    div()
                        .text_size(px(12.))
                        .text_color(theme::text().opacity(0.66))
                        .child(format!("{}", index + 1))
                        .into_any_element()
                }),
        )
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
                .size(px(24.))
                .flex_none()
                .rounded(px(7.))
                .bg(theme::platform_color(source))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::bg())
                .child(theme::platform_short(source)),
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
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(queue_action_button(
                    format!("queue-up-{index}-{seed}"),
                    IconName::ArrowUp,
                    index > 0,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.move_queue_item(index, index.saturating_sub(1), cx);
                    }),
                ))
                .child(queue_action_button(
                    format!("queue-down-{index}-{seed}"),
                    IconName::ArrowDown,
                    index + 1 < length,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.move_queue_item(index, index + 1, cx);
                    }),
                ))
                .child(queue_action_button(
                    format!("queue-remove-{index}-{seed}"),
                    IconName::X,
                    true,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.remove_queue_index(index, cx);
                    }),
                )),
        )
        .into_any_element()
}

fn queue_action_button(
    id: String,
    icon: IconName,
    enabled: bool,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    let mut button = div()
        .size(px(24.))
        .flex_none()
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(if enabled {
            theme::text().opacity(0.62)
        } else {
            theme::text().opacity(0.18)
        })
        .id(id);
    if enabled {
        button = button
            .cursor_pointer()
            .hover(|style| {
                style
                    .bg(theme::text().opacity(0.1))
                    .text_color(theme::text())
            })
            .on_click(handler);
    }
    button
        .child(Icon::new(icon).size(px(13.)))
        .into_any_element()
}

pub(super) fn queue_cover(url: Option<&str>, seed: &str, title: &str) -> AnyElement {
    crate::components::cover::cover(url, seed, title, 40.)
}

fn format_span(seconds: u32) -> String {
    if seconds == 0 {
        return "0 分钟".into();
    }
    let minutes = seconds / 60;
    if minutes >= 60 {
        format!("{} 小时 {} 分", minutes / 60, minutes % 60)
    } else {
        format!("{minutes} 分钟")
    }
}
