use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{Context, Window};
use music_core::{PlatformId, Track};

use crate::app::DesktopApp;
use crate::model::{LoadStatus, NowArtwork, NowTab, Page};

use super::LastFmTracker;

/// 封面加载通知的合并窗口（毫秒）。
const COVER_NOTIFY_WINDOW_MS: u64 = 120;

impl DesktopApp {
    /// 把歌词数据推给歌词面板；只有真的变了才让面板重绘。
    ///
    /// 面板是独立实体：滚动动画重绘时不会带着封面、播放条一起重建，
    /// 这是歌词滚动能否跟上 120Hz 触控板的关键。进度不在这里同步，
    /// 否则会和 [`Self::start_lyric_ticker`] 的实时位置互相覆盖。
    pub(super) fn sync_lyric_panel(&mut self, cx: &mut Context<Self>) {
        let data = self.state.lyric.clone();
        let error = self.state.lyric_error.clone();
        self.lyric_panel.update(cx, |panel, cx| {
            if panel.set_lyric(data, error) {
                cx.notify();
            }
        });
    }

    /// 歌词专用的高频进度同步。
    ///
    /// 播放 ticker 是 400ms 一跳，歌词跟随不能等它：这里每 50ms 直接读播放器
    /// 的实时位置，只在正在播放页的歌词标签下推送，其余时间空转。
    pub(super) fn start_lyric_ticker(&mut self, window: &Window, cx: &mut Context<Self>) {
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let keep_going = this.update_in(cx, |app, _window, cx| {
                    // 封面请求跟进 100ms 的心跳，比 400ms 的播放 ticker 快得多，
                    // 翻页或滚动后新出现的封面能立刻开始下载。
                    app.pump_cover_requests(cx);
                    if app.state.page == Page::NowPlaying && app.state.now_tab == NowTab::Now {
                        let position = app.player.snapshot().position;
                        app.lyric_panel.update(cx, |panel, cx| {
                            if panel.set_position(position) {
                                cx.notify();
                            }
                        });
                    }
                    true
                });
                if keep_going.is_err() {
                    break;
                }
            }
        });
        self.tasks.push(task);
    }

    /// 每轮只取少量列表封面 URL，避免初次进入页面时同时发起几十个请求。
    pub(super) fn pump_cover_requests(&mut self, cx: &mut Context<Self>) {
        // 队列里的请求一次全部发出；真正的并发上限由下载端的信号量控制，
        // 不再靠这里每轮只取 8 个来节流。
        for url in self.artwork_loader.take_cover_requests() {
            let loader = self.artwork_loader.clone();
            let handle = self.spawn_network(async move { loader.load_thumb(&url).await });
            let task = cx.spawn(async move |this, cx| {
                let result = handle
                    .await
                    .unwrap_or_else(|error| Err(format!("封面任务异常: {error}")));
                let _ = this.update(cx, |app, cx| match result {
                    Ok(_) => {
                        // 一批封面往往同时下载完成：把通知合并到一个时间窗口里，
                        // 窗口结束只重绘一次，而不是每张封面都重建整页。
                        app.schedule_cover_notify(cx);
                    }
                    Err(error) => tracing::debug!("列表封面加载失败: {error}"),
                });
            });
            self.tasks.push(task);
        }
    }

    fn schedule_cover_notify(&mut self, cx: &mut Context<Self>) {
        if self.cover_notify_task.is_some() {
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(COVER_NOTIFY_WINDOW_MS))
                .await;
            let _ = this.update(cx, |app, cx| {
                app.cover_notify_task = None;
                if let Some(mini) = &app.mini_view {
                    mini.update(cx, |_, cx| cx.notify());
                }
                cx.notify();
            });
        });
        self.cover_notify_task = Some(task);
    }

    pub(super) fn reset_artwork(&mut self) {
        self.artwork_seq = self.artwork_seq.wrapping_add(1);
        self.state.now_artwork = NowArtwork {
            status: LoadStatus::Idle,
            image: None,
            vinyl: None,
            color: None,
            error: None,
        };
    }

    pub(super) fn clear_artwork(&mut self) {
        self.artwork_seq = self.artwork_seq.wrapping_add(1);
        self.state.now_artwork = NowArtwork::default();
    }

    pub(super) fn load_artwork(&mut self, track: &Track, cx: &mut Context<Self>) {
        let Some(url) = track
            .cover_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(str::to_string)
        else {
            self.reset_artwork();
            cx.notify();
            return;
        };

        self.artwork_seq = self.artwork_seq.wrapping_add(1);
        let seq = self.artwork_seq;
        self.state.now_artwork = NowArtwork {
            status: LoadStatus::Loading,
            image: None,
            vinyl: None,
            color: None,
            error: None,
        };
        cx.notify();

        let loader = self.artwork_loader.clone();
        let handle = self.spawn_network(async move { loader.load(&url).await });
        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("封面任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                if app.artwork_seq != seq {
                    return;
                }
                match result {
                    Ok(artwork) => {
                        app.state.now_artwork.status = LoadStatus::Ready;
                        app.state.now_artwork.image = Some(artwork.image);
                        app.state.now_artwork.vinyl = artwork.vinyl;
                        app.state.now_artwork.color = Some(artwork.color);
                        app.state.now_artwork.error = None;
                    }
                    Err(error) => {
                        app.state.now_artwork.status = LoadStatus::Failed;
                        app.state.now_artwork.image = None;
                        app.state.now_artwork.vinyl = None;
                        app.state.now_artwork.color = None;
                        app.state.now_artwork.error = Some(error);
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    pub(super) fn begin_lastfm_track(&mut self, track: &Track, cx: &mut Context<Self>) {
        let Some(client) = self.lastfm.clone() else {
            self.lastfm_tracker = None;
            return;
        };
        self.lastfm_tracker = Some(LastFmTracker {
            track_key: track.key(),
            track: track.clone(),
            scrobble_queued: false,
            scrobbled: false,
        });
        let track = track.clone();
        let handle = self.spawn_network(async move { client.now_playing(&track).await });
        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("Last.fm 任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                if let Err(error) = result {
                    app.lastfm_status = format!("Now Playing 发送失败: {error}");
                } else {
                    app.lastfm_status = "正在同步 Last.fm".into();
                    cx.notify();
                }
            });
        });
        self.tasks.push(task);
    }

    pub(super) fn maybe_scrobble_lastfm(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.lastfm.clone() else {
            return;
        };
        let Some(current) = self.current_track() else {
            return;
        };
        let current_key = current.key();
        let (track, key) = {
            let Some(tracker) = self.lastfm_tracker.as_mut() else {
                return;
            };
            if tracker.scrobble_queued || tracker.scrobbled || current_key != tracker.track_key {
                return;
            }
            if !crate::lastfm::should_scrobble(
                self.state.snapshot.duration,
                self.state.snapshot.position,
            ) {
                return;
            }
            tracker.scrobble_queued = true;
            (tracker.track.clone(), tracker.track_key.clone())
        };
        let timestamp = crate::lastfm::unix_now();
        let handle = self.spawn_network(async move { client.scrobble(&track, timestamp).await });
        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("Last.fm 任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                let current = app
                    .lastfm_tracker
                    .as_ref()
                    .map(|tracker| tracker.track_key.clone());
                if current.as_deref() != Some(key.as_str()) {
                    return;
                }
                match result {
                    Ok(()) => {
                        if let Some(tracker) = app.lastfm_tracker.as_mut() {
                            tracker.scrobbled = true;
                        }
                        app.lastfm_status = "已 scrobble 到 Last.fm".into();
                    }
                    Err(error) => {
                        app.lastfm_status = format!("Scrobble 失败: {error}");
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    pub(super) fn fetch_lyric(&mut self, track: Track, cx: &mut Context<Self>) {
        if track.source == PlatformId::Local {
            self.state.lyric = None;
            self.state.lyric_error = None;
            match crate::local_lyric::load(Path::new(&track.source_id)) {
                Ok(lyric) => self.state.set_lyric(lyric),
                Err(error) => self.state.lyric_error = Some(error),
            }
            cx.notify();
            return;
        }
        let platforms = Arc::clone(&self.platforms);
        let key = track.key();
        let handle = self.spawn_network(async move {
            let Some(platform) = platforms.get(&track.source) else {
                return Err("歌词所属平台适配器缺失".to_string());
            };
            platform
                .lyric(&track)
                .await
                .map_err(|error| error.to_string())
        });
        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("歌词任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                let still_current =
                    app.queue.current().map(Track::key).as_deref() == Some(key.as_str());
                if !still_current {
                    return;
                }
                match result {
                    Ok(lyric) => app.state.set_lyric(lyric),
                    Err(error) => {
                        app.state.lyric = None;
                        app.state.lyric_error = Some(error);
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }
}
