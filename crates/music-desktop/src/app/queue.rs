use std::sync::Arc;

use gpui_kit::Context;
use music_core::Track;
use music_player::queue::PlayQueue;

use crate::app::DesktopApp;
use crate::model::{LoadStatus, PlaybackView, PlaylistView};

impl DesktopApp {
    pub fn play_from_search(
        &mut self,
        track: Track,
        candidates: Vec<Track>,
        cx: &mut Context<Self>,
    ) {
        self.state.playlist_view = PlaylistView::default();
        let queue_items: Vec<Track> = candidates
            .iter()
            .filter(|candidate| candidate.source == track.source)
            .cloned()
            .collect();
        self.rebuild_queue(queue_items, &track);
        self.start_track(track, candidates, cx);
    }

    pub fn play_from_list(&mut self, track: Track, tracks: Vec<Track>, cx: &mut Context<Self>) {
        self.state.playlist_view = PlaylistView::default();
        self.rebuild_queue(tracks.clone(), &track);
        self.start_track(track, tracks, cx);
    }

    /// 从歌单详情播放：保留 `playlist_view`，曲目右键菜单才能继续提供
    /// 「从歌单移除」等依赖当前歌单上下文的操作。
    pub fn play_from_playlist(&mut self, track: Track, tracks: Vec<Track>, cx: &mut Context<Self>) {
        self.rebuild_queue(tracks.clone(), &track);
        self.start_track(track, tracks, cx);
    }

    /// 队列曲目的共享快照。
    ///
    /// 虚拟列表与右键菜单需要持有一份列表上下文；这里按修订号缓存，
    /// 播放进度刷新时只克隆 `Arc`，不重复深拷贝整个队列。
    pub fn queue_snapshot(&mut self) -> Arc<[Track]> {
        let revision = self.queue.revision();
        let stale = self
            .queue_snapshot
            .as_ref()
            .map(|(cached, _)| *cached != revision)
            .unwrap_or(true);
        if stale {
            self.queue_snapshot = Some((revision, Arc::from(self.queue.items().to_vec())));
        }
        self.queue_snapshot
            .as_ref()
            .map(|(_, tracks)| Arc::clone(tracks))
            .unwrap_or_else(|| Arc::from([]))
    }

    /// 点击队列行切歌。
    ///
    /// 不在这里提前 `select`：解析失败时提前选中会让界面显示新曲目、
    /// 实际还在放旧音频。选中与替换都放到解析成功之后。
    pub fn play_queue_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(track) = self.queue.items().get(index).cloned() else {
            return;
        };
        let candidates = self.queue.items().to_vec();
        self.start_track(track, candidates, cx);
    }

    /// 把曲目插到当前曲目之后；连续调用保持先点先播。
    pub fn play_next_track(&mut self, track: Track, cx: &mut Context<Self>) {
        if self
            .queue
            .current()
            .is_some_and(|current| current.key() == track.key())
        {
            self.state.notice = Some("这首已经在播放".into());
            cx.notify();
            return;
        }
        let was_empty = self.queue.is_empty();
        self.queue.insert_next(track.clone());
        if was_empty {
            self.start_track(track, self.queue.items().to_vec(), cx);
        } else {
            cx.notify();
        }
    }

    /// 追加到队尾；空队列时直接开始播放。
    pub fn add_to_queue(&mut self, track: Track, cx: &mut Context<Self>) {
        let was_empty = self.queue.is_empty();
        self.queue.push(track.clone());
        if was_empty {
            self.start_track(track, self.queue.items().to_vec(), cx);
        } else {
            cx.notify();
        }
    }

    /// 整组曲目追加到队尾；队列为空时从第一首开始播放。
    ///
    /// 与「播放全部」不同，这里不会换掉已有队列，适合从歌单页把曲目
    /// 排到当前播放之后。
    pub fn enqueue_all(&mut self, tracks: Vec<Track>, cx: &mut Context<Self>) {
        let Some(first) = tracks.first().cloned() else {
            return;
        };
        let was_empty = self.queue.is_empty();
        let count = tracks.len();
        for track in tracks {
            self.queue.push(track);
        }
        if was_empty {
            self.queue.select(&first.key());
            self.start_track(first, self.queue.items().to_vec(), cx);
            return;
        }
        self.state.notice = Some(format!("已把 {count} 首加入播放队列"));
        cx.notify();
    }

    pub fn remove_queue_index(&mut self, index: usize, cx: &mut Context<Self>) {
        let was_current = self.queue.current_index() == Some(index);
        if self.queue.remove(index).is_none() {
            return;
        }
        if self.queue.is_empty() {
            self.player.stop();
            self.state.snapshot = self.player.snapshot();
            self.state.playback_view = PlaybackView::default();
            self.state.lyric = None;
            self.state.lyric_error = None;
            self.clear_artwork();
            self.system_media.clear_metadata();
            self.lastfm_tracker = None;
            cx.notify();
            return;
        }
        if was_current {
            if let Some(track) = self.queue.current().cloned() {
                self.start_track(track, self.queue.items().to_vec(), cx);
                return;
            }
        }
        cx.notify();
    }

    pub fn move_queue_item(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if self.queue.move_item(from, to) {
            cx.notify();
        }
    }

    pub(super) fn rebuild_queue(&mut self, items: Vec<Track>, current: &Track) {
        self.queue.clear();
        for item in items {
            self.queue.push(item);
        }
        if self.queue.select(&current.key()).is_none() {
            self.queue.push(current.clone());
            self.queue.select(&current.key());
        }
    }

    /// 启动时恢复上次的队列。
    ///
    /// 只恢复队列、当前项与播放模式，**不自动播放**：直链带短时效签名，
    /// 重启后需要重新解析，等用户点播放或切歌时再走正常的取流流程。
    pub fn restore_queue(
        &mut self,
        saved: music_store::config::QueueState,
        cx: &mut Context<Self>,
    ) {
        use music_player::queue::RepeatMode;

        let repeat = match saved.repeat.as_str() {
            "all" => RepeatMode::All,
            "one" => RepeatMode::One,
            _ => RepeatMode::Off,
        };
        self.queue = PlayQueue::restore(saved.tracks, saved.current, repeat, saved.shuffle);
        self.queue_snapshot = None;
        if let Some(track) = self.queue.current().cloned() {
            // 让播放条与正在播放页显示当前曲目，但保持暂停状态。
            self.reset_artwork();
            self.state.playback_view = PlaybackView {
                status: LoadStatus::Ready,
                target: Some(track.clone()),
                resolved: Some(track.clone()),
                availability: None,
                note: Some("已恢复上次的队列 · 点击播放继续".into()),
                error: None,
            };
            self.load_artwork(&track, cx);
            self.fetch_lyric(track.clone(), cx);
            self.ensure_current_tab(cx);
        }
        cx.notify();
    }
}
