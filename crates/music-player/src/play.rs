//! 播放控制。
//!
//! 音频解码与输出在独立线程里完成：`OutputStream` / `Sink` 不是 `Send`，
//! UI 线程只通过命令通道控制，并读取 `PlaybackSnapshot`。
//!
//! - 真实直链：按 `PlayUrl` 的 Referer / UA 下载到内存，交给 rodio 解码。
//!   不写入磁盘，不跨曲目复用。
//! - 没有音频设备：同样降级为本地时间轴，并在界面上标明原因。

use music_core::PlayUrl;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// 单曲音频上限。超过这个体积的响应不进入内存，避免异常链接拖垮进程。
const MAX_AUDIO_BYTES: u64 = 128 * 1024 * 1024;

/// 播放状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Idle,
    Loading,
    Playing,
    Paused,
    Finished,
    Error,
}

impl PlaybackState {
    pub fn label(self) -> &'static str {
        match self {
            PlaybackState::Idle => "空闲",
            PlaybackState::Loading => "加载中",
            PlaybackState::Playing => "播放中",
            PlaybackState::Paused => "已暂停",
            PlaybackState::Finished => "已结束",
            PlaybackState::Error => "播放失败",
        }
    }
}

/// 播放快照。UI 可直接克隆后渲染。
#[derive(Debug, Clone)]
pub struct PlaybackSnapshot {
    pub track_key: Option<String>,
    pub state: PlaybackState,
    pub position: Duration,
    pub duration: Duration,
    pub volume: f32,
    /// 是否使用降级时间轴（没有音频设备）。
    pub simulated: bool,
    /// 非致命提示，例如「音频设备不可用，降级为本地时间轴」。
    pub warning: Option<String>,
    /// 播放失败原因。
    pub error: Option<String>,
}

impl Default for PlaybackSnapshot {
    fn default() -> Self {
        Self {
            track_key: None,
            state: PlaybackState::Idle,
            position: Duration::ZERO,
            duration: Duration::ZERO,
            volume: 0.7,
            simulated: false,
            warning: None,
            error: None,
        }
    }
}

/// 播放器句柄。
pub struct AudioPlayer {
    tx: Sender<Command>,
    snapshot: Arc<Mutex<PlaybackSnapshot>>,
    _thread: JoinHandle<()>,
}

impl AudioPlayer {
    pub fn new() -> Self {
        let snapshot = Arc::new(Mutex::new(PlaybackSnapshot::default()));
        let (tx, rx) = mpsc::channel();
        let shared = Arc::clone(&snapshot);
        let thread = thread::Builder::new()
            .name("music-audio".into())
            .spawn(move || run(rx, shared))
            .expect("创建音频线程失败");
        Self {
            tx,
            snapshot,
            _thread: thread,
        }
    }

    /// 加载并播放一首歌。`duration` 用于进度条与降级时间轴。
    pub fn load(&self, track_key: impl Into<String>, url: PlayUrl, duration: Duration) {
        let _ = self.tx.send(Command::LoadRemote {
            track_key: track_key.into(),
            url,
            duration,
        });
    }

    /// 加载并播放本地音频文件。文件在音频线程中读入内存后交给 rodio，
    /// 与网络直链一样不写入额外缓存。
    pub fn load_file(
        &self,
        track_key: impl Into<String>,
        path: impl Into<PathBuf>,
        duration: Duration,
    ) {
        let _ = self.tx.send(Command::LoadFile {
            track_key: track_key.into(),
            path: path.into(),
            duration,
        });
    }

    pub fn play(&self) {
        let _ = self.tx.send(Command::Play);
    }

    pub fn pause(&self) {
        let _ = self.tx.send(Command::Pause);
    }

    pub fn toggle(&self) {
        let _ = self.tx.send(Command::Toggle);
    }

    pub fn stop(&self) {
        let _ = self.tx.send(Command::Stop);
    }

    pub fn seek(&self, position: Duration) {
        let _ = self.tx.send(Command::Seek(position));
    }

    pub fn set_volume(&self, volume: f32) {
        let _ = self.tx.send(Command::SetVolume(volume));
    }

    pub fn snapshot(&self) -> PlaybackSnapshot {
        self.snapshot
            .lock()
            .map(|snapshot| snapshot.clone())
            .unwrap_or_default()
    }
}

impl Default for AudioPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Quit);
    }
}

