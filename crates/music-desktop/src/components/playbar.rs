//! 底部浮动播放条。

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::base::ElementExt;
use gpui_kit::component::Icon;
use gpui_kit::component::slider::Slider;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Axis, Context, DragMoveEvent, Empty, EntityId, FontWeight, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, Render, Styled, Window, div, px, relative,
};
use music_core::Track;
use music_player::play::PlaybackState;
use music_player::queue::RepeatMode;

use crate::app::DesktopApp;
use crate::components::{format_clock, format_reason};
use crate::model::{NowTab, Page};
use crate::theme;

const PROGRESS_LABEL_WIDTH: f32 = 44.;
const PROGRESS_LABEL_PADDING: f32 = 18.;
const PROGRESS_FILL_RADIUS: f32 = 12.;

impl DesktopApp {
    pub fn render_playbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let immersive = self.state.page == Page::NowPlaying;
        let track = self.state.playback_view.resolved.clone();
        let snapshot = self.state.snapshot.clone();
        let has_track = track.is_some();
        let playing = matches!(
            snapshot.state,
            PlaybackState::Playing | PlaybackState::Loading
        );
        let fraction = if snapshot.duration.as_secs_f32() > 0. {
            (snapshot.position.as_secs_f32() / snapshot.duration.as_secs_f32()).clamp(0., 1.)
        } else {
            0.
        };
        let liked = track
            .as_ref()
            .map(|track| self.state.liked_keys.contains(&track.key()))
            .unwrap_or(false);
        let repeat = self.queue.repeat();
        let shuffle = self.queue.shuffle();
        let progress_width = self.progress_slider.read(cx).bounds().size.width.as_f32();
        let filled_width = progress_width * fraction;
        let position_fill = progress_label_fill(
            progress_width,
            filled_width,
            PROGRESS_LABEL_WIDTH,
            PROGRESS_LABEL_PADDING,
            false,
        );
        let duration_fill = progress_label_fill(
            progress_width,
            filled_width,
            PROGRESS_LABEL_WIDTH,
            PROGRESS_LABEL_PADDING,
            true,
        );
        let position_text = format_clock(snapshot.position);
        let duration_text = format_clock(if snapshot.duration.is_zero() {
            track
                .as_ref()
                .map(|track| Duration::from_secs(track.duration_secs.into()))
                .unwrap_or_default()
        } else {
            snapshot.duration
        });
        let mode_icon = if shuffle {
            IconName::Shuffle
        } else {
            match repeat {
                RepeatMode::One => IconName::Repeat1,
                RepeatMode::All => IconName::Repeat,
                RepeatMode::Off => IconName::ListOrdered,
            }
        };
        let mode_active = shuffle || repeat != RepeatMode::Off;
        let queue_active =
            self.state.page == Page::NowPlaying && self.state.now_tab == NowTab::Queue;

        let mut row = div()
            .absolute()
            .left(px(if immersive { 20. } else { 12. }))
            .right(px(20.))
            .bottom(px(16.))
            .h(px(theme::PLAYBAR_HEIGHT))
            .occlude()
            .flex()
            .items_center()
            .gap(px(8.))
            .when(immersive, |row| {
                row.child(
                    div()
                        .size(px(58.))
                        .flex_none()
                        .rounded_full()
                        .bg(theme::surface())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(theme::text_2())
                        .cursor_pointer()
                        .hover(|style| style.bg(theme::surface_2()).text_color(theme::text()))
                        .id("playbar-close")
                        .on_click(cx.listener(|this, _, _, cx| this.close_now_playing(cx)))
                        .child(Icon::new(IconName::ChevronDown).size(px(19.))),
                )
            });

