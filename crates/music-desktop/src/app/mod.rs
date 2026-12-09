//! 桌面端主视图与业务编排。
//!
//! 按职责拆分为导航、搜索、队列与播放、媒体加载、歌单编辑、会话与设置、
//! 标签页数据、桌面壳层与渲染等子模块；所有子模块共享同一个 `DesktopApp`。

mod actions;
mod init;
mod media;
mod navigation;
mod playback;
mod playlist_editor;
mod queue;
mod render;
mod search;
pub(crate) use search::search_hit_category;
mod session;
mod settings;
mod shell;
mod tabs;

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::slider::SliderState;
use gpui_kit::{AnyWindowHandle, Entity, FocusHandle, Subscription, Task};
use music_adapter::PlatformMap;
use music_core::Track;
use music_local::LocalLibrary;
use music_player::queue::PlayQueue;
use music_store::config::{AppConfig, ConfigStore};
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;

use crate::artwork::ArtworkLoader;
use crate::global_shortcuts::GlobalShortcuts;
use crate::lastfm::LastFmClient;
use crate::mini::{MiniBridge, MiniCommand, MiniPlayerView};
use crate::model::DesktopState;
use crate::pages::nowplaying::lyrics::LyricPanel;
use crate::system_media::SystemMedia;
use crate::tray::SystemTray;

pub struct DesktopApp {
    pub platforms: Arc<PlatformMap>,
    pub config_store: Option<ConfigStore>,
    pub config: AppConfig,
    pub local: LocalLibrary,
    pub player: music_player::play::AudioPlayer,
    pub queue: PlayQueue,
    queue_snapshot: Option<(u64, Arc<[Track]>)>,
    pub state: DesktopState,
    pub search_input: Entity<InputState>,
    pub local_input: Entity<InputState>,
    pub comment_input: Entity<TextareaState>,
    pub playlist_name_input: Entity<InputState>,
    pub playlist_tags_input: Entity<InputState>,
    pub playlist_desc_input: Entity<TextareaState>,
    pub global_shortcuts: GlobalShortcuts,
    pub system_media: SystemMedia,
    pub tray: SystemTray,
    pub lastfm_status: String,
    lastfm: Option<LastFmClient>,
    lastfm_tracker: Option<LastFmTracker>,
    mini_bridge: MiniBridge,
    mini_commands: std::sync::mpsc::Receiver<MiniCommand>,
    mini_view: Option<Entity<MiniPlayerView>>,
    mini_window: Option<AnyWindowHandle>,
    pub progress_slider: Entity<SliderState>,
    pub volume_slider: Entity<SliderState>,
    /// 歌词面板：独立实体，滚动动画只重绘歌词，不带动整页。
    pub lyric_panel: Entity<LyricPanel>,
    /// 音量条因悬停展开后，延迟收起的任务。
    volume_hover_task: Option<Task<()>>,
    /// 封面加载完成后的合并通知任务：一个窗口内只重绘一次。
    cover_notify_task: Option<Task<()>>,
    /// 队列变化后的防抖保存任务：短时间内多次变化只写一次配置。
    queue_persist_task: Option<Task<()>>,
    /// 上次已保存的队列修订号，用来判断队列是否有新变化。
    saved_queue_revision: u64,
    /// 各虚拟列表在多次重绘之间复用的滚动位置。
    pub list_scrolls: HashMap<&'static str, gpui_kit::base::VirtualListScrollHandle>,
    pub root_focus: FocusHandle,
    pub runtime: Runtime,
    pub tasks: Vec<Task<()>>,
    pub play_seq: u64,
    /// 会话巡检代次；旧的巡检结果返回时若代次已变则丢弃。
    session_seq: u64,
    collection_seq: u64,
    artwork_loader: ArtworkLoader,
    artwork_seq: u64,
    pub(crate) search_suggest_seq: u64,
    _subscriptions: Vec<Subscription>,
}

struct LastFmTracker {
    track_key: String,
    track: Track,
    scrobble_queued: bool,
    scrobbled: bool,
}

impl DesktopApp {
    pub(crate) fn spawn_network<F, T>(&self, future: F) -> JoinHandle<T>
    where
        F: std::future::Future<Output = T> + Send + 'static,
        T: Send + 'static,
    {
        self.runtime.spawn(future)
    }
}

#[cfg(test)]
mod tests {
    use super::playback::{next_play_mode, seek_target};
    use music_player::queue::RepeatMode;
    use std::time::Duration;

    #[test]
    fn seek_target_maps_and_clamps_fraction() {
        assert_eq!(
            seek_target(0.5, Duration::from_secs(100)),
            Duration::from_secs(50)
        );
        assert_eq!(seek_target(-0.2, Duration::from_secs(100)), Duration::ZERO);
        assert_eq!(
            seek_target(1.4, Duration::from_secs(100)),
            Duration::from_secs(100)
        );
        assert_eq!(seek_target(0.5, Duration::ZERO), Duration::ZERO);
    }

    #[test]
    fn play_mode_cycles_sequence_list_one_shuffle() {
        let (shuffle, repeat) = next_play_mode(false, RepeatMode::Off);
        assert!(!shuffle);
        assert_eq!(repeat, RepeatMode::All);

        let (shuffle, repeat) = next_play_mode(shuffle, repeat);
        assert!(!shuffle);
        assert_eq!(repeat, RepeatMode::One);

        let (shuffle, repeat) = next_play_mode(shuffle, repeat);
        assert!(shuffle);
        assert_eq!(repeat, RepeatMode::Off);

        let (shuffle, repeat) = next_play_mode(shuffle, repeat);
        assert!(!shuffle);
        assert_eq!(repeat, RepeatMode::Off);
    }
}
