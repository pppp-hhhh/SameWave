//! 播放队列、歌词、会话恢复与播放控制。

use super::*;

impl App {
    pub(super) fn play_track(&mut self, track: Track, tx: &UnboundedSender<AppEvent>) {
        self.play_track_at(track, None, tx);
    }

    pub(super) fn play_track_at(
        &mut self,
        track: Track,
        resume_at: Option<Duration>,
        tx: &UnboundedSender<AppEvent>,
    ) {
        if track.source.is_local() {
            self.play_local_track(track, resume_at);
            return;
        }

        let key = track.key();
        if self.queue.select(&key).is_none() {
            let _ = self.queue.insert_next(track.clone());
            let _ = self.queue.select(&key);
        }

        let candidates = self.candidates();
        self.play_seq += 1;
        let seq = self.play_seq;
        self.pending_key = Some(key);
        self.restored_position = None;
        self.pending_seek = resume_at;
        self.preparing = true;
        self.finished_handled = false;
        self.error = None;
        self.lyrics = LyricsState::Loading;
        self.now_playing = Some(NowPlaying {
            track: track.clone(),
            availability: None,
            switched_from: None,
            note: None,
        });
        self.log(format!(
            "{}{} - {}",
            if resume_at.is_some() {
                "从上次位置继续: "
            } else {
                "准备播放: "
            },
            track.title,
            track.artist_names()
        ));
        self.player.stop();

        let platforms = Arc::clone(&self.platforms);
        let quality = self.quality;
        let tx = tx.clone();
        tokio::spawn(async move {
            let result = resolve_playback(platforms, track, candidates, quality)
                .await
                .map_err(|error| format!("{error:#}"));
            let _ = tx.send(AppEvent::Prepared { seq, result });
        });
    }

    pub(super) fn play_local_track(&mut self, track: Track, resume_at: Option<Duration>) {
        let path = PathBuf::from(&track.source_id);
        if !path.is_file() {
            let message = format!("本地文件不存在: {}", path.display());
            self.error = Some(message.clone());
            self.lyrics = LyricsState::None;
            self.log(message);
            return;
        }

        let key = track.key();
        if self.queue.select(&key).is_none() {
            let _ = self.queue.insert_next(track.clone());
            let _ = self.queue.select(&key);
        }

        self.play_seq = self.play_seq.wrapping_add(1);
        self.pending_key = None;
        self.restored_position = None;
        self.pending_seek = None;
        self.preparing = false;
        self.finished_handled = false;
        self.error = None;
        self.lyrics = LyricsState::Unsupported;
        self.now_playing = Some(NowPlaying {
            track: track.clone(),
            availability: Some(Availability::Playable),
            switched_from: None,
            note: Some("本地文件 · 直接读盘".into()),
        });
        self.log(format!(
            "{}{} - {}",
            if resume_at.is_some() {
                "从上次位置继续: "
            } else {
                "本地播放: "
            },
            track.title,
            track.artist_names()
        ));

        self.player.stop();
        let duration = Duration::from_secs(u64::from(track.duration_secs));
        self.player.load_file(track.key(), path, duration);
        if let Some(position) = resume_at {
            if !duration.is_zero() {
                self.player.seek(position.min(duration));
            }
        }
    }