        if immersive {
            let heart_track = track.clone();
            let heart_handler = cx.listener(move |this, _, _, cx| {
                if let Some(track) = heart_track.clone() {
                    this.toggle_liked(track, cx);
                }
            });
            row = row.child(self.playbar_aux(
                IconName::Heart,
                if liked {
                    theme::text()
                } else {
                    theme::text_2()
                },
                false,
                heart_handler,
            ));
        } else {
            row = row.child(self.now_card(track.clone(), liked, cx));
        }

        let progress_slider = self.progress_slider.clone();
        let progress_bounds_slider = progress_slider.clone();
        let progress_drag_slider = progress_slider.clone();
        let progress_drag = ProgressDrag(progress_slider.entity_id());
        row = row.child(
            div()
                .flex_1()
                .h(px(theme::PLAYBAR_HEIGHT))
                .min_w_0()
                .rounded(px(theme::R_XL))
                .bg(theme::surface())
                .overflow_hidden()
                .relative()
                .cursor_pointer()
                .id("playbar-progress")
                .on_prepaint(move |bounds, _, cx| {
                    if progress_bounds_slider.read(cx).bounds() != bounds {
                        progress_bounds_slider.update(cx, |state, _| state.set_bounds(bounds));
                    }
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        this.progress_slider.update(cx, |state, cx| {
                            state.update_value_by_position(
                                Axis::Horizontal,
                                event.position,
                                false,
                                window,
                                cx,
                            );
                        });
                    }),
                )
                .on_drag(progress_drag, |drag, _, _, cx| {
                    cx.stop_propagation();
                    cx.new(|_| drag.clone())
                })
                .on_drag_move(cx.listener(
                    move |this, event: &DragMoveEvent<ProgressDrag>, window, cx| {
                        if event.drag(cx).0 == progress_drag_slider.entity_id() {
                            this.progress_slider.update(cx, |state, cx| {
                                state.update_value_by_position(
                                    Axis::Horizontal,
                                    event.event.position,
                                    false,
                                    window,
                                    cx,
                                );
                            });
                        }
                    },
                ))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.progress_slider
                            .update(cx, |state, cx| state.handle_release(cx));
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.progress_slider
                            .update(cx, |state, cx| state.handle_release(cx));
                    }),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .bottom(px(0.))
                        .w(relative(fraction))
                        .bg(theme::text())
                        .rounded(px(PROGRESS_FILL_RADIUS)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .right(px(0.))
                        .top(px(0.))
                        .bottom(px(0.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(PROGRESS_LABEL_PADDING))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(progress_time_label(&position_text, position_fill, false))
                        .child(progress_time_label(&duration_text, duration_fill, true)),
                ),
        );

        row = row.child(
            div()
                .h(px(58.))
                .rounded(px(theme::R_XL))
                .bg(if immersive {
                    theme::text()
                } else {
                    theme::surface()
                })
                .flex()
                .items_center()
                .gap(px(2.))
                .px(px(if immersive { 10. } else { 8. }))
                .child(control_button(
                    mode_icon,
                    mode_active,
                    immersive,
                    cx.listener(|this, _, _, cx| this.cycle_play_mode(cx)),
                ))
                .child(control_button(
                    IconName::SkipBack,
                    false,
                    immersive,
                    cx.listener(|this, _, _, cx| this.play_prev(cx)),
                ))
                .child(play_button(
                    playing,
                    has_track,
                    cx.listener(|this, _, _, cx| this.toggle_play(cx)),
                ))
                .child(control_button(
                    IconName::SkipForward,
                    false,
                    immersive,
                    cx.listener(|this, _, _, cx| this.play_next(cx)),
                )),
        );

        row = row
            .child(
                div()
                    .size(px(58.))
                    .flex_none()
                    .rounded(px(theme::R_XL))
                    .bg(if queue_active {
                        theme::surface_2()
                    } else {
                        theme::surface()
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(if queue_active {
                        theme::text()
                    } else {
                        theme::text_2()
                    })
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::surface_2()).text_color(theme::text()))
                    .id("playbar-queue")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_now_playing(NowTab::Queue, cx);
                    }))
                    .child(Icon::new(IconName::ListMusic).size(px(17.))),
            )
            .child(self.volume_control(snapshot.volume, cx));

        if let Some(note) = self.state.playback_view.note.clone() {
            row = row.child(
                div()
                    .absolute()
                    .bottom(px(64.))
                    .left(px(14.))
                    .rounded_full()
                    .bg(theme::surface_2())
                    .px(px(12.))
                    .py(px(7.))
                    .text_size(px(11.))
                    .text_color(theme::text_2())
                    .child(note),
            );
        }
        if let Some(error) = self.state.playback_view.error.clone() {
            row = row.child(
                div()
                    .absolute()
                    .bottom(px(64.))
                    .left(px(14.))
                    .max_w(px(560.))
                    .rounded_full()
                    .bg(theme::danger().opacity(0.16))
                    .px(px(12.))
                    .py(px(7.))
                    .text_size(px(11.))
                    .text_color(theme::danger())
                    .child(format_reason(&error)),
            );
        }

        row.into_any_element()
    }

    /// 音量按钮与悬停展开的竖条。两者都监听 hover，并用延迟收起保证
    /// 指针在按钮和竖条之间移动时不会闪断。
    fn volume_control(&mut self, volume: f32, cx: &mut Context<Self>) -> AnyElement {
        let open = self.state.volume_popup_open;
        let mut control = div().relative().w(px(58.)).h(px(58.)).flex_none();
        if open {
            control = control.child(self.volume_panel(cx));
        }
        control
            .child(
                div()
                    .size(px(58.))
                    .rounded(px(theme::R_XL))
                    .bg(if open {
                        theme::surface_2()
                    } else {
                        theme::surface()
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(if open { theme::text() } else { theme::text_2() })
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::surface_2()).text_color(theme::text()))
                    .id("playbar-volume")
                    .on_hover(cx.listener(|this, hovered, _, cx| {
                        this.hover_volume(*hovered, cx);
                    }))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_mute(window, cx)))
                    .child(Icon::new(volume_icon(volume)).size(px(17.))),
            )
            .into_any_element()
    }

    fn volume_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let volume = self.state.snapshot.volume;
        let percent = (volume * 100.).round() as i32;
        div()
            .absolute()
            // 贴在音量按钮正上方，中间留出与参考稿一致的间隙。
            .left(px(6.))
            .bottom(px(68.))
            .w(px(46.))
            .occlude()
            .id("playbar-volume-panel")
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.hover_volume(*hovered, cx);
            }))
            .child(
                div()
                    .w_full()
                    .rounded(px(16.))
                    .bg(theme::surface())
                    .border_1()
                    .border_color(theme::text().opacity(0.10))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.))
                    .pt(px(10.))
                    .pb(px(12.))
                    // 顶部数值块。
                    .child(
                        div()
                            .w(px(34.))
                            .h(px(24.))
                            .rounded(px(8.))
                            .bg(theme::surface_3())
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text())
                            .child(format!("{percent}")),
                    )
                    // 竖向音量条。
                    .child(
                        Slider::new(&self.volume_slider)
                            .vertical()
                            .w(px(46.))
                            .h(px(116.))
                            .bg(theme::text())
                            .text_color(theme::text())
                            .accessibility_label("音量"),
                    ),
            )
            .into_any_element()
    }

    fn now_card(&self, track: Option<Track>, liked: bool, cx: &mut Context<Self>) -> AnyElement {
        let title = track
            .as_ref()
            .map(|track| track.title.clone())
            .unwrap_or_else(|| "还没有在播放".into());
        let artist_label = track
            .as_ref()
            .map(|track| track.artist_names())
            .unwrap_or_else(|| "搜索一首歌，或打开本地音乐".into());
        let album_label = track
            .as_ref()
            .and_then(|track| track.album.clone())
            .filter(|album| !album.trim().is_empty());
        let cover_seed = track
            .as_ref()
            .map(Track::key)
            .unwrap_or_else(|| "empty".into());
        let cover_url = track.as_ref().and_then(|track| track.cover_url.clone());
        let has_album = track
            .as_ref()
            .and_then(|track| track.album_id.as_deref())
            .is_some_and(|id| !id.trim().is_empty());
        let show_album = has_album && album_label.is_some();

        // 封面点击与整张 now-card 一致，进入沉浸式正在播放页；
        // 专辑名链接会载入整张专辑，并切到正在播放的队列 tab。
        let cover_box =
            div()
                .flex_none()
                .id("playbar-cover")
                .child(crate::components::cover::cover(
                    cover_url.as_deref(),
                    &cover_seed,
                    &title,
                    40.,
                ));

        // 即使平台没有返回歌手 id，也要吞掉点击并给出明确提示，
        // 避免误冒泡到整张卡片而跳进「正在播放」。
        let artist_text = if let Some(artist_track) = track.clone() {
            div()
                .text_size(px(11.))
                .text_color(theme::text_3())
                .text_ellipsis()
                .cursor_pointer()
                .hover(|style| style.text_color(theme::text()).underline())
                .id("playbar-artist")
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_artist_from_track(&artist_track, cx);
                }))
                .child(artist_label.clone())
                .into_any_element()
        } else {
            div()
                .text_size(px(11.))
                .text_color(theme::text_3())
                .text_ellipsis()
                .child(artist_label.clone())
                .into_any_element()
        };

        let album_text = match (track.clone().filter(|_| has_album), album_label.clone()) {
            (Some(album_track), Some(album)) => div()
                .text_size(px(11.))
                .text_color(theme::text_3())
                .text_ellipsis()
                .cursor_pointer()
                .hover(|style| style.text_color(theme::text()).underline())
                .id("playbar-album")
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.play_album_from_track(&album_track, cx);
                }))
                .child(album)
                .into_any_element(),
            _ => div().into_any_element(),
        };

        let heart_track = track.clone();
        div()
            .relative()
            .flex_none()
            .w(px(336.))
            .h(px(58.))
            .rounded(px(theme::R_XL))
            .bg(theme::surface())
            .flex()
            .items_center()
            .gap(px(10.))
            .pl(px(9.))
            .pr(px(12.))
            .overflow_hidden()
            .cursor_pointer()
            .hover(|style| style.bg(theme::surface_2()))
            .id("playbar-now-card")
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_now_playing(NowTab::Now, cx);
            }))
            .child(cover_box)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_ellipsis()
                            .child(title),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(artist_text)
                            .when(show_album, |row| {
                                row.child(
                                    div()
                                        .flex_none()
                                        .text_size(px(11.))
                                        .text_color(theme::text_3())
                                        .child("·"),
                                )
                                .child(album_text)
                            }),
                    ),
            )
            .child(
                div()
                    .size(px(30.))
                    .flex_none()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(if liked {
                        theme::text()
                    } else {
                        theme::text_3()
                    })
                    .hover(|style| style.text_color(theme::text()))
                    .id("playbar-heart")
                    .on_click({
                        let handler = heart_track.map(|track| {
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_liked(track.clone(), cx);
                            })
                        });
                        move |event, window, cx| {
                            if let Some(handler) = &handler {
                                handler(event, window, cx);
                            }
                        }
                    })
                    .child(Icon::new(IconName::Heart).size(px(16.))),
            )
            .into_any_element()
    }

    fn playbar_aux(
        &self,
        icon: IconName,
        color: gpui_kit::Hsla,
        active: bool,
        handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    ) -> AnyElement {
        div()
            .size(px(58.))
            .flex_none()
            .rounded(px(theme::R_XL))
            .bg(if active {
                theme::surface_2()
            } else {
                theme::surface()
            })
            .flex()
            .items_center()
            .justify_center()
            .text_color(color)
            .cursor_pointer()
            .hover(|style| style.bg(theme::surface_2()).text_color(theme::text()))
            .id(format!("playbar-aux-{icon:?}"))
            .on_click(handler)
            .child(Icon::new(icon).size(px(17.)))
            .into_any_element()
    }
}