enum Command {
    LoadRemote {
        track_key: String,
        url: PlayUrl,
        duration: Duration,
    },
    LoadFile {
        track_key: String,
        path: PathBuf,
        duration: Duration,
    },
    Play,
    Pause,
    Toggle,
    Stop,
    Seek(Duration),
    SetVolume(f32),
    Quit,
}

#[derive(Debug, Clone)]
enum LoadedSource {
    Remote {
        track_key: String,
        url: PlayUrl,
        duration: Duration,
    },
    File {
        track_key: String,
        path: PathBuf,
        duration: Duration,
    },
}

struct Simulation {
    position: Duration,
    duration: Duration,
    playing: bool,
    last_tick: Instant,
}

struct Engine {
    snapshot: Arc<Mutex<PlaybackSnapshot>>,
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
    sink: Option<Sink>,
    simulation: Option<Simulation>,
    device_warning: Option<String>,
    last: Option<LoadedSource>,
}

impl Engine {
    fn new(snapshot: Arc<Mutex<PlaybackSnapshot>>) -> Self {
        let (stream, handle, device_warning) = match OutputStream::try_default() {
            Ok((stream, handle)) => (Some(stream), Some(handle), None),
            Err(error) => (
                None,
                None,
                Some(format!("音频设备不可用（{error}），降级为本地时间轴")),
            ),
        };
        Self {
            snapshot,
            _stream: stream,
            handle,
            sink: None,
            simulation: None,
            device_warning,
            last: None,
        }
    }

    fn load_remote(&mut self, track_key: String, url: PlayUrl, duration: Duration) {
        self.last = Some(LoadedSource::Remote {
            track_key: track_key.clone(),
            url: url.clone(),
            duration,
        });
        self.prepare_load(track_key, duration);

        if self.handle.is_none() {
            let warning = self
                .device_warning
                .clone()
                .unwrap_or_else(|| "音频设备不可用，降级为本地时间轴".into());
            self.start_simulation(duration, warning);
            return;
        }

        let warning = self.warning_for_real_playback();
        match fetch_audio(&url) {
            Ok(bytes) => match self.play_bytes(bytes) {
                Ok(()) => {
                    self.update(|snapshot| {
                        snapshot.state = PlaybackState::Playing;
                        snapshot.position = Duration::ZERO;
                        snapshot.simulated = false;
                        snapshot.warning = warning;
                    });
                }
                Err(error) => self.fail(error),
            },
            Err(error) => self.fail(format!("取流失败: {error}")),
        }
    }

    fn load_file(&mut self, track_key: String, path: PathBuf, duration: Duration) {
        self.last = Some(LoadedSource::File {
            track_key: track_key.clone(),
            path: path.clone(),
            duration,
        });
        self.prepare_load(track_key, duration);

        if self.handle.is_none() {
            let warning = self
                .device_warning
                .clone()
                .unwrap_or_else(|| "音频设备不可用，降级为本地时间轴".into());
            self.start_simulation(duration, warning);
            return;
        }

        let warning = self.warning_for_real_playback();
        match read_audio_file(&path) {
            Ok(bytes) => match self.play_bytes(bytes) {
                Ok(()) => {
                    self.update(|snapshot| {
                        snapshot.state = PlaybackState::Playing;
                        snapshot.position = Duration::ZERO;
                        snapshot.simulated = false;
                        snapshot.warning = warning;
                    });
                }
                Err(error) => self.fail(error),
            },
            Err(error) => self.fail(format!("读取本地文件失败: {error}")),
        }
    }

    fn prepare_load(&mut self, track_key: String, duration: Duration) {
        self.stop_sink();
        self.simulation = None;

        self.update(|snapshot| {
            snapshot.track_key = Some(track_key);
            snapshot.state = PlaybackState::Loading;
            snapshot.position = Duration::ZERO;
            snapshot.duration = duration;
            snapshot.simulated = false;
            snapshot.error = None;
            snapshot.warning = None;
        });
    }

    fn warning_for_real_playback(&self) -> Option<String> {
        self.device_warning.clone()
    }

    fn start_simulation(&mut self, duration: Duration, warning: String) {
        self.simulation = Some(Simulation {
            position: Duration::ZERO,
            duration,
            playing: true,
            last_tick: Instant::now(),
        });
        self.update(|snapshot| {
            snapshot.state = PlaybackState::Playing;
            snapshot.position = Duration::ZERO;
            snapshot.duration = duration;
            snapshot.simulated = true;
            snapshot.warning = Some(warning);
        });
    }

