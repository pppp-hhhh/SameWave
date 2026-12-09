use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{Context, Window, px};
use music_store::config::Theme;

use crate::app::DesktopApp;
use crate::global_shortcuts::ShortcutAction;
use crate::mini::{MiniCommand, MiniPlayerView, MiniSnapshot};
use crate::tray::TrayAction;

impl DesktopApp {
    pub(super) fn close_overlay_or_go_back(&mut self, cx: &mut Context<Self>) {
        if self.state.write_comment_open
            || self.state.playlist_editor.is_some()
            || self.state.volume_popup_open
        {
            self.state.write_comment_open = false;
            self.state.playlist_editor = None;
            self.state.volume_popup_open = false;
            cx.notify();
        } else {
            self.go_back(cx);
        }
    }

    pub(super) fn handle_tray_action(
        &mut self,
        action: TrayAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            TrayAction::Show => {
                window.activate_window();
                cx.activate(true);
            }
            TrayAction::MiniPlayer => self.open_mini_player(cx),
            TrayAction::PlayPause => self.toggle_play(cx),
            TrayAction::Next => self.play_next(cx),
            TrayAction::Previous => self.play_prev(cx),
            TrayAction::ToggleTheme => {
                let next = if self.state.effective_light {
                    Theme::Dark
                } else {
                    Theme::Light
                };
                self.set_theme(next, window, cx);
            }
            TrayAction::Quit => cx.quit(),
        }
    }

    pub fn open_mini_player(&mut self, cx: &mut Context<Self>) {
        if let Some(view) = self.mini_view.clone() {
            let window_alive = self
                .mini_window
                .map(|handle| {
                    handle
                        .update(cx, |_, window, _| window.activate_window())
                        .is_ok()
                })
                .unwrap_or(false);
            view.update(cx, |_, cx| cx.notify());
            if window_alive {
                self.sync_mini_player(cx);
                return;
            }
            self.mini_view = None;
            self.mini_window = None;
        }

        let bridge = self.mini_bridge.clone();
        let options = gpui_kit::WindowOptions {
            window_bounds: Some(gpui_kit::WindowBounds::Windowed(gpui_kit::Bounds {
                origin: gpui_kit::Point {
                    x: px(160.).into(),
                    y: px(120.).into(),
                },
                size: gpui_kit::Size {
                    width: px(390.).into(),
                    height: px(178.).into(),
                },
            })),
            window_min_size: Some(gpui_kit::Size {
                width: px(360.).into(),
                height: px(158.).into(),
            }),
            titlebar: Some(gpui_kit::TitlebarOptions {
                title: Some("SameWave Mini".into()),
                appears_transparent: true,
                traffic_light_position: Some(gpui_kit::Point {
                    x: px(14.),
                    y: px(14.),
                }),
            }),
            ..Default::default()
        };
        match gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| MiniPlayerView::new(bridge))) {
            Ok((handle, view)) => {
                self.mini_window = Some(handle);
                self.mini_view = Some(view);
                self.sync_mini_player(cx);
            }
            Err(error) => {
                self.state.notice = Some(format!("打开迷你播放器失败: {error}"));
                cx.notify();
            }
        }
    }

    pub(super) fn sync_mini_player(&mut self, cx: &mut Context<Self>) {
        let track = self
            .state
            .playback_view
            .resolved
            .clone()
            .or_else(|| self.current_track());
        let liked = track
            .as_ref()
            .map(|track| self.state.liked_keys.contains(&track.key()))
            .unwrap_or(false);
        self.mini_bridge.update(MiniSnapshot {
            track,
            state: self.state.snapshot.state,
            position: self.state.snapshot.position,
            duration: self.state.snapshot.duration,
            volume: self.state.snapshot.volume,
            liked,
        });
        if let Some(view) = self.mini_view.clone() {
            view.update(cx, |_, cx| cx.notify());
        }
    }

    pub(super) fn handle_mini_command(
        &mut self,
        command: MiniCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            MiniCommand::TogglePlay => self.toggle_play(cx),
            MiniCommand::Previous => self.play_prev(cx),
            MiniCommand::Next => self.play_next(cx),
            MiniCommand::ToggleLike => {
                if let Some(track) = self.current_track() {
                    self.toggle_liked(track, cx);
                }
            }
            MiniCommand::ShowMain => {
                window.activate_window();
                cx.activate(true);
            }
        }
    }

    pub(super) fn handle_shortcut_action(
        &mut self,
        action: ShortcutAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            ShortcutAction::PlayPause => self.toggle_play(cx),
            ShortcutAction::Next => self.play_next(cx),
            ShortcutAction::Previous => self.play_prev(cx),
            ShortcutAction::VolumeUp => self.adjust_volume(0.05, window, cx),
            ShortcutAction::VolumeDown => self.adjust_volume(-0.05, window, cx),
        }
    }

    pub(super) fn handle_system_media_event(
        &mut self,
        event: souvlaki::MediaControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use souvlaki::{MediaControlEvent, SeekDirection};
        match event {
            MediaControlEvent::Play => {
                if self.queue.current().is_some() {
                    self.player.play();
                } else {
                    self.toggle_play(cx);
                }
            }
            MediaControlEvent::Pause => self.player.pause(),
            MediaControlEvent::Toggle => self.toggle_play(cx),
            MediaControlEvent::Next => self.play_next(cx),
            MediaControlEvent::Previous => self.play_prev(cx),
            MediaControlEvent::Stop => {
                self.player.stop();
                self.state.snapshot = self.player.snapshot();
            }
            MediaControlEvent::Seek(direction) => {
                let step = Duration::from_secs(10);
                let position = match direction {
                    SeekDirection::Forward => self.state.snapshot.position.saturating_add(step),
                    SeekDirection::Backward => self.state.snapshot.position.saturating_sub(step),
                };
                self.seek_to(position, cx);
            }
            MediaControlEvent::SeekBy(direction, amount) => {
                let position = match direction {
                    SeekDirection::Forward => self.state.snapshot.position.saturating_add(amount),
                    SeekDirection::Backward => self.state.snapshot.position.saturating_sub(amount),
                };
                self.seek_to(position, cx);
            }
            MediaControlEvent::SetPosition(position) => self.seek_to(position.0, cx),
            MediaControlEvent::SetVolume(volume) => {
                let volume = volume.clamp(0.0, 1.0) as f32;
                self.set_volume(volume, cx);
                self.volume_slider
                    .update(cx, |state, cx| state.set_value(volume, window, cx));
                self.system_media.sync_mpris_volume(volume);
            }
            MediaControlEvent::Raise => {
                window.activate_window();
                cx.activate(true);
            }
            MediaControlEvent::Quit => cx.quit(),
            MediaControlEvent::OpenUri(uri) => {
                self.state.notice = Some(format!("系统请求打开链接，桌面端未自动处理: {uri}"));
            }
        }
        cx.notify();
    }
}
