//! 独立迷你播放器窗口。
//!
//! 迷你窗不复制播放器，也不直接改队列：它只持有一份快照和一个命令通道，
//! 主 `DesktopApp` 在 ticker 中消费命令。这样主窗口、托盘、系统媒体键和
//! 迷你窗看到的是同一条播放状态。

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, Render, Styled, Window, div, px,
    relative,
};
use music_core::Track;
use music_player::play::PlaybackState;

use crate::components::cover::cover;
use crate::components::format_clock;
use crate::theme;

#[derive(Clone, Debug)]
pub struct MiniSnapshot {
    pub track: Option<Track>,
    pub state: PlaybackState,
    pub position: Duration,
    pub duration: Duration,
    pub volume: f32,
    pub liked: bool,
}

impl Default for MiniSnapshot {
    fn default() -> Self {
        Self {
            track: None,
            state: PlaybackState::Idle,
            position: Duration::ZERO,
            duration: Duration::ZERO,
            volume: 0.7,
            liked: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum MiniCommand {
    TogglePlay,
    Previous,
    Next,
    ToggleLike,
    ShowMain,
}

#[derive(Clone)]
pub struct MiniBridge {
    snapshot: Arc<Mutex<MiniSnapshot>>,
    commands: Sender<MiniCommand>,
}

impl MiniBridge {
    pub fn new() -> (Self, Receiver<MiniCommand>) {
        let (commands, receiver) = mpsc::channel();
        (
            Self {
                snapshot: Arc::new(Mutex::new(MiniSnapshot::default())),
                commands,
            },
            receiver,
        )
    }

    pub fn update(&self, snapshot: MiniSnapshot) {
        if let Ok(mut current) = self.snapshot.lock() {
            *current = snapshot;
        }
    }

    pub fn snapshot(&self) -> MiniSnapshot {
        self.snapshot
            .lock()
            .map(|snapshot| snapshot.clone())
            .unwrap_or_default()
    }

    pub fn send(&self, command: MiniCommand) {
        let _ = self.commands.send(command);
    }
}

pub struct MiniPlayerView {
    bridge: MiniBridge,
}

impl MiniPlayerView {
    pub fn new(bridge: MiniBridge) -> Self {
        Self { bridge }
    }
}

impl Render for MiniPlayerView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = self.bridge.snapshot();
        let title = snapshot
            .track
            .as_ref()
            .map(|track| track.title.clone())
            .unwrap_or_else(|| "还没有在播放".into());
        let artist = snapshot
            .track
            .as_ref()
            .map(Track::artist_names)
            .unwrap_or_else(|| "打开主窗口选择音乐".into());
        let seed = snapshot
            .track
            .as_ref()
            .map(Track::key)
            .unwrap_or_else(|| "mini-empty".into());
        let cover_url = snapshot
            .track
            .as_ref()
            .and_then(|track| track.cover_url.clone());
        let fraction = if snapshot.duration.is_zero() {
            0.0
        } else {
            (snapshot.position.as_secs_f32() / snapshot.duration.as_secs_f32()).clamp(0.0, 1.0)
        };
        let playing = matches!(
            snapshot.state,
            PlaybackState::Playing | PlaybackState::Loading
        );
        let bridge = self.bridge.clone();
        let play_bridge = bridge.clone();
        let prev_bridge = bridge.clone();
        let next_bridge = bridge.clone();
        let main_bridge = bridge.clone();
        let like_bridge = bridge.clone();
        let has_track = snapshot.track.is_some();

        div()
            .size_full()
            .bg(theme::bg())
            .text_color(theme::text())
            .font_family("PingFang SC")
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .h(px(50.))
                    .flex_none()
                    .pl(px(78.))
                    .pr(px(18.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text_3())
                            .child("SameWave · Mini"),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .size(px(26.))
                            .rounded_full()
                            .bg(theme::surface_2())
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(theme::text_2())
                            .cursor_pointer()
                            .hover(|style| style.bg(theme::surface_3()).text_color(theme::text()))
                            .id("mini-open-main")
                            .on_click(move |_, _, _| main_bridge.send(MiniCommand::ShowMain))
                            .child(Icon::new(IconName::SquareArrowOutUpRight).size(px(13.))),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px(px(18.))
                    .pb(px(14.))
                    .flex()
                    .gap(px(14.))
                    .child(cover(cover_url.as_deref(), &seed, &title, 76.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .child(
                                div()
                                    .text_size(px(17.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_ellipsis()
                                    .child(title),
                            )
                            .child(
                                div()
                                    .mt(px(3.))
                                    .text_size(px(12.))
                                    .text_color(theme::text_3())
                                    .text_ellipsis()
                                    .child(artist),
                            )
                            .child(
                                div()
                                    .mt(px(14.))
                                    .h(px(4.))
                                    .w_full()
                                    .rounded_full()
                                    .bg(theme::text().opacity(0.12))
                                    .relative()
                                    .id("mini-progress")
                                    .child(
                                        div()
                                            .absolute()
                                            .left(px(0.))
                                            .top(px(0.))
                                            .bottom(px(0.))
                                            .w(relative(fraction))
                                            .rounded_full()
                                            .bg(theme::text()),
                                    ),
                            )
                            .child(
                                div()
                                    .mt(px(5.))
                                    .flex()
                                    .justify_between()
                                    .text_size(px(10.))
                                    .text_color(theme::text_3())
                                    .child(format_clock(snapshot.position))
                                    .child(format_clock(if snapshot.duration.is_zero() {
                                        snapshot.track.as_ref().map_or(Duration::ZERO, |track| {
                                            Duration::from_secs(track.duration_secs.into())
                                        })
                                    } else {
                                        snapshot.duration
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .h(px(52.))
                    .flex_none()
                    .px(px(18.))
                    .pb(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        control(IconName::Heart, snapshot.liked, move |_| {
                            like_bridge.send(MiniCommand::ToggleLike)
                        })
                        .into_any_element(),
                    )
                    .child(div().flex_1())
                    .child(control(IconName::SkipBack, false, move |_| {
                        prev_bridge.send(MiniCommand::Previous)
                    }))
                    .child(
                        div()
                            .size(px(36.))
                            .rounded_full()
                            .bg(if has_track {
                                theme::text()
                            } else {
                                theme::text().opacity(0.35)
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(theme::bg())
                            .cursor_pointer()
                            .hover(|style| style.opacity(0.88))
                            .id("mini-play")
                            .on_click(move |_, _, _| play_bridge.send(MiniCommand::TogglePlay))
                            .child(
                                Icon::new(if playing {
                                    IconName::Pause
                                } else {
                                    IconName::Play
                                })
                                .size(px(14.)),
                            ),
                    )
                    .child(control(IconName::SkipForward, false, move |_| {
                        next_bridge.send(MiniCommand::Next)
                    }))
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme::text_3())
                            .child(format!("{}%", (snapshot.volume * 100.).round() as i32)),
                    ),
            )
    }
}

fn control(
    icon: IconName,
    active: bool,
    handler: impl Fn(&gpui_kit::ClickEvent) + 'static,
) -> AnyElement {
    div()
        .size(px(30.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(if active {
            theme::text()
        } else {
            theme::text_2()
        })
        .cursor_pointer()
        .hover(|style| style.bg(theme::surface_2()).text_color(theme::text()))
        .id(format!("mini-control-{icon:?}"))
        .on_click(move |event, _, _| handler(event))
        .child(Icon::new(icon).size(px(16.)))
        .into_any_element()
}
