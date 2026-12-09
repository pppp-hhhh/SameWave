//! 播放队列。
//!
//! 队列项始终是完整的 `Track`，包含 `source`。换源时上层替换当前项即可，
//! 队列位置与其他曲目不受影响。

use music_core::Track;
use rand::Rng;

/// 循环模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatMode {
    /// 播完即停。
    Off,
    /// 列表循环。
    All,
    /// 单曲循环。
    One,
}

impl RepeatMode {
    pub fn label(self) -> &'static str {
        match self {
            RepeatMode::Off => "顺序播放",
            RepeatMode::All => "列表循环",
            RepeatMode::One => "单曲循环",
        }
    }

    pub fn next(self) -> Self {
        match self {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        }
    }
}

/// 播放队列。
#[derive(Debug)]
pub struct PlayQueue {
    items: Vec<Track>,
    current: Option<usize>,
    repeat: RepeatMode,
    shuffle: bool,
    /// 队列内容修订号；用于让界面缓存曲目快照，避免每次重绘都深拷贝。
    revision: u64,
    /// 当前曲目之后连续插入的“下一首播放”数量。
    ///
    /// 这些曲目仍然物理存在于 `items` 中，只是插入位置按 FIFO 递增，
    /// 避免连续点击“下一首播放”时顺序被反转。
    play_next_count: usize,
}

