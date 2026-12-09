extern crate gpui_kit as gpui;

mod actions;
mod app;
mod artwork;
mod components;
mod global_shortcuts;
mod lastfm;
mod local_lyric;
mod mini;
mod model;
mod pages;
mod system_media;
mod theme;
mod tray;

use gpui_kit::*;

use actions::{
    CloseOverlay, FocusSearch, GoBack, NextTrack, OpenNowPlaying, OpenSettings, PlayPause,
    PrevTrack, QuitApp, ToggleLikeCurrent, ToggleMiniPlayer, ToggleTheme, VolumeDown, VolumeUp,
};
use app::DesktopApp;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "music_desktop=info".into()),
        )
        .init();

    application().with_assets(assets::AllAssets).run(|cx| {
        init(cx);
        gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);
        cx.bind_keys([
            KeyBinding::new("cmd-p", PlayPause, Some("SameWave")),
            KeyBinding::new("cmd-right", NextTrack, Some("SameWave")),
            KeyBinding::new("cmd-left", PrevTrack, Some("SameWave")),
            KeyBinding::new("cmd-up", VolumeUp, Some("SameWave")),
            KeyBinding::new("cmd-down", VolumeDown, Some("SameWave")),
            KeyBinding::new("cmd-shift-l", ToggleLikeCurrent, Some("SameWave")),
            KeyBinding::new("cmd-k", FocusSearch, Some("SameWave")),
            KeyBinding::new("cmd-shift-n", OpenNowPlaying, Some("SameWave")),
            KeyBinding::new("cmd-shift-m", ToggleMiniPlayer, Some("SameWave")),
            KeyBinding::new("cmd-shift-t", ToggleTheme, Some("SameWave")),
            KeyBinding::new("cmd-,", OpenSettings, Some("SameWave")),
            KeyBinding::new("cmd-q", QuitApp, Some("SameWave")),
            KeyBinding::new("escape", CloseOverlay, Some("SameWave")),
            KeyBinding::new("cmd-[", GoBack, Some("SameWave")),
        ]);

        cx.set_menus(vec![Menu {
            name: "SameWave".into(),
            items: vec![
                MenuItem::action("播放 / 暂停", PlayPause),
                MenuItem::action("上一首", PrevTrack),
                MenuItem::action("下一首", NextTrack),
                MenuItem::separator(),
                MenuItem::action("正在播放", OpenNowPlaying),
                MenuItem::action("迷你播放器", ToggleMiniPlayer),
                MenuItem::action("设置", OpenSettings),
                MenuItem::separator(),
                MenuItem::action("切换主题", ToggleTheme),
                MenuItem::separator(),
                MenuItem::action("退出 SameWave", QuitApp),
            ],
            disabled: false,
        }]);

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point {
                    x: px(120.).into(),
                    y: px(80.).into(),
                },
                size: Size {
                    width: px(1280.).into(),
                    height: px(800.).into(),
                },
            })),
            window_min_size: Some(Size {
                width: px(1100.).into(),
                height: px(700.).into(),
            }),
            titlebar: Some(TitlebarOptions {
                title: Some("SameWave".into()),
                appears_transparent: true,
                traffic_light_position: Some(Point {
                    x: px(18.),
                    y: px(18.),
                }),
            }),
            ..Default::default()
        };

        open_window(options, cx, |window, cx| {
            cx.new(|cx| DesktopApp::new(window, cx))
        })
        .expect("failed to open SameWave desktop window");
    });
}
