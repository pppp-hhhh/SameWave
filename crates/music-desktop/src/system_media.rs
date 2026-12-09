//! 系统媒体控制。
//!
//! macOS 通过 Now Playing / 媒体键，Linux 通过 MPRIS。控制器只镜像播放器
//! 的真实状态：曲目换源后传的是最终解析到的平台曲目，不伪造播放状态。

use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use music_core::Track;
use music_player::play::PlaybackState;
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};

pub struct SystemMedia {
    controls: Option<MediaControls>,
    events: Receiver<MediaControlEvent>,
    current_track: Option<String>,
    last_playback: Option<PlaybackState>,
    error: Option<String>,
}

impl SystemMedia {
    pub fn new() -> Self {
        let (sender, events) = mpsc::channel();
        let config = PlatformConfig {
            display_name: "SameWave",
            dbus_name: "com.samewave.player",
            // Windows 需要 HWND；当前桌面端主要支持 macOS/Linux，Windows 会
            // 以明确的初始化错误降级，不影响应用内播放。
            hwnd: None,
        };
        match MediaControls::new(config) {
            Ok(mut controls) => {
                let error = controls
                    .attach(move |event| {
                        let _ = sender.send(event);
                    })
                    .err()
                    .map(|error| format!("系统媒体事件注册失败: {error}"));
                Self {
                    controls: Some(controls),
                    events,
                    current_track: None,
                    last_playback: None,
                    error,
                }
            }
            Err(error) => Self {
                controls: None,
                events,
                current_track: None,
                last_playback: None,
                error: Some(format!("系统媒体控制不可用: {error}")),
            },
        }
    }

    pub fn available(&self) -> bool {
        self.controls.is_some() && self.error.is_none()
    }

    pub fn status(&self) -> String {
        if let Some(error) = &self.error {
            error.clone()
        } else if self.controls.is_some() {
            if cfg!(target_os = "linux") {
                "MPRIS 已连接".into()
            } else if cfg!(target_os = "macos") {
                "Now Playing / 媒体键已连接".into()
            } else {
                "系统媒体控制已连接".into()
            }
        } else {
            "系统媒体控制不可用".into()
        }
    }

    pub fn set_metadata(&mut self, track: &Track) {
        let Some(controls) = self.controls.as_mut() else {
            return;
        };
        let key = track.key();
        if self.current_track.as_deref() == Some(key.as_str()) {
            return;
        }
        let artist = track.artist_names();
        let metadata = MediaMetadata {
            title: Some(track.title.as_str()),
            album: track.album.as_deref(),
            artist: Some(artist.as_str()),
            cover_url: cover_url_for_system(track.cover_url.as_deref()),
            duration: Some(Duration::from_secs(track.duration_secs.max(1).into())),
        };
        match controls.set_metadata(metadata) {
            Ok(()) => {
                self.current_track = Some(key);
                self.error = None;
            }
            Err(error) => self.error = Some(format!("更新系统媒体信息失败: {error}")),
        }
    }

    pub fn sync_playback(
        &mut self,
        state: PlaybackState,
        position: Duration,
        duration: Duration,
        force: bool,
    ) {
        let Some(controls) = self.controls.as_mut() else {
            return;
        };
        if !force && self.last_playback == Some(state) {
            return;
        }
        let progress = if duration.is_zero() {
            None
        } else {
            Some(MediaPosition(position.min(duration)))
        };
        let playback = match state {
            PlaybackState::Playing | PlaybackState::Loading => MediaPlayback::Playing { progress },
            PlaybackState::Paused => MediaPlayback::Paused { progress },
            PlaybackState::Idle | PlaybackState::Finished | PlaybackState::Error => {
                MediaPlayback::Stopped
            }
        };
        match controls.set_playback(playback) {
            Ok(()) => {
                self.last_playback = Some(state);
                self.error = None;
            }
            Err(error) => self.error = Some(format!("更新系统播放状态失败: {error}")),
        }
    }

    pub fn clear_metadata(&mut self) {
        let Some(controls) = self.controls.as_mut() else {
            return;
        };
        let _ = controls.set_metadata(MediaMetadata::default());
        self.current_track = None;
    }

    pub fn sync_mpris_volume(&mut self, volume: f32) {
        #[cfg(target_os = "linux")]
        if let Some(controls) = self.controls.as_mut() {
            let _ = controls.set_volume(f64::from(volume.clamp(0.0, 1.0)));
        }
        #[cfg(not(target_os = "linux"))]
        let _ = volume;
    }

    pub fn drain_events(&self) -> Vec<MediaControlEvent> {
        self.events.try_iter().collect()
    }
}

fn cover_url_for_system(url: Option<&str>) -> Option<&str> {
    if cfg!(target_os = "macos") {
        // souvlaki 0.8.3 在 macOS 上异步加载封面，NSImage 失败时会 panic，
        // 且无法在上层捕获。系统 Now Playing 先不带封面，应用内封面不受影响。
        return None;
    }
    url.and_then(safe_cover_url)
}

fn safe_cover_url(url: &str) -> Option<&str> {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return None;
    }
    if url
        .chars()
        .any(|character| character.is_whitespace() || !character.is_ascii())
    {
        return None;
    }
    Some(url)
}

impl Default for SystemMedia {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{cover_url_for_system, safe_cover_url};

    #[test]
    fn macos_never_forwards_cover_url() {
        let url = Some("https://p1.music.126.net/a.jpg");
        if cfg!(target_os = "macos") {
            assert_eq!(cover_url_for_system(url), None);
        } else {
            assert_eq!(cover_url_for_system(url), url);
        }
    }

    #[test]
    fn only_absolute_ascii_http_urls_reach_system_media() {
        assert_eq!(
            safe_cover_url("https://p1.music.126.net/a.jpg"),
            Some("https://p1.music.126.net/a.jpg")
        );
        assert_eq!(
            safe_cover_url("http://imge.kugou.com/a.jpg?x=1&y=2"),
            Some("http://imge.kugou.com/a.jpg?x=1&y=2")
        );
        assert_eq!(safe_cover_url(""), None);
        assert_eq!(safe_cover_url("   "), None);
        assert_eq!(safe_cover_url("ftp://example.com/a.jpg"), None);
        assert_eq!(safe_cover_url("https://example.com/封面.jpg"), None);
        assert_eq!(safe_cover_url("https://example.com/a b.jpg"), None);
    }
}