    fn play_bytes(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        let handle = self.handle.as_ref().ok_or("音频输出设备不可用")?;
        let decoder =
            Decoder::new(Cursor::new(bytes)).map_err(|error| format!("解码失败: {error}"))?;
        if self.snapshot_duration().is_zero() {
            if let Some(total) = decoder.total_duration() {
                self.update(|snapshot| snapshot.duration = total);
            }
        }
        let sink = Sink::try_new(handle).map_err(|error| format!("创建播放通道失败: {error}"))?;
        sink.set_volume(self.snapshot_volume());
        sink.append(decoder);
        sink.play();
        self.sink = Some(sink);
        Ok(())
    }

    fn fail(&mut self, error: String) {
        self.stop_sink();
        self.simulation = None;
        self.update(|snapshot| {
            snapshot.state = PlaybackState::Error;
            snapshot.error = Some(error);
            snapshot.simulated = false;
        });
    }

    fn stop_sink(&mut self) {
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
    }

    fn stop(&mut self) {
        self.stop_sink();
        self.simulation = None;
        self.update(|snapshot| {
            snapshot.state = PlaybackState::Idle;
            snapshot.position = Duration::ZERO;
            snapshot.simulated = false;
            snapshot.error = None;
            snapshot.warning = None;
        });
    }

    fn play(&mut self) {
        let state = self.snapshot_state();
        if state == PlaybackState::Finished {
            match self.last.clone() {
                Some(LoadedSource::Remote {
                    track_key,
                    url,
                    duration,
                }) => self.load_remote(track_key, url, duration),
                Some(LoadedSource::File {
                    track_key,
                    path,
                    duration,
                }) => self.load_file(track_key, path, duration),
                None => {}
            }
            return;
        }
        if let Some(simulation) = self.simulation.as_mut() {
            simulation.playing = true;
            simulation.last_tick = Instant::now();
            self.update(|snapshot| snapshot.state = PlaybackState::Playing);
        } else if let Some(sink) = self.sink.as_ref() {
            sink.play();
            self.update(|snapshot| snapshot.state = PlaybackState::Playing);
        }
    }

    fn pause(&mut self) {
        let now = Instant::now();
        if let Some(simulation) = self.simulation.as_mut() {
            if simulation.playing {
                simulation.position += now.saturating_duration_since(simulation.last_tick);
                simulation.position = simulation.position.min(simulation.duration);
                simulation.last_tick = now;
                simulation.playing = false;
                let position = simulation.position;
                self.update(|snapshot| {
                    snapshot.position = position;
                    snapshot.state = PlaybackState::Paused;
                });
            }
        } else if let Some(sink) = self.sink.as_ref() {
            sink.pause();
            self.update(|snapshot| snapshot.state = PlaybackState::Paused);
        }
    }

    fn toggle(&mut self) {
        match self.snapshot_state() {
            PlaybackState::Playing => self.pause(),
            PlaybackState::Paused | PlaybackState::Finished => self.play(),
            PlaybackState::Idle | PlaybackState::Loading | PlaybackState::Error => {}
        }
    }

    fn seek(&mut self, position: Duration) {
        let duration = self.snapshot_duration();
        let target = position.min(duration);
        if let Some(simulation) = self.simulation.as_mut() {
            simulation.position = target;
            simulation.last_tick = Instant::now();
            let playing = simulation.playing;
            self.update(|snapshot| {
                snapshot.position = target;
                snapshot.state = if playing {
                    PlaybackState::Playing
                } else {
                    PlaybackState::Paused
                };
            });
        } else if let Some(sink) = self.sink.as_ref() {
            if sink.try_seek(target).is_ok() {
                self.update(|snapshot| {
                    snapshot.position = target;
                    if snapshot.state == PlaybackState::Finished {
                        snapshot.state = PlaybackState::Paused;
                    }
                });
            }
        }
    }

    fn set_volume(&mut self, volume: f32) {
        let volume = volume.clamp(0.0, 1.0);
        if let Some(sink) = self.sink.as_ref() {
            sink.set_volume(volume);
        }
        self.update(|snapshot| snapshot.volume = volume);
    }