    pub(super) fn on_prepared(
        &mut self,
        seq: u64,
        result: Result<ResolvedPlayback, String>,
        tx: &UnboundedSender<AppEvent>,
    ) {
        if seq != self.play_seq {
            return;
        }
        self.preparing = false;
        let resolved = match result {
            Ok(resolved) => resolved,
            Err(error) => {
                self.pending_seek = None;
                self.error = Some(error.clone());
                self.lyrics = LyricsState::None;
                self.log(error);
                return;
            }
        };

        if let Some(key) = self.pending_key.take() {
            if self.queue.select(&key).is_some() {
                self.queue.replace_current(resolved.track.clone());
            }
        }
        if let Some(now) = self.now_playing.as_mut() {
            now.track = resolved.track.clone();
            now.availability = Some(resolved.availability.clone());
            now.switched_from = resolved.switched_from;
            now.note = resolved.note.clone();
        }

        if resolved.switched_from.is_some() {
            self.log(format!(
                "已换源到 {}：{}",
                resolved.track.source.display_name(),
                resolved.track.title
            ));
        } else {
            self.log(format!(
                "{} 取流成功（{}）",
                resolved.track.source.display_name(),
                resolved.url.quality
            ));
        }
        if resolved.url.quality != self.quality {
            self.log(format!(
                "请求 {}，平台返回 {}",
                self.quality, resolved.url.quality
            ));
        }
        if let Some(note) = resolved.note.as_deref() {
            self.log(note.to_string());
        }

        let duration = Duration::from_secs(resolved.track.duration_secs.max(1) as u64);
        self.player
            .load(resolved.track.key(), resolved.url, duration);
        if let Some(position) = self.pending_seek.take() {
            self.player.seek(position.min(duration));
        }
        self.start_lyrics(resolved.track, resolved.lyrics_fallback, seq, tx);
    }

    pub(super) fn start_lyrics(
        &mut self,
        track: Track,
        fallback: Option<Track>,
        seq: u64,
        tx: &UnboundedSender<AppEvent>,
    ) {
        self.lyrics = LyricsState::Loading;
        let platforms = Arc::clone(&self.platforms);
        let tx = tx.clone();
        tokio::spawn(async move {
            let primary = fetch_lyric(&platforms, &track).await;
            let result = if matches!(primary, LyricResult::Ready(_)) {
                primary
            } else if let Some(fallback) = fallback {
                match fetch_lyric(&platforms, &fallback).await {
                    LyricResult::Ready(lyric) => LyricResult::Ready(lyric),
                    _ => primary,
                }
            } else {
                primary
            };
            let _ = tx.send(AppEvent::LyricsDone { seq, result });
        });
    }

    pub(super) fn on_lyrics_done(&mut self, seq: u64, result: LyricResult) {
        if seq != self.play_seq {
            return;
        }
        self.lyrics = match result {
            LyricResult::Ready(lyric) => LyricsState::Ready(LyricCursor::new(lyric)),
            LyricResult::Empty => LyricsState::Empty,
            LyricResult::Unsupported => LyricsState::Unsupported,
            LyricResult::Failed(error) => LyricsState::Failed(error),
        };
    }

    pub(super) fn on_finished(&mut self, tx: &UnboundedSender<AppEvent>) {
        if self.queue.repeat() == music_player::queue::RepeatMode::One {
            if let Some(track) = self.queue.current().cloned() {
                self.play_track(track, tx);
            }
            return;
        }
        if let Some(track) = self.queue.next().cloned() {
            self.play_track(track, tx);
        } else {
            self.log("队列播放结束");
        }
    }

    pub(super) fn candidates(&self) -> Vec<Track> {
        let mut seen = HashSet::new();
        let mut tracks = Vec::new();
        for track in self
            .search_items
            .iter()
            .filter_map(SearchItem::as_track)
            .chain(self.catalog_tracks.iter())
            .chain(self.playlist_tracks.iter())
            .chain(self.queue.items())
            .filter(|track| !track.source.is_local())
        {
            if seen.insert(track.key()) {
                tracks.push(track.clone());
            }
        }
        tracks
    }

    pub(super) fn current_track(&self) -> Option<Track> {
        self.now_playing
            .as_ref()
            .map(|now| now.track.clone())
            .or_else(|| self.queue.current().cloned())
    }

    pub(super) fn toggle_focus(&mut self) {
        self.focus = match self.focus {
            Focus::Results => Focus::Queue,
            Focus::Queue => Focus::Results,
        };
        if self.focus == Focus::Queue {
            self.queue_index = self.queue.current_index().unwrap_or(0);
        }
    }

    pub(super) fn list_len(&self) -> usize {
        match self.focus {
            Focus::Results => self
                .active_result_platform()
                .map(|id| self.result_count_for_platform(id))
                .unwrap_or(0),
            Focus::Queue => self.queue.len(),
        }
    }

