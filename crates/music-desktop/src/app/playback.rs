use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{Context, Window};
use music_core::{Availability, PlatformId, SearchCategory, SearchHit, SearchQuery, Track};
use music_player::play::PlaybackState;
use music_player::queue::RepeatMode;
use music_service::aggregate::search_all;
use music_service::switch::resolve_playable;

use crate::app::DesktopApp;
use crate::model::{LoadStatus, PlaybackView};

impl DesktopApp {
    pub(super) fn start_track(
        &mut self,
        track: Track,
        candidates: Vec<Track>,
        cx: &mut Context<Self>,
    ) {
        self.collection_seq = self.collection_seq.wrapping_add(1);
        if track.source == PlatformId::Local {
            self.start_local(track, cx);
            return;
        }

        self.play_seq = self.play_seq.wrapping_add(1);
        let seq = self.play_seq;
        // 解析失败时回到原来的当前曲目，避免界面与声音分叉。
        let previous_key = self.queue.current().map(Track::key);
        self.reset_artwork();
        self.state.playback_view = PlaybackView {
            status: LoadStatus::Loading,
            target: Some(track.clone()),
            resolved: None,
            availability: None,
            note: None,
            error: None,
        };
        self.state.lyric = None;
        self.state.lyric_error = None;
        cx.notify();

        let platforms = Arc::clone(&self.platforms);
        let order = self.config.platform_order.clone();
        let quality = self.config.default_quality;
        let distinct_sources = candidates
            .iter()
            .map(|candidate| candidate.source)
            .collect::<HashSet<_>>()
            .len();
        let search_task = (distinct_sources < 2).then(|| {
            let platforms = Arc::clone(&platforms);
            let order = order.clone();
            let keyword = format!("{} {}", track.title, track.artist_names());
            self.spawn_network(async move {
                search_all(
                    &platforms,
                    &order,
                    &SearchQuery::new(keyword, SearchCategory::Song, 8),
                )
                .await
            })
        });
        let handle = self.spawn_network(async move {
            let mut candidates = candidates;
            let first = resolve_playable(&platforms, &track, &candidates, quality).await;
            match first {
                Ok(resolution) => {
                    if let Some(task) = search_task {
                        task.abort();
                    }
                    Ok(resolution)
                }
                Err(first_error) => {
                    let Some(task) = search_task else {
                        return Err(first_error);
                    };
                    let Ok(extra) = task.await else {
                        return Err(first_error);
                    };
                    let before = candidates.len();
                    for result in extra {
                        if let Ok(hits) = result.result {
                            candidates.extend(hits.into_iter().filter_map(|hit| match hit {
                                SearchHit::Track(track) => Some(track),
                                _ => None,
                            }));
                        }
                    }
                    if candidates.len() == before {
                        return Err(first_error);
                    }
                    resolve_playable(&platforms, &track, &candidates, quality)
                        .await
                        .or(Err(first_error))
                }
            }
        });

        let task = cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| {
                Err(music_service::switch::SwitchError::NoPlayableSource {
                    title: format!("任务异常: {error}"),
                })
            });
            let _ = this.update(cx, |app, cx| {
                if app.play_seq != seq {
                    return;
                }
                match result {
                    Ok(resolution) => {
                        // 解析成功后才切换当前曲目：失败时队列高亮与声音保持一致。
                        if app.queue.select(&resolution.target.key()).is_some() {
                            app.queue.replace_current(resolution.track.clone());
                        }
                        let duration =
                            Duration::from_secs(resolution.track.duration_secs.max(1).into());
                        app.player.load(
                            resolution.track.key(),
                            resolution.play_url.clone(),
                            duration,
                        );
                        let note = resolution.switch_note();
                        app.state.playback_view = PlaybackView {
                            status: LoadStatus::Ready,
                            target: Some(resolution.target.clone()),
                            resolved: Some(resolution.track.clone()),
                            availability: Some(resolution.availability.clone()),
                            note,
                            error: None,
                        };
                        app.system_media.set_metadata(&resolution.track);
                        app.begin_lastfm_track(&resolution.track, cx);
                        app.load_artwork(&resolution.track, cx);
                        app.fetch_lyric(resolution.track.clone(), cx);
                        app.ensure_current_tab(cx);
                    }
                    Err(error) => {
                        if let Some(previous) = previous_key.as_deref() {
                            app.queue.select(previous);
                        }
                        app.state.playback_view.status = LoadStatus::Failed;
                        app.state.playback_view.error = Some(error.to_string());
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    fn start_local(&mut self, track: Track, cx: &mut Context<Self>) {
        self.play_seq = self.play_seq.wrapping_add(1);
        self.load_artwork(&track, cx);
        self.state.playback_view = PlaybackView {
            status: LoadStatus::Ready,
            target: Some(track.clone()),
            resolved: Some(track.clone()),
            availability: Some(Availability::Playable),
            note: None,
            error: None,
        };
        self.state.lyric = None;
        self.state.lyric_error = None;
        match crate::local_lyric::load(Path::new(&track.source_id)) {
            Ok(lyric) => self.state.set_lyric(lyric),
            Err(error) => self.state.lyric_error = Some(error),
        }
        self.system_media.set_metadata(&track);
        self.begin_lastfm_track(&track, cx);
        let duration = Duration::from_secs(track.duration_secs.max(1).into());
        self.player.load_file(
            track.key(),
            PathBuf::from(track.source_id.clone()),
            duration,
        );
        cx.notify();
    }

    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        if self.queue.current().is_none() {
            if let Some(first) = self.queue.items().first().cloned() {
                self.queue.select(&first.key());
                self.start_track(first, self.queue.items().to_vec(), cx);
            }
            return;
        }
        self.player.toggle();
        cx.notify();
    }

    pub fn play_next(&mut self, cx: &mut Context<Self>) {
        if let Some(track) = self.queue.next().cloned() {
            let candidates = self.queue.items().to_vec();
            self.start_track(track, candidates, cx);
        }
    }

    pub fn play_prev(&mut self, cx: &mut Context<Self>) {
        if let Some(track) = self.queue.prev().cloned() {
            let candidates = self.queue.items().to_vec();
            self.start_track(track, candidates, cx);
        }
    }

    /// 单个按钮循环切换播放模式：顺序 → 列表循环 → 单曲循环 → 随机。
    pub fn cycle_play_mode(&mut self, cx: &mut Context<Self>) {
        let (shuffle, repeat) = next_play_mode(self.queue.shuffle(), self.queue.repeat());
        self.queue.set_shuffle(shuffle);
        self.queue.set_repeat(repeat);
        cx.notify();
    }

    /// 鼠标进入音量按钮或展开条时立即展开；离开后短暂延迟再收起，
    /// 让指针从按钮移动到竖条的过程中不会来回闪烁。
    pub fn hover_volume(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.volume_hover_task = None;
        if hovered {
            if !self.state.volume_popup_open {
                self.state.volume_popup_open = true;
                cx.notify();
            }
            return;
        }

        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(220))
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.state.volume_popup_open {
                    app.state.volume_popup_open = false;
                    cx.notify();
                }
            });
        });
        self.volume_hover_task = Some(task);
    }

    pub fn close_playbar_popups(&mut self, cx: &mut Context<Self>) {
        if self.state.volume_popup_open {
            self.state.volume_popup_open = false;
            cx.notify();
        }
    }

    pub fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        let volume = volume.clamp(0.0, 1.0);
        self.player.set_volume(volume);
        self.state.snapshot.volume = volume;
        self.config.volume = Some(volume);
        if volume > 0.05 {
            self.state.volume_before_mute = volume;
        }
        cx.notify();
    }

    pub fn toggle_mute(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.state.snapshot.volume;
        let next = if current > 0.05 {
            self.state.volume_before_mute = current;
            0.0
        } else {
            self.state.volume_before_mute.clamp(0.05, 1.0)
        };
        self.set_volume(next, cx);
        self.volume_slider
            .update(cx, |state, cx| state.set_value(next, window, cx));
    }

    fn playback_duration(&self) -> Duration {
        if !self.state.snapshot.duration.is_zero() {
            self.state.snapshot.duration
        } else {
            self.current_track()
                .map(|track| Duration::from_secs(track.duration_secs.into()))
                .unwrap_or_default()
        }
    }

    pub(super) fn preview_seek(&mut self, fraction: f32, cx: &mut Context<Self>) {
        let duration = self.playback_duration();
        if duration.is_zero() {
            return;
        }
        self.state.snapshot.position = seek_target(fraction, duration);
        cx.notify();
    }

    pub(super) fn commit_seek(&mut self, fraction: f32, cx: &mut Context<Self>) {
        let duration = self.playback_duration();
        if duration.is_zero() {
            return;
        }
        let target = seek_target(fraction, duration);
        self.player.seek(target);
        self.state.snapshot.position = target;
        cx.notify();
    }

    pub fn seek_to(&mut self, target: Duration, cx: &mut Context<Self>) {
        let duration = self.playback_duration();
        if duration.is_zero() {
            return;
        }
        let target = target.min(duration);
        self.player.seek(target);
        self.state.snapshot.position = target;
        cx.notify();
    }

    pub(super) fn adjust_volume(
        &mut self,
        delta: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = (self.state.snapshot.volume + delta).clamp(0.0, 1.0);
        self.set_volume(next, cx);
        self.volume_slider
            .update(cx, |state, cx| state.set_value(next, window, cx));
    }

    pub fn clear_queue(&mut self, cx: &mut Context<Self>) {
        self.state.queue_clear_armed = false;
        self.queue.clear();
        self.player.stop();
        self.state.snapshot = self.player.snapshot();
        self.state.lyric = None;
        self.state.lyric_error = None;
        self.system_media.clear_metadata();
        self.lastfm_tracker = None;
        cx.notify();
    }

    /// 清空队列的二次确认：第一次点击只进入待确认，3 秒内再次点击才清空。
    ///
    /// 队列页的「清空」紧挨播放模式按钮，单次点击就丢掉整个队列太容易误触。
    pub fn request_clear_queue(&mut self, cx: &mut Context<Self>) {
        if !self.state.queue_clear_armed {
            self.state.queue_clear_armed = true;
            cx.notify();
            let task = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let _ = this.update(cx, |app, cx| {
                    if app.state.queue_clear_armed {
                        app.state.queue_clear_armed = false;
                        cx.notify();
                    }
                });
            });
            self.tasks.push(task);
            return;
        }
        self.clear_queue(cx);
    }

    pub(super) fn start_playback_ticker(&mut self, window: &Window, cx: &mut Context<Self>) {
        let task = cx.spawn_in(window, async move |this, cx| {
            let mut ticks = 0_u64;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                ticks = ticks.wrapping_add(1);
                let force_media_sync = ticks % 2 == 0;
                let keep_going = this.update_in(cx, |app, window, cx| {
                    // 队列有变化（切歌、增删、拖动、改模式）就防抖保存一次。
                    if app.queue.revision_now() != app.saved_queue_revision {
                        app.saved_queue_revision = app.queue.revision_now();
                        app.schedule_queue_persist(cx);
                    }
                    let commands = app.mini_commands.try_iter().collect::<Vec<_>>();
                    for command in commands {
                        app.handle_mini_command(command, window, cx);
                    }
                    for action in app.tray.drain_actions() {
                        app.handle_tray_action(action, window, cx);
                    }
                    for action in app.global_shortcuts.drain_actions() {
                        app.handle_shortcut_action(action, window, cx);
                    }
                    let events = app.system_media.drain_events();
                    for event in events {
                        app.handle_system_media_event(event, window, cx);
                    }
                    let previous = app.state.snapshot.clone();
                    let next = app.player.snapshot();
                    let finished_now = previous.state != PlaybackState::Finished
                        && next.state == PlaybackState::Finished;
                    let changed = previous.state != next.state
                        || previous.position != next.position
                        || previous.duration != next.duration
                        || previous.volume != next.volume
                        || previous.error != next.error
                        || previous.warning != next.warning;
                    app.state.snapshot = next;
                    app.sync_mini_player(cx);
                    app.system_media.sync_playback(
                        app.state.snapshot.state,
                        app.state.snapshot.position,
                        app.state.snapshot.duration,
                        force_media_sync,
                    );
                    app.maybe_scrobble_lastfm(cx);
                    if finished_now && app.queue.next_index().is_some() {
                        app.play_next(cx);
                    }
                    if changed {
                        cx.notify();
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
}

pub(super) fn seek_target(fraction: f32, duration: Duration) -> Duration {
    let total = duration.as_secs_f32();
    if !total.is_finite() || total <= 0.0 {
        return Duration::ZERO;
    }
    Duration::from_secs_f32((fraction.clamp(0.0, 1.0) * total).min(total))
}

pub(super) fn next_play_mode(shuffle: bool, repeat: RepeatMode) -> (bool, RepeatMode) {
    match (shuffle, repeat) {
        (false, RepeatMode::Off) => (false, RepeatMode::All),
        (false, RepeatMode::All) => (false, RepeatMode::One),
        (false, RepeatMode::One) => (true, RepeatMode::Off),
        (true, _) => (false, RepeatMode::Off),
    }
}