    fn tick(&mut self) {
        if let Some(simulation) = self.simulation.as_mut() {
            if simulation.playing {
                let now = Instant::now();
                simulation.position += now.saturating_duration_since(simulation.last_tick);
                simulation.last_tick = now;
                if simulation.position >= simulation.duration {
                    simulation.position = simulation.duration;
                    simulation.playing = false;
                    let duration = simulation.duration;
                    self.update(|snapshot| {
                        snapshot.position = duration;
                        if snapshot.state == PlaybackState::Playing {
                            snapshot.state = PlaybackState::Finished;
                        }
                    });
                    return;
                }
            }
            let position = simulation.position;
            self.update(|snapshot| snapshot.position = position);
        } else if let Some(sink) = self.sink.as_ref() {
            let position = sink.get_pos();
            let empty = sink.empty();
            self.update(|snapshot| {
                snapshot.position = position.min(snapshot.duration);
                if empty && snapshot.state == PlaybackState::Playing {
                    snapshot.position = snapshot.duration;
                    snapshot.state = PlaybackState::Finished;
                }
            });
        }
    }

    fn snapshot_state(&self) -> PlaybackState {
        self.snapshot
            .lock()
            .map(|snapshot| snapshot.state)
            .unwrap_or(PlaybackState::Idle)
    }

    fn snapshot_duration(&self) -> Duration {
        self.snapshot
            .lock()
            .map(|snapshot| snapshot.duration)
            .unwrap_or(Duration::ZERO)
    }

    fn snapshot_volume(&self) -> f32 {
        self.snapshot
            .lock()
            .map(|snapshot| snapshot.volume)
            .unwrap_or(0.7)
    }

    fn update(&self, f: impl FnOnce(&mut PlaybackSnapshot)) {
        if let Ok(mut snapshot) = self.snapshot.lock() {
            f(&mut snapshot);
        }
    }
}

fn run(rx: Receiver<Command>, snapshot: Arc<Mutex<PlaybackSnapshot>>) {
    let mut engine = Engine::new(snapshot);
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(Command::LoadRemote {
                track_key,
                url,
                duration,
            }) => engine.load_remote(track_key, url, duration),
            Ok(Command::LoadFile {
                track_key,
                path,
                duration,
            }) => engine.load_file(track_key, path, duration),
            Ok(Command::Play) => engine.play(),
            Ok(Command::Pause) => engine.pause(),
            Ok(Command::Toggle) => engine.toggle(),
            Ok(Command::Stop) => engine.stop(),
            Ok(Command::Seek(position)) => engine.seek(position),
            Ok(Command::SetVolume(volume)) => engine.set_volume(volume),
            Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        engine.tick();
    }
}

fn fetch_audio(play: &PlayUrl) -> Result<Vec<u8>, String> {
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| error.to_string())?;
    let mut request = client.get(&play.url);
    if let Some(referer) = play.referer.as_deref() {
        request = request.header(reqwest::header::REFERER, referer);
    }
    if let Some(user_agent) = play.user_agent.as_deref() {
        request = request.header(reqwest::header::USER_AGENT, user_agent);
    }
    let response = request.send().map_err(|error| error.to_string())?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {status}"));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_AUDIO_BYTES)
    {
        return Err(format!(
            "音频超过 {} MB 上限",
            MAX_AUDIO_BYTES / 1024 / 1024
        ));
    }

    let mut reader = response.take(MAX_AUDIO_BYTES + 1);
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_AUDIO_BYTES {
        return Err(format!(
            "音频超过 {} MB 上限",
            MAX_AUDIO_BYTES / 1024 / 1024
        ));
    }
    Ok(bytes)
}

fn read_audio_file(path: &Path) -> Result<Vec<u8>, String> {
    let metadata = fs::metadata(path).map_err(|error| error.to_string())?;
    if metadata.len() > MAX_AUDIO_BYTES {
        return Err(format!(
            "音频超过 {} MB 上限",
            MAX_AUDIO_BYTES / 1024 / 1024
        ));
    }
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_AUDIO_BYTES {
        return Err(format!(
            "音频超过 {} MB 上限",
            MAX_AUDIO_BYTES / 1024 / 1024
        ));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_snapshot_is_idle() {
        let snapshot = PlaybackSnapshot::default();
        assert_eq!(snapshot.state, PlaybackState::Idle);
        assert!(!snapshot.simulated);
        assert_eq!(snapshot.volume, 0.7);
    }
}