    pub(super) fn move_selection(&mut self, delta: isize) {
        let len = self.list_len();
        if len == 0 {
            return;
        }
        match self.focus {
            Focus::Results => {
                let Some(id) = self.active_result_platform() else {
                    return;
                };
                let index = self.result_indices.entry(id).or_insert(0);
                let next = (*index as isize + delta).clamp(0, len as isize - 1);
                *index = next as usize;
            }
            Focus::Queue => {
                let next = (self.queue_index as isize + delta).clamp(0, len as isize - 1);
                self.queue_index = next as usize;
            }
        }
    }

    pub(super) fn move_result_column(&mut self, delta: isize) {
        if self.focus != Focus::Results {
            return;
        }
        if self.platform_scope.is_some() {
            self.log("当前作用域只有一个平台；按 c 切换到全部平台后可浏览三列");
            return;
        }
        let columns = self.result_columns();
        let Some(current_id) = self.active_result_platform() else {
            return;
        };
        let current = columns.iter().position(|id| *id == current_id).unwrap_or(0);
        let next = (current as isize + delta).rem_euclid(columns.len() as isize) as usize;
        self.result_platform = Some(columns[next]);
        self.log(format!(
            "结果列: {}（{} 条）",
            columns[next].display_name(),
            self.result_count_for_platform(columns[next])
        ));
    }

    pub(super) fn select_edge(&mut self, end: bool) {
        let len = self.list_len();
        if len == 0 {
            return;
        }
        let index = if end { len - 1 } else { 0 };
        match self.focus {
            Focus::Results => {
                if let Some(id) = self.active_result_platform() {
                    self.result_indices.insert(id, index);
                }
            }
            Focus::Queue => self.queue_index = index,
        }
    }

    pub(super) fn selected_track(&self) -> Option<Track> {
        match self.focus {
            Focus::Results => self.selected_result_track(),
            Focus::Queue => self.queue.items().get(self.queue_index).cloned(),
        }
    }

    pub(super) fn toggle_like_selected_or_playing(&mut self, tx: &UnboundedSender<AppEvent>) {
        let track = self
            .selected_track()
            .or_else(|| self.now_playing.as_ref().map(|now| now.track.clone()));
        let Some(track) = track else {
            self.log("当前没有可切换红心的曲目");
            return;
        };
        self.toggle_like_for_track(track, tx);
    }

    pub(super) fn play_selected(&mut self, tx: &UnboundedSender<AppEvent>) {
        match self.focus {
            Focus::Results => self.open_selected_search_item(tx),
            Focus::Queue => {
                let Some(track) = self.selected_track() else {
                    return;
                };
                let _ = self.queue.select(&track.key());
                self.play_track(track, tx);
            }
        }
    }

    pub(super) fn add_selected_to_queue(&mut self) {
        if self.focus != Focus::Results {
            self.log("a 只用于搜索结果；按 Tab 回到搜索结果后再试");
            return;
        }
        let Some(item) = self.selected_result_item() else {
            self.log("当前没有可加入队列的曲目");
            return;
        };
        let Some(track) = item.as_track().cloned() else {
            self.log("当前选中的是专辑或歌手；Enter 可打开详情，a 只加入歌曲");
            return;
        };
        let index = self.queue.push(track.clone());
        self.queue_index = index;
        self.log(format!(
            "已加入队列：{} - {}",
            track.title,
            track.artist_names()
        ));
    }