#[derive(Clone)]
struct ProgressDrag(EntityId);

impl Render for ProgressDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

fn control_button(
    icon: IconName,
    active: bool,
    on_white: bool,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .size(px(34.))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(if active {
            if on_white { theme::bg() } else { theme::text() }
        } else if on_white {
            theme::bg().opacity(0.72)
        } else {
            theme::text_2()
        })
        .cursor_pointer()
        .hover(move |style| {
            if on_white {
                style.bg(theme::bg().opacity(0.08))
            } else {
                style.bg(theme::surface_2()).text_color(theme::text())
            }
        })
        .id(format!("playbar-control-{icon:?}"))
        .on_click(handler)
        .child(Icon::new(icon).size(px(17.)))
        .into_any_element()
}

fn play_button(
    playing: bool,
    enabled: bool,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .size(px(40.))
        .flex_none()
        .rounded_full()
        .bg(if enabled {
            theme::text()
        } else {
            theme::text().opacity(0.4)
        })
        .flex()
        .items_center()
        .justify_center()
        .text_color(theme::bg())
        .cursor_pointer()
        .hover(|style| style.opacity(0.9))
        .id("playbar-play")
        .on_click(handler)
        .child(
            Icon::new(if playing {
                IconName::Pause
            } else {
                IconName::Play
            })
            .size(px(15.)),
        )
        .into_any_element()
}