impl Default for PlayQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayQueue {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            current: None,
            repeat: RepeatMode::Off,
            shuffle: false,
            revision: 0,
            play_next_count: 0,
        }
    }

    pub fn items(&self) -> &[Track] {
        &self.items
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// 队列内容的修订号；每次增删改选都会变化，用于判断是否需要重新持久化。
    pub fn revision_now(&self) -> u64 {
        self.revision
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn current(&self) -> Option<&Track> {
        self.current.and_then(|index| self.items.get(index))
    }

    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    pub fn set_repeat(&mut self, repeat: RepeatMode) {
        self.repeat = repeat;
        self.touch();
    }

    pub fn cycle_repeat(&mut self) -> RepeatMode {
        self.repeat = self.repeat.next();
        self.touch();
        self.repeat
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn set_shuffle(&mut self, shuffle: bool) {
        self.shuffle = shuffle;
        self.touch();
    }

    pub fn toggle_shuffle(&mut self) -> bool {
        self.shuffle = !self.shuffle;
        self.touch();
        self.shuffle
    }

    /// 追加到队尾，返回新位置。
    pub fn push(&mut self, track: Track) -> usize {
        self.items.push(track);
        self.touch();
        let index = self.items.len() - 1;
        if self.current.is_none() {
            self.current = Some(index);
        }
        index
    }

    /// 插入到当前曲目之后；队列为空时等价于追加。
    pub fn insert_next(&mut self, track: Track) -> usize {
        let Some(current) = self.current else {
            return self.push(track);
        };
        let index = (current + 1 + self.play_next_count).min(self.items.len());
        self.items.insert(index, track);
        self.touch();
        self.play_next_count += 1;
        index
    }

    /// 把指定位置的曲目移动到新位置；成功时返回 `true`。
    ///
    /// 手动重排会清空“下一首播放”的连续计数，之后再次插队从当前曲目后开始。
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        if from >= self.items.len() || to >= self.items.len() || from == to {
            return false;
        }
        let track = self.items.remove(from);
        self.items.insert(to, track);
        self.touch();
        if let Some(current) = self.current {
            self.current = Some(match current {
                _ if current == from => to,
                _ if from < current && to >= current => current - 1,
                _ if from > current && to <= current => current + 1,
                _ => current,
            });
        }
        self.play_next_count = 0;
        true
    }

    /// 移除指定位置。当前项被移除时自动落到同一位置的下一首。
    pub fn remove(&mut self, index: usize) -> Option<Track> {
        if index >= self.items.len() {
            return None;
        }
        let current = self.current;
        let removed = self.items.remove(index);
        self.touch();
        match current {
            _ if self.items.is_empty() => self.current = None,
            Some(current) if index < current => self.current = Some(current - 1),
            Some(current) if index == current => {
                self.current = Some(current.min(self.items.len() - 1));
            }
            _ => {}
        }
        match current {
            Some(current) if index > current && index <= current + self.play_next_count => {
                self.play_next_count -= 1;
            }
            Some(current) if index == current => self.play_next_count = 0,
            None => self.play_next_count = 0,
            _ => {}
        }
        if let Some(current) = self.current {
            let available = self.items.len().saturating_sub(current + 1);
            self.play_next_count = self.play_next_count.min(available);
        }
        Some(removed)
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.touch();
        self.current = None;
        self.play_next_count = 0;
    }

    /// 用一组新曲目替换整个队列，并选中第一首。
    ///
    /// 循环与随机模式保持不变；空输入等价于清空。
    pub fn replace_all(&mut self, tracks: Vec<Track>) {
        self.items = tracks;
        self.current = (!self.items.is_empty()).then_some(0);
        self.play_next_count = 0;
        self.touch();
    }

    /// 从持久化会话恢复完整队列；越界的当前项会被丢弃。
    pub fn restore(
        items: Vec<Track>,
        current: Option<usize>,
        repeat: RepeatMode,
        shuffle: bool,
    ) -> Self {
        let current = current.filter(|index| *index < items.len());
        Self {
            items,
            current,
            repeat,
            shuffle,
            revision: 0,
            play_next_count: 0,
        }
    }

    /// 按 `source:source_id` 选中曲目。
    pub fn select(&mut self, key: &str) -> Option<usize> {
        let index = self.items.iter().position(|track| track.key() == key)?;
        self.current = Some(index);
        self.touch();
        self.play_next_count = 0;
        Some(index)
    }

    /// 替换当前曲目（换源后保持队列位置）。
    pub fn replace_current(&mut self, track: Track) -> bool {
        let Some(current) = self.current else {
            return false;
        };
        let Some(slot) = self.items.get_mut(current) else {
            return false;
        };
        *slot = track;
        self.touch();
        true
    }

    /// 计算下一首位置；不改动当前状态。
    pub fn next_index(&self) -> Option<usize> {
        if self.items.is_empty() {
            return None;
        }
        let current = self.current.unwrap_or(0);
        match self.repeat {
            RepeatMode::One => Some(current),
            _ if self.shuffle && self.items.len() > 1 => {
                let candidate = rand::thread_rng().gen_range(0..self.items.len() - 1);
                Some(if candidate >= current {
                    candidate + 1
                } else {
                    candidate
                })
            }
            _ if current + 1 < self.items.len() => Some(current + 1),
            _ if self.repeat == RepeatMode::All => Some(0),
            _ => None,
        }
    }

    /// 前进到下一首。
    pub fn next(&mut self) -> Option<&Track> {
        let previous = self.current;
        let index = self.next_index()?;
        self.current = Some(index);
        self.touch();
        if previous.is_some_and(|current| index == current + 1) {
            self.play_next_count = self.play_next_count.saturating_sub(1);
        } else {
            self.play_next_count = 0;
        }
        self.items.get(index)
    }

    /// 计算上一首位置；随机模式下仍按列表顺序回退。
    pub fn prev_index(&self) -> Option<usize> {
        if self.items.is_empty() {
            return None;
        }
        let current = self.current.unwrap_or(0);
        match self.repeat {
            RepeatMode::One => Some(current),
            _ if current > 0 => Some(current - 1),
            _ if self.repeat == RepeatMode::All => Some(self.items.len() - 1),
            _ => None,
        }
    }

    pub fn prev(&mut self) -> Option<&Track> {
        let index = self.prev_index()?;
        self.current = Some(index);
        self.touch();
        self.play_next_count = 0;
        self.items.get(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_core::{Artist, PlatformId};

    fn track(id: &str) -> Track {
        Track {
            source: PlatformId::Netease,
            source_id: id.to_string(),
            title: format!("歌曲{id}"),
            artists: vec![Artist::new("测试歌手")],
            album: None,
            album_id: None,
            duration_secs: 180,
            cover_url: None,
            credits: Default::default(),
        }
    }

    #[test]
    fn push_selects_first_and_inserts_after_current() {
        let mut queue = PlayQueue::new();
        assert_eq!(queue.push(track("1")), 0);
        assert_eq!(queue.current_index(), Some(0));
        assert_eq!(queue.push(track("2")), 1);
        assert_eq!(queue.insert_next(track("3")), 1);
        assert_eq!(
            queue
                .items()
                .iter()
                .map(|t| t.source_id.as_str())
                .collect::<Vec<_>>(),
            ["1", "3", "2"]
        );
    }

    #[test]
    fn repeated_insert_next_stays_fifo() {
        let mut queue = PlayQueue::new();
        queue.push(track("1"));
        queue.push(track("4"));
        queue.insert_next(track("2"));
        queue.insert_next(track("3"));
        assert_eq!(
            queue
                .items()
                .iter()
                .map(|t| t.source_id.as_str())
                .collect::<Vec<_>>(),
            ["1", "2", "3", "4"]
        );

        assert_eq!(queue.next().map(|t| t.source_id.as_str()), Some("2"));
        queue.insert_next(track("5"));
        assert_eq!(
            queue
                .items()
                .iter()
                .map(|t| t.source_id.as_str())
                .collect::<Vec<_>>(),
            ["1", "2", "3", "5", "4"]
        );
    }

    #[test]
    fn move_item_keeps_current_on_same_track() {
        let mut queue = PlayQueue::new();
        queue.push(track("1"));
        queue.push(track("2"));
        queue.push(track("3"));
        queue.current = Some(1);
        assert!(queue.move_item(1, 0));
        assert_eq!(queue.current_index(), Some(0));
        assert_eq!(queue.current().map(|t| t.source_id.as_str()), Some("2"));
        assert_eq!(
            queue
                .items()
                .iter()
                .map(|t| t.source_id.as_str())
                .collect::<Vec<_>>(),
            ["2", "1", "3"]
        );
        assert!(!queue.move_item(1, 1));
        assert!(!queue.move_item(9, 0));
    }

    #[test]
    fn remove_decrements_pending_next_count() {
        let mut queue = PlayQueue::new();
        queue.push(track("1"));
        queue.push(track("2"));
        queue.insert_next(track("3"));
        queue.insert_next(track("4"));
        queue.remove(1);
        queue.insert_next(track("5"));
        assert_eq!(
            queue
                .items()
                .iter()
                .map(|t| t.source_id.as_str())
                .collect::<Vec<_>>(),
            ["1", "4", "5", "2"]
        );
    }

    #[test]
    fn next_respects_repeat_modes() {
        let mut queue = PlayQueue::new();
        queue.push(track("1"));
        queue.push(track("2"));
        queue.current = Some(1);
        assert!(queue.next().is_none());

        queue.set_repeat(RepeatMode::All);
        assert_eq!(queue.next().map(|t| t.source_id.as_str()), Some("1"));

        queue.set_repeat(RepeatMode::One);
        assert_eq!(queue.next().map(|t| t.source_id.as_str()), Some("1"));
    }

    #[test]
    fn prev_wraps_only_in_list_repeat() {
        let mut queue = PlayQueue::new();
        queue.push(track("1"));
        queue.push(track("2"));
        queue.current = Some(1);
        assert_eq!(queue.prev().map(|t| t.source_id.as_str()), Some("1"));

        queue.set_repeat(RepeatMode::All);
        assert_eq!(queue.prev().map(|t| t.source_id.as_str()), Some("2"));
    }

    #[test]
    fn remove_keeps_current_on_the_next_track() {
        let mut queue = PlayQueue::new();
        queue.push(track("1"));
        queue.push(track("2"));
        queue.push(track("3"));
        queue.current = Some(1);
        assert!(queue.remove(1).is_some());
        assert_eq!(queue.current().map(|t| t.source_id.as_str()), Some("3"));
        assert!(queue.remove(9).is_none());
    }

    #[test]
    fn replace_current_keeps_position() {
        let mut queue = PlayQueue::new();
        queue.push(track("1"));
        queue.push(track("2"));
        queue.current = Some(1);
        let mut other = track("9");
        other.source = PlatformId::Kugou;
        assert!(queue.replace_current(other));
        assert_eq!(queue.current_index(), Some(1));
        assert_eq!(queue.current().unwrap().source, PlatformId::Kugou);
    }

    #[test]
    fn replace_all_resets_queue_to_first_track() {
        let mut queue = PlayQueue::new();
        queue.push(track("1"));
        queue.push(track("2"));
        queue.insert_next(track("3"));
        queue.set_repeat(RepeatMode::All);

        queue.replace_all(vec![track("8"), track("9")]);

        assert_eq!(queue.current_index(), Some(0));
        assert_eq!(queue.repeat(), RepeatMode::All);
        assert_eq!(
            queue
                .items()
                .iter()
                .map(|track| track.source_id.as_str())
                .collect::<Vec<_>>(),
            ["8", "9"]
        );

        queue.replace_all(Vec::new());
        assert!(queue.is_empty());
        assert_eq!(queue.current_index(), None);
    }

    #[test]
    fn shuffle_never_returns_current() {
        let mut queue = PlayQueue::new();
        for id in ["1", "2", "3", "4"] {
            queue.push(track(id));
        }
        queue.set_shuffle(true);
        queue.current = Some(2);
        for _ in 0..50 {
            let next = queue.next_index().unwrap();
            assert_ne!(next, 2);
        }
    }

    #[test]
    fn restore_keeps_queue_position_and_rejects_out_of_range_current() {
        let queue =
            PlayQueue::restore(vec![track("1"), track("2")], Some(1), RepeatMode::All, true);
        assert_eq!(queue.current_index(), Some(1));
        assert_eq!(queue.repeat(), RepeatMode::All);
        assert!(queue.shuffle());

        let queue = PlayQueue::restore(vec![track("1")], Some(9), RepeatMode::One, false);
        assert_eq!(queue.current_index(), None);
    }

    #[test]
    fn revision_changes_when_queue_changes() {
        let mut queue = PlayQueue::new();
        let initial = queue.revision_now();
        queue.push(track("1"));
        let after_push = queue.revision_now();
        assert_ne!(after_push, initial);
        // 播放模式也要持久化，所以改模式同样算一次变化。
        queue.set_repeat(RepeatMode::All);
        let after_repeat = queue.revision_now();
        assert_ne!(after_repeat, after_push);
        queue.push(track("2"));
        queue.select(&track("1").key());
        let after_second = queue.revision_now();
        queue.select(&track("2").key());
        assert_ne!(queue.revision_now(), after_second);
    }
}