    pub(super) fn remove_selected_from_queue(&mut self, tx: &UnboundedSender<AppEvent>) {
        if self.focus != Focus::Queue {
            self.log("d 只用于播放队列；按 Tab 切到队列后再试");
            return;
        }
        let was_current = self.queue.current_index() == Some(self.queue_index);
        let had_next = self.queue_index + 1 < self.queue.len();
        let was_active = matches!(
            self.snapshot.state,
            PlaybackState::Playing | PlaybackState::Loading
        );
        let Some(track) = self.queue.remove(self.queue_index) else {
            self.log("播放队列为空");
            return;
        };
        if self.queue_index >= self.queue.len() && self.queue_index > 0 {
            self.queue_index -= 1;
        }
        self.dirty = true;
        if was_current {
            self.clear_stopped_playback();
            if was_active {
                if had_next {
                    if let Some(next) = self.queue.current().cloned() {
                        self.play_track(next, tx);
                    }
                } else if self.queue.repeat() == RepeatMode::All {
                    if let Some(first) = self.queue.items().first().cloned() {
                        let _ = self.queue.select(&first.key());
                        self.queue_index = 0;
                        self.play_track(first, tx);
                    }
                }
            }
        }
        self.log(format!(
            "已移出队列：{} - {}",
            track.title,
            track.artist_names()
        ));
    }

    /// 删除当前播放项后立即清空播放器与待取流状态，避免 UI 停在已不存在的曲目。
    pub(super) fn clear_stopped_playback(&mut self) {
        self.player.stop();
        self.play_seq = self.play_seq.wrapping_add(1);
        self.pending_key = None;
        self.restored_position = None;
        self.pending_seek = None;
        self.preparing = false;
        self.finished_handled = false;
        self.now_playing = None;
        self.lyrics = LyricsState::None;
        self.error = None;
        self.snapshot = PlaybackSnapshot {
            volume: self.snapshot.volume,
            ..PlaybackSnapshot::default()
        };
    }

    pub(super) fn toggle_playback(&mut self, tx: &UnboundedSender<AppEvent>) {
        if let Some(position) = self.restored_position.take() {
            if let Some(track) = self.current_track() {
                self.play_track_at(track, Some(position), tx);
            }
            return;
        }
        if self.now_playing.is_none() {
            if let Some(track) = self.queue.current().cloned() {
                self.play_track(track, tx);
            }
            return;
        }
        self.player.toggle();
    }

    pub(super) fn next_track(&mut self, tx: &UnboundedSender<AppEvent>) {
        if let Some(track) = self.queue.next().cloned() {
            self.play_track(track, tx);
        } else {
            self.log("没有下一首");
        }
    }

    pub(super) fn prev_track(&mut self, tx: &UnboundedSender<AppEvent>) {
        if let Some(track) = self.queue.prev().cloned() {
            self.play_track(track, tx);
        } else {
            self.log("没有上一首");
        }
    }

    pub(super) fn seek_by(&mut self, seconds: i64) {
        let current = self
            .restored_position
            .unwrap_or(self.snapshot.position)
            .as_secs() as i64;
        let target = Duration::from_secs((current + seconds).max(0) as u64);
        if let Some(position) = &mut self.restored_position {
            let duration = self
                .now_playing
                .as_ref()
                .map(|now| Duration::from_secs(now.track.duration_secs.max(1) as u64))
                .unwrap_or(Duration::ZERO);
            *position = target.min(duration);
            self.snapshot.position = *position;
        } else {
            self.player.seek(target);
        }
    }

    pub(super) fn adjust_volume(&mut self, delta: f32) {
        let volume = (self.snapshot.volume + delta).clamp(0.0, 1.0);
        self.snapshot.volume = volume;
        self.player.set_volume(volume);
        self.log(format!("音量 {}%", (volume * 100.0).round() as u32));
    }

    pub(super) fn replay_current(&mut self, tx: &UnboundedSender<AppEvent>) {
        if let Some(track) = self.current_track() {
            self.play_track(track, tx);
        }
    }

    pub(super) fn nudge_lyrics(&mut self, delta_ms: i64) {
        let offset = if let LyricsState::Ready(cursor) = &mut self.lyrics {
            cursor.nudge_offset_ms(delta_ms);
            Some(cursor.offset_ms())
        } else {
            None
        };
        if let Some(offset) = offset {
            self.log(format!("歌词偏移 {:+.1}s", offset as f32 / 1000.0));
        }
    }
}