fn volume_icon(volume: f32) -> IconName {
    if volume <= 0.05 {
        IconName::VolumeX
    } else if volume < 0.55 {
        IconName::Volume1
    } else {
        IconName::Volume2
    }
}

fn progress_label_fill(
    progress_width: f32,
    filled_width: f32,
    label_width: f32,
    padding: f32,
    align_right: bool,
) -> f32 {
    if progress_width <= 0. {
        return 0.;
    }
    let label_start = if align_right {
        (progress_width - padding - label_width).max(0.)
    } else {
        padding
    };
    (filled_width - label_start).clamp(0., label_width)
}

fn progress_time_label(text: &str, filled_width: f32, align_right: bool) -> AnyElement {
    let text = text.to_string();
    let filled_width = filled_width.clamp(0., PROGRESS_LABEL_WIDTH);
    let label = |color| {
        let mut label = div()
            .w(px(PROGRESS_LABEL_WIDTH))
            .h_full()
            .flex_none()
            .flex()
            .items_center()
            .text_color(color)
            .child(text.clone());
        if align_right {
            label = label.justify_end();
        }
        label
    };

    div()
        .relative()
        .w(px(PROGRESS_LABEL_WIDTH))
        .h_full()
        .flex_none()
        .child(label(theme::text().opacity(0.72)))
        .when(filled_width > 0., |container| {
            container.child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .bottom(px(0.))
                    .w(px(filled_width))
                    .overflow_hidden()
                    .child(label(theme::bg())),
            )
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::progress_label_fill;

    #[test]
    fn progress_label_fill_clips_from_left_and_right_edges() {
        assert_eq!(progress_label_fill(0., 0., 44., 18., false), 0.);
        assert_eq!(progress_label_fill(600., 10., 44., 18., false), 0.);
        assert_eq!(progress_label_fill(600., 40., 44., 18., false), 22.);
        assert_eq!(progress_label_fill(600., 100., 44., 18., false), 44.);
        assert_eq!(progress_label_fill(600., 500., 44., 18., true), 0.);
        assert_eq!(progress_label_fill(600., 560., 44., 18., true), 22.);
        assert_eq!(progress_label_fill(600., 600., 44., 18., true), 44.);
    }
}
