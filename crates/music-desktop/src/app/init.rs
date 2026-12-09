use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Window};

use music_adapter::{build_platforms, build_platforms_with_overrides};
use music_local::LocalLibrary;
use music_player::queue::PlayQueue;
use music_store::config::{AppConfig, ConfigStore};

use crate::app::DesktopApp;
use crate::artwork::{ArtworkLoader, DiskCache};
use crate::global_shortcuts::GlobalShortcuts;
use crate::lastfm::LastFmClient;
use crate::mini::MiniBridge;
use crate::model::DesktopState;
use crate::pages::nowplaying::lyrics::LyricPanel;
use crate::system_media::SystemMedia;
use crate::theme;
use crate::tray::SystemTray;

use super::settings::resolve_theme_light;

/// 缓存根目录：用户设置优先，否则用配置目录下的默认位置。
fn cache_root(config: &AppConfig) -> std::path::PathBuf {
    config
        .cache_dir
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| music_store::config::config_dir().map(|dir| dir.join("cache")))
        .unwrap_or_else(|| std::env::temp_dir().join("samewave-cache"))
}

/// 列表封面加载器：在缓存目录下挂一块受「缓存上限」约束的磁盘缓存。
fn cover_loader(config: &AppConfig) -> ArtworkLoader {
    ArtworkLoader::default().with_disk_cache(DiskCache::new(
        cache_root(config).join("cover-cache"),
        config.cache_limit_mb,
    ))
}

