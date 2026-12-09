//! 桌面端动作。
//!
//! 菜单项把完整曲目与上下文塞进 Action，避免再用「最后右键了哪一行」
//! 之类的全局临时状态。

use gpui_kit::Action;
use music_core::Track;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum TrackCommand {
    PlayNow,
    PlayNext,
    AddToQueue,
    ToggleLike,
    PlayAlbum,
    OpenArtist,
    CopyInfo,
    RemoveFromQueue(usize),
    MoveInQueue {
        from: usize,
        to: usize,
    },
    AddToPlaylist {
        playlist_id: String,
        playlist_name: String,
    },
    RemoveFromPlaylist {
        playlist_id: String,
        playlist_name: String,
    },
}

#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = samewave, no_json)]
pub struct TrackAction {
    pub track: Track,
    pub command: TrackCommand,
    /// 页面曲目是只读上下文，多个菜单动作共享同一份数据。
    ///
    /// 菜单只在实际点击时把它展开成 `Vec`，避免每一行都复制整份歌单。
    pub queue: Arc<[Track]>,
    pub queue_index: Option<usize>,
}

gpui_kit::actions!(
    samewave,
    [
        PlayPause,
        NextTrack,
        PrevTrack,
        VolumeUp,
        VolumeDown,
        ToggleLikeCurrent,
        FocusSearch,
        OpenNowPlaying,
        ToggleMiniPlayer,
        ToggleTheme,
        OpenSettings,
        QuitApp,
        CloseOverlay,
        GoBack
    ]
);
