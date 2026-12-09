use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, IntoElement, ParentElement, Render, Styled, Window, deferred, div, px,
};
use music_core::PlatformStatus;
use music_store::config::Theme;

use crate::actions::{
    CloseOverlay, FocusSearch, GoBack, NextTrack, OpenNowPlaying, OpenSettings, PlayPause,
    PrevTrack, QuitApp, ToggleLikeCurrent, ToggleMiniPlayer, ToggleTheme, TrackAction, VolumeDown,
    VolumeUp,
};
use crate::app::DesktopApp;
use crate::model::Page;
use crate::theme;

use super::settings::resolve_theme_light;

impl DesktopApp {
    fn render_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        match self.state.page {
            Page::Home => self.page_home(cx),
            Page::Discover => self.page_discover(cx),
            Page::Library => self.page_library(cx),
            Page::Search => self.page_search(cx),
            Page::Local => self.page_local(cx),
            Page::Artist => self.page_artist(cx),
            Page::Mv => self.page_mv(cx),
            Page::Collection => self.page_collection(cx),
            Page::Playlist => self.page_playlist(cx),
            Page::NowPlaying => self.page_now_playing(cx),
            Page::Login => self.page_login(cx),
            Page::Settings => self.page_settings(cx),
        }
    }

    pub(crate) fn account_name(&self) -> Option<String> {
        self.state
            .sessions
            .iter()
            .find_map(|session| match &session.status {
                Ok(PlatformStatus::LoggedIn { account, .. }) => Some(account.clone()),
                _ => None,
            })
    }

    pub fn avatar_initial(&self) -> String {
        self.account_name()
            .and_then(|name| name.chars().next().map(|ch| ch.to_string()))
            .unwrap_or_else(|| "合".into())
    }

    pub fn status_line(&self) -> String {
        let logged_in = self
            .state
            .sessions
            .iter()
            .filter(|session| session.is_logged_in())
            .count();
        if self.state.sessions.is_empty() {
            "正在检查三个平台的登录态".into()
        } else {
            format!(
                "三个平台并发 · {logged_in}/3 已登录 · 用时 {:.2} 秒",
                self.state.sessions_elapsed_ms as f32 / 1000.
            )
        }
    }

    fn render_notice(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(notice) = self.state.notice.clone() else {
            return div().into_any_element();
        };
        div()
            .absolute()
            .top(px(20.))
            .right(px(28.))
            .max_w(px(520.))
            .rounded(theme::full_radius())
            .bg(theme::surface_2())
            .px(px(18.))
            .py(px(11.))
            .text_size(px(12.))
            .text_color(theme::text_2())
            .cursor_pointer()
            .hover(|style| style.bg(theme::surface_3()).text_color(theme::text()))
            .id("app-notice")
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.notice = None;
                cx.notify();
            }))
            .child(notice)
            .into_any_element()
    }
}

impl Render for DesktopApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.watch_window_close(window, cx);
        if self.config.window.is_some() {
            // 只恢复一次：把保存的位置尺寸交还给窗口，然后清掉，避免每帧重复设置。
            if let Some(placement) = self.config.window.take() {
                window.resize(gpui_kit::Size {
                    width: px(placement.width),
                    height: px(placement.height),
                });
            }
        }
        if self.config.theme == Theme::System {
            let light = resolve_theme_light(Theme::System, window);
            if light != self.state.effective_light {
                self.state.effective_light = light;
                theme::set_light_mode(light);
                gpui_kit::component::Theme::change(
                    if light {
                        gpui_kit::component::ThemeMode::Light
                    } else {
                        gpui_kit::component::ThemeMode::Dark
                    },
                    None,
                    cx,
                );
            }
        }
        // 歌词内容可能已经在后台任务里换好，这里把最新数据推给独立面板。
        self.sync_lyric_panel(cx);
        let page = self.render_page(cx);
        let notice = self.render_notice(cx);
        let playlist_editor = self.render_playlist_editor(cx);
        let immersive = self.state.page == Page::NowPlaying;
        let mut content = div().size_full().flex();
        if !immersive {
            content = content.child(self.render_rail(cx));
        }
        content = content.child(
            div()
                .flex_1()
                .h_full()
                .min_w_0()
                .relative()
                .child(page)
                .child(deferred(self.render_playbar(cx)).with_priority(1)),
        );
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(theme::bg())
            .text_color(theme::text())
            .key_context("SameWave")
            .track_focus(&self.root_focus)
            .on_action(cx.listener(|this, _: &PlayPause, _, cx| this.toggle_play(cx)))
            .on_action(cx.listener(|this, _: &NextTrack, _, cx| this.play_next(cx)))
            .on_action(cx.listener(|this, _: &PrevTrack, _, cx| this.play_prev(cx)))
            .on_action(
                cx.listener(|this, _: &VolumeUp, window, cx| this.adjust_volume(0.05, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &VolumeDown, window, cx| {
                    this.adjust_volume(-0.05, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ToggleLikeCurrent, _, cx| {
                if let Some(track) = this.current_track() {
                    this.toggle_liked(track, cx);
                }
            }))
            .on_action(
                cx.listener(|this, _: &FocusSearch, window, cx| this.focus_search(window, cx)),
            )
            .on_action(cx.listener(|this, _: &OpenNowPlaying, _, cx| {
                this.open_now_playing(crate::model::NowTab::Now, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleMiniPlayer, _, cx| {
                this.open_mini_player(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleTheme, window, cx| {
                this.toggle_theme(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| {
                this.go(Page::Settings, cx);
            }))
            .on_action(cx.listener(|_this, _: &QuitApp, _, cx| cx.quit()))
            .on_action(cx.listener(|this, _: &GoBack, _, cx| this.go_back(cx)))
            .on_action(
                cx.listener(|this, _: &CloseOverlay, _, cx| this.close_overlay_or_go_back(cx)),
            )
            .on_action(
                cx.listener(|this, action: &TrackAction, _, cx| {
                    this.handle_track_action(action, cx)
                }),
            )
            .child(content)
            .child(notice)
            .child(deferred(playlist_editor).with_priority(3))
    }
}