impl DesktopApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("创建网络运行时失败");

        let platforms = Arc::new(match build_platforms() {
            Ok(platforms) => platforms,
            Err(error) => {
                tracing::warn!("平台注册失败，桌面端以空注册表启动: {error}");
                build_platforms_with_overrides(None, None, None)
            }
        });

        let (config_store, config, config_error) = match ConfigStore::from_default_path() {
            Ok(store) => match store.load_or_create() {
                Ok(config) => (Some(store), config, None),
                Err(error) => (
                    Some(store),
                    AppConfig::default(),
                    Some(format!("读取配置失败: {error}")),
                ),
            },
            Err(error) => (
                None,
                AppConfig::default(),
                Some(format!("配置目录不可用: {error}")),
            ),
        };
        let effective_light = resolve_theme_light(config.theme, window);
        let artwork_loader = cover_loader(&config);
        theme::set_light_mode(effective_light);
        gpui_kit::component::Theme::change(
            if effective_light {
                gpui_kit::component::ThemeMode::Light
            } else {
                gpui_kit::component::ThemeMode::Dark
            },
            None,
            cx,
        );

        let (local, local_error) = match LocalLibrary::load_default() {
            Ok(local) => (local, None),
            Err(error) => (
                LocalLibrary::new(),
                Some(format!("读取本地库失败: {error}")),
            ),
        };

        let (lastfm, lastfm_status, lastfm_error) = match LastFmClient::from_env() {
            Ok(Some(client)) => {
                let status = client.status().to_string();
                (Some(client), status, None)
            }
            Ok(None) => (
                None,
                "未配置（需要 LASTFM_API_KEY / LASTFM_API_SECRET / LASTFM_SESSION_KEY）".into(),
                None,
            ),
            Err(error) => (None, error.clone(), Some(error)),
        };
        let (mini_bridge, mini_commands) = MiniBridge::new();

        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("搜索歌曲、歌手、专辑"));
        let local_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("筛选本地曲目、歌手或专辑"));
        let comment_input = cx.new(|cx| TextareaState::new(window, cx).placeholder("说点什么…"));
        let playlist_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("给歌单起个名字"));
        let playlist_tags_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("标签，用逗号分隔"));
        let playlist_desc_input =
            cx.new(|cx| TextareaState::new(window, cx).placeholder("写一段歌单简介…"));
        let root_focus = cx.focus_handle();
        let progress_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(1.0)
                .step(0.001)
                .default_value(0.0)
        });
        let volume_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(1.0)
                .step(0.01)
                .default_value(config.volume.unwrap_or(0.7).clamp(0.0, 1.0))
        });

        // 歌词面板通过回调把「跳转播放」与「提示」交回主视图，自己不持有播放器。
        let app_entity = cx.entity();
        let on_seek = {
            let app_entity = app_entity.clone();
            Arc::new(
                move |target: std::time::Duration, _window: &mut Window, cx: &mut gpui_kit::App| {
                    let _ = app_entity.update(cx, |app, cx| app.seek_to(target, cx));
                },
            )
                as Arc<dyn Fn(std::time::Duration, &mut Window, &mut gpui_kit::App) + 'static>
        };
        let on_notice = Arc::new(
            move |notice: String, _window: &mut Window, cx: &mut gpui_kit::App| {
                let _ = app_entity.update(cx, |app, cx| {
                    app.state.notice = Some(notice);
                    cx.notify();
                });
            },
        ) as Arc<dyn Fn(String, &mut Window, &mut gpui_kit::App) + 'static>;
        let lyric_panel = cx.new(|_| LyricPanel::new(on_seek, on_notice));

        let search_subscription = cx.subscribe_in(
            &search_input,
            window,
            |this, input, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => {
                    this.state.search_keyword = input.read(cx).value().to_string();
                    this.update_search_suggestions(cx);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.run_search(cx),
                _ => {}
            },
        );
        let local_subscription = cx.subscribe_in(
            &local_input,
            window,
            |this, input, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.state.local_view.keyword = input.read(cx).value().to_string();
                    cx.notify();
                }
            },
        );
        let comment_subscription = cx.subscribe_in(
            &comment_input,
            window,
            |this, input, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.state.comment_draft = input.read(cx).value().to_string();
                    cx.notify();
                }
            },
        );

        let mut state = DesktopState::default();
        state.notice = local_error.or(config_error).or(lastfm_error);
        state.effective_light = effective_light;
        // 恢复上次退出时停留的页面；找不到或已失效时回到首页。
        if let Some(page) = config
            .last_page
            .as_deref()
            .and_then(crate::model::Page::parse)
        {
            state.page = page;
        }
        let initial_volume = config.volume.unwrap_or(0.7).clamp(0.0, 1.0);
        let cache_limit_mb = config.cache_limit_mb;
        let cache_dir = cache_root(&config);
        state.snapshot.volume = initial_volume;

        let mut app = Self {
            platforms,
            config_store,
            config,
            local,
            player: {
                let mut player = music_player::play::AudioPlayer::new();
                // 网络音频边播边缓存，受设置里的「缓存上限」约束；
                // 启动时先回收一次，避免上次运行留下的文件无限增长。
                let audio_cache = cache_dir.join("audio-cache");
                DiskCache::new(audio_cache.clone(), cache_limit_mb).prune();
                player = player.with_audio_cache(audio_cache);
                player.set_volume(initial_volume);
                player
            },
            queue: PlayQueue::new(),
            queue_snapshot: None,
            state,
            search_input,
            local_input,
            comment_input,
            playlist_name_input,
            playlist_tags_input,
            playlist_desc_input,
            global_shortcuts: GlobalShortcuts::new(),
            system_media: SystemMedia::new(),
            tray: SystemTray::new(),
            lastfm_status,
            lastfm,
            lastfm_tracker: None,
            mini_bridge,
            mini_commands,
            mini_view: None,
            mini_window: None,
            progress_slider: progress_slider.clone(),
            volume_slider: volume_slider.clone(),
            lyric_panel,
            volume_hover_task: None,
            cover_notify_task: None,
            queue_persist_task: None,
            saved_queue_revision: u64::MAX,
            list_scrolls: HashMap::new(),
            root_focus: root_focus.clone(),
            runtime,
            tasks: Vec::new(),
            play_seq: 0,
            session_seq: 0,
            collection_seq: 0,
            artwork_loader,
            artwork_seq: 0,
            search_suggest_seq: 0,
            _subscriptions: vec![
                search_subscription,
                local_subscription,
                comment_subscription,
            ],
        };

        let progress_subscription =
            cx.subscribe(&progress_slider, |this, _, event, cx| match event {
                SliderEvent::Change(value) => this.preview_seek(value.end(), cx),
                SliderEvent::Release(value) => this.commit_seek(value.end(), cx),
            });
        let volume_subscription = cx.subscribe(&volume_slider, |this, _, event, cx| match event {
            SliderEvent::Change(value) | SliderEvent::Release(value) => {
                this.set_volume(value.end(), cx);
            }
        });
        app._subscriptions.push(progress_subscription);
        app._subscriptions.push(volume_subscription);
        // 恢复上次的播放队列（不自动播放，等用户点播放再取流）。
        root_focus.focus(window, cx);
        app.refresh_sessions(cx);
        app.refresh_home(cx);
        app.refresh_library(cx);
        // 恢复上次的播放队列（不自动播放，等用户点播放再取流）；
        // 放在会话刷新之后，避免恢复时触发的话题请求与启动请求重叠。
        if let Some(saved) = app.config.queue.clone() {
            app.restore_queue(saved, cx);
        }
        app.start_playback_ticker(window, cx);
        app.start_lyric_ticker(window, cx);
        app
    }
}
