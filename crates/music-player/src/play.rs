//! 播放控制。
//!
//! `OutputStream` / `Sink` 不是 `Send`，因此输出固定在音频线程；
//! HTTP Range 读取与 symphonia 解码再拆到独立的 `music-decode` 线程，
//! PCM 通过 SPSC 环形缓冲交给输出线程。UI 线程只发命令并读取快照。
//!
//! - 真实直链：按 `PlayUrl` 的 Referer / UA 做 HTTP Range 流式读取并解码。
//!   不写入磁盘，不跨曲目复用。
//! - 没有音频设备：同样降级为本地时间轴，并在界面上标明原因。

use crate::equalizer::{EqualizerHandle, EqualizerProcessor, EqualizerSettings};
use music_core::PlayUrl;
use ringbuf::{
    traits::{Consumer, Observer, Producer, Split},
    HeapCons, HeapRb,
};
use rodio::{OutputStream, OutputStreamHandle, Sink, Source};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use symphonia::core::audio::{AudioBufferRef, SampleBuffer, SignalSpec};
use symphonia::core::codecs::{Decoder as SymphoniaDecoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, SeekedTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units;

/// 单曲音频上限。超过这个体积的响应不进入内存，避免异常链接拖垮进程。
const MAX_AUDIO_BYTES: u64 = 128 * 1024 * 1024;

const MAX_DECODE_RETRIES: usize = 3;

/// PCM 环形缓冲的目标时长。网络抖动时用它吸收延迟。
const BUFFER_SECONDS: usize = 8;
/// 首次播放前预解码的音频时长，按音频时间而不是墙钟时间计算。
const PREFILL_MILLIS: usize = 1_000;
/// 发生 underrun 后，重新填到该水位再恢复播放。
const RESUME_MILLIS: usize = 1_200;
/// 连续 underrun 时恢复水位的上限。
const MAX_RESUME_MILLIS: usize = 3_000;
/// 稳定播放这么久后把恢复水位降回默认值。
const STABLE_RESET_SECONDS: u64 = 30;
/// underrun 恢复时的淡入时长，避免从静音跳回波形产生爆音。
const FADE_IN_MILLIS: usize = 5;
/// 音频线程检查 underrun 与解码事件的间隔。
const TICK_MILLIS: u64 = 20;

type PcmConsumer = HeapCons<i16>;

#[derive(Debug, Clone, Copy)]
struct StreamInfo {
    channels: u16,
    sample_rate: u32,
    total_duration: Option<Duration>,
}

impl StreamInfo {
    fn samples_per_millis(&self) -> usize {
        ((u64::from(self.sample_rate) * u64::from(self.channels)) / 1000) as usize
    }
}

struct StreamStatus {
    /// 环形缓冲中的样本数；只由解码线程写入，输出线程只读。
    buffered: AtomicUsize,
    underrun: AtomicBool,
    producer_done: AtomicBool,
    resume_samples: AtomicUsize,
    base_resume: usize,
    max_resume: usize,
}

impl StreamStatus {
    fn new(info: StreamInfo) -> Self {
        let base_resume = info
            .samples_per_millis()
            .saturating_mul(RESUME_MILLIS)
            .max(1);
        let max_resume = info
            .samples_per_millis()
            .saturating_mul(MAX_RESUME_MILLIS)
            .max(base_resume);
        Self {
            buffered: AtomicUsize::new(0),
            underrun: AtomicBool::new(false),
            producer_done: AtomicBool::new(false),
            resume_samples: AtomicUsize::new(base_resume),
            base_resume,
            max_resume,
        }
    }

    fn resume_level(&self) -> usize {
        self.resume_samples.load(Ordering::Acquire)
    }

    /// 每次 underrun 都把恢复水位抬高 50%，减少连续卡顿。
    fn raise_resume(&self) {
        let current = self.resume_samples.load(Ordering::Acquire);
        let next = current
            .saturating_mul(3)
            .saturating_div(2)
            .min(self.max_resume);
        self.resume_samples.store(next, Ordering::Release);
    }

    /// 长时间稳定后回落到默认水位。
    fn reset_resume(&self) {
        self.resume_samples
            .store(self.base_resume, Ordering::Release);
    }
}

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
    equalizer: EqualizerHandle,
    /// 音频磁盘缓存目录；`None` 表示只走网络流式读取。
    cache_dir: Option<PathBuf>,
    _thread: JoinHandle<()>,
}

impl AudioPlayer {
    pub fn new() -> Self {
        let snapshot = Arc::new(Mutex::new(PlaybackSnapshot::default()));
        let (tx, rx) = mpsc::channel();
        let shared = Arc::clone(&snapshot);
        let equalizer = EqualizerHandle::default();
        let audio_equalizer = equalizer.clone();
        let thread = thread::Builder::new()
            .name("music-audio".into())
            .spawn(move || run(rx, shared, audio_equalizer))
            .expect("创建音频线程失败");
        Self {
            tx,
            snapshot,
            equalizer,
            cache_dir: None,
            _thread: thread,
        }
    }

    /// 启用音频磁盘缓存：网络音频边播边写入缓存，下次直接读本地。
    pub fn with_audio_cache(mut self, dir: impl Into<PathBuf>) -> Self {
        self.cache_dir = Some(dir.into());
        self
    }

    /// 加载并播放一首歌。`duration` 用于进度条与降级时间轴。
    pub fn load(&self, track_key: impl Into<String>, url: PlayUrl, duration: Duration) {
        let track_key = track_key.into();
        let cached = cached_audio_path(self.cache_dir.as_deref(), &track_key, &url);
        let _ = self.tx.send(Command::LoadRemote {
            track_key,
            url,
            duration,
            cached,
        });
    }

    /// 加载并播放本地音频文件。文件由解码线程按需读取，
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

    /// 实时更新均衡器。参数会在下一个 PCM 块开始生效，无需重建播放流。
    pub fn set_equalizer(&self, settings: EqualizerSettings) {
        self.equalizer.set(settings);
    }

    /// 读取当前均衡器参数。
    pub fn equalizer(&self) -> EqualizerSettings {
        self.equalizer.settings()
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
        /// 可选的磁盘缓存文件路径；下载的音频同步写入这里。
        cached: Option<PathBuf>,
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
        cached: Option<PathBuf>,
    },
    File {
        track_key: String,
        path: PathBuf,
        duration: Duration,
    },
}

#[derive(Debug, Clone)]
enum DecodeInput {
    Remote {
        url: PlayUrl,
        hint: Option<String>,
        cached: Option<PathBuf>,
    },
    File {
        path: PathBuf,
        hint: Option<String>,
    },
}

enum DecoderCommand {
    Seek(Duration),
}

enum DecoderEvent {
    Ready {
        consumer: PcmConsumer,
        info: StreamInfo,
        status: Arc<StreamStatus>,
        position: Duration,
    },
    Finished,
    Error(String),
}

struct DecoderSession {
    tx: Sender<DecoderCommand>,
    events: Receiver<DecoderEvent>,
    cancel: Arc<AtomicBool>,
    _thread: JoinHandle<()>,
}

struct RingSource {
    consumer: PcmConsumer,
    info: StreamInfo,
    status: Arc<StreamStatus>,
    fallback_duration: Duration,
    equalizer: EqualizerHandle,
    processor: EqualizerProcessor,
    /// 音频回调每个样本调用一次 `next()`；批量取 PCM 可避免逐样本原子操作。
    scratch: [i16; 1024],
    scratch_start: usize,
    scratch_end: usize,
    /// underrun 恢复后剩余需要淡入的样本数。
    fade_remaining: usize,
}

impl RingSource {
    fn new(
        consumer: PcmConsumer,
        info: StreamInfo,
        status: Arc<StreamStatus>,
        fallback_duration: Duration,
        equalizer: EqualizerHandle,
    ) -> Self {
        let processor = EqualizerProcessor::new(usize::from(info.channels), info.sample_rate);
        Self {
            consumer,
            info,
            status,
            fallback_duration,
            equalizer,
            processor,
            scratch: [0; 1024],
            scratch_start: 0,
            scratch_end: 0,
            fade_remaining: 0,
        }
    }

    /// 淡入总样本数：按 5ms 的帧数乘以声道数。
    fn fade_samples(&self) -> usize {
        let channels = usize::from(self.info.channels).max(1);
        let frames = (self.info.sample_rate as usize * FADE_IN_MILLIS) / 1000;
        frames.max(1) * channels
    }
}

impl Iterator for RingSource {
    type Item = i16;

    fn next(&mut self) -> Option<Self::Item> {
        if self.scratch_start < self.scratch_end {
            let sample = self.scratch[self.scratch_start];
            self.scratch_start += 1;
            return Some(sample);
        }

        // 每次取出的样本数必须与声道数对齐：underrun 时插入的静音样本
        // 若让流偏移半个帧，后续左右声道会永久错位。
        let channels = usize::from(self.info.channels).max(1);
        let limit = self.scratch.len() - self.scratch.len() % channels;
        let popped = self.consumer.pop_slice(&mut self.scratch[..limit]);
        if popped > 0 {
            let settings = self.equalizer.settings();
            self.processor
                .process(&mut self.scratch[..popped], &settings);
            if self.fade_remaining > 0 {
                let total = self.fade_samples();
                for sample in &mut self.scratch[..popped] {
                    if self.fade_remaining == 0 {
                        break;
                    }
                    let gain = (total - self.fade_remaining) as f32 / total as f32;
                    *sample = (f32::from(*sample) * gain) as i16;
                    self.fade_remaining -= 1;
                }
            }
            self.scratch_start = 1;
            self.scratch_end = popped;
            return Some(self.scratch[0]);
        }
        if self.status.producer_done.load(Ordering::Acquire) {
            return None;
        }
        // 空环：输出静音，并让恢复后的第一段音频淡入，消除跳变爆音。
        self.status.underrun.store(true, Ordering::Release);
        self.fade_remaining = self.fade_samples();
        Some(0)
    }
}

impl Source for RingSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        self.info.channels
    }

    fn sample_rate(&self) -> u32 {
        self.info.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.info
            .total_duration
            .filter(|duration| !duration.is_zero())
            .or(Some(self.fallback_duration))
    }
}

fn spawn_decoder(input: DecodeInput, start_position: Duration) -> DecoderSession {
    let (tx, commands) = mpsc::channel();
    let (events_tx, events) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let thread_cancel = Arc::clone(&cancel);
    let thread = thread::Builder::new()
        .name("music-decode".into())
        .spawn(move || decoder_loop(input, start_position, commands, events_tx, thread_cancel))
        .expect("创建解码线程失败");
    DecoderSession {
        tx,
        events,
        cancel,
        _thread: thread,
    }
}

enum DecodeControl {
    Continue,
    Seek(Duration),
    Stop,
}

fn poll_decode_control(commands: &Receiver<DecoderCommand>) -> DecodeControl {
    match commands.try_recv() {
        Ok(DecoderCommand::Seek(position)) => DecodeControl::Seek(position),
        Err(mpsc::TryRecvError::Empty) => DecodeControl::Continue,
        Err(mpsc::TryRecvError::Disconnected) => DecodeControl::Stop,
    }
}

fn decoder_loop(
    input: DecodeInput,
    start_position: Duration,
    commands: Receiver<DecoderCommand>,
    events: Sender<DecoderEvent>,
    cancel: Arc<AtomicBool>,
) {
    let mut stream = match open_decode_input(&input, &cancel) {
        Ok(stream) => stream,
        Err(error) => {
            let _ = events.send(DecoderEvent::Error(error));
            return;
        }
    };
    let info = stream.info();
    let mut position = start_position;
    let mut pending_seek = start_position > Duration::ZERO;

    'session: loop {
        match poll_decode_control(&commands) {
            DecodeControl::Stop => return,
            DecodeControl::Seek(target) => {
                position = target;
                pending_seek = true;
                continue;
            }
            DecodeControl::Continue => {}
        }

        if pending_seek {
            if let Err(error) = stream.seek(position) {
                let _ = events.send(DecoderEvent::Error(error));
                return;
            }
        }

        let samples_per_second = info.samples_per_millis().saturating_mul(1000).max(1);
        let capacity = samples_per_second
            .saturating_mul(BUFFER_SECONDS)
            .max(32_768);
        let prefill = info
            .samples_per_millis()
            .saturating_mul(PREFILL_MILLIS)
            .max(1);
        let ring = HeapRb::<i16>::new(capacity);
        let (mut producer, consumer) = ring.split();
        let status = Arc::new(StreamStatus::new(info));
        let mut ready_consumer = Some(consumer);
        let mut ready = false;

        loop {
            match poll_decode_control(&commands) {
                DecodeControl::Stop => return,
                DecodeControl::Seek(target) => {
                    position = target;
                    pending_seek = true;
                    continue 'session;
                }
                DecodeControl::Continue => {}
            }

            // 先把已解码但尚未入环的 PCM 写完。`SymphoniaStream::new` 已经
            // 解码了第一帧，seek 后的 `refine_position` 也会留下数据；如果先
            // 解码下一帧，这些样本会被覆盖，听起来就是缺一块的断续音频。
            let pending_len = stream.pending_len();
            let mut written_total = 0;
            while written_total < pending_len {
                let written = {
                    let pending = stream.pending_samples();
                    producer.push_slice(&pending[written_total..])
                };
                if written > 0 {
                    written_total += written;
                    status
                        .buffered
                        .store(producer.occupied_len(), Ordering::Release);
                    if !ready && status.buffered.load(Ordering::Acquire) >= prefill {
                        let Some(consumer) = ready_consumer.take() else {
                            return;
                        };
                        if events
                            .send(DecoderEvent::Ready {
                                consumer,
                                info,
                                status: Arc::clone(&status),
                                position,
                            })
                            .is_err()
                        {
                            return;
                        }
                        ready = true;
                    }
                } else {
                    match poll_decode_control(&commands) {
                        DecodeControl::Stop => return,
                        DecodeControl::Seek(target) => {
                            position = target;
                            pending_seek = true;
                            continue 'session;
                        }
                        DecodeControl::Continue => {}
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            }
            stream.advance_pending(pending_len);

            // 再解码下一帧；它的样本在下一轮写入。
            match stream.decode_next() {
                Ok(true) => {}
                Ok(false) => {
                    if !ready {
                        let Some(consumer) = ready_consumer.take() else {
                            return;
                        };
                        if events
                            .send(DecoderEvent::Ready {
                                consumer,
                                info,
                                status: Arc::clone(&status),
                                position,
                            })
                            .is_err()
                        {
                            return;
                        }
                    }
                    status.producer_done.store(true, Ordering::Release);
                    let _ = events.send(DecoderEvent::Finished);
                    return;
                }
                Err(error) => {
                    let _ = events.send(DecoderEvent::Error(error));
                    return;
                }
            }
        }
    }
}

fn open_decode_input(
    input: &DecodeInput,
    cancel: &Arc<AtomicBool>,
) -> Result<SymphoniaStream, String> {
    match input {
        DecodeInput::Remote { url, hint, cached } => {
            // 命中缓存直接读本地文件，不再联网。
            if let Some(path) = cached {
                if let Ok(file) = open_audio_file(path) {
                    return SymphoniaStream::new(Box::new(file), hint.as_deref());
                }
            }
            let writer = cached
                .as_ref()
                .and_then(|path| AudioCacheWriter::create(path));
            let reader = HttpRangeReader::open(url, Arc::clone(cancel), writer)
                .map_err(|error| format!("连接音频失败: {error}"))?;
            SymphoniaStream::new(Box::new(reader), hint.as_deref())
        }
        DecodeInput::File { path, hint } => {
            let file =
                open_audio_file(path).map_err(|error| format!("读取本地文件失败: {error}"))?;
            SymphoniaStream::new(Box::new(file), hint.as_deref())
        }
    }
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
    decoder: Option<DecoderSession>,
    stream_status: Option<Arc<StreamStatus>>,
    simulation: Option<Simulation>,
    device_warning: Option<String>,
    last: Option<LoadedSource>,
    position: Duration,
    last_tick: Instant,
    playing: bool,
    rebuffering: bool,
    decoder_finished: bool,
    autoplay: bool,
    stable_since: Option<Instant>,
    equalizer: EqualizerHandle,
}

impl Engine {
    fn new(snapshot: Arc<Mutex<PlaybackSnapshot>>, equalizer: EqualizerHandle) -> Self {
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
            decoder: None,
            stream_status: None,
            simulation: None,
            device_warning,
            last: None,
            position: Duration::ZERO,
            last_tick: Instant::now(),
            playing: false,
            rebuffering: false,
            decoder_finished: false,
            autoplay: true,
            stable_since: None,
            equalizer,
        }
    }

    fn load_remote(
        &mut self,
        track_key: String,
        url: PlayUrl,
        duration: Duration,
        cached: Option<PathBuf>,
    ) {
        self.last = Some(LoadedSource::Remote {
            track_key: track_key.clone(),
            url: url.clone(),
            duration,
            cached: cached.clone(),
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
        self.update(|snapshot| {
            snapshot.simulated = false;
            snapshot.warning = warning;
        });
        self.start_decoder(
            DecodeInput::Remote {
                url: url.clone(),
                hint: hint_from_url(&url.url),
                cached,
            },
            Duration::ZERO,
            true,
        );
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
        self.update(|snapshot| {
            snapshot.simulated = false;
            snapshot.warning = warning;
        });
        self.start_decoder(
            DecodeInput::File {
                path: path.clone(),
                hint: hint_from_path(&path),
            },
            Duration::ZERO,
            true,
        );
    }

    fn prepare_load(&mut self, track_key: String, duration: Duration) {
        self.stop_sink();
        self.stop_decoder();
        self.simulation = None;
        self.position = Duration::ZERO;
        self.last_tick = Instant::now();
        self.playing = false;
        self.rebuffering = false;
        self.decoder_finished = false;
        self.stable_since = None;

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

    /// 启动独立解码线程。真正的播放要等 `DecoderEvent::Ready` 到达。
    fn start_decoder(&mut self, input: DecodeInput, start: Duration, autoplay: bool) {
        self.stop_decoder();
        self.position = start;
        self.last_tick = Instant::now();
        self.playing = false;
        self.rebuffering = true;
        self.decoder_finished = false;
        self.autoplay = autoplay;
        self.stable_since = None;
        self.decoder = Some(spawn_decoder(input, start));
        let position = start;
        self.update(|snapshot| {
            snapshot.position = position;
            snapshot.state = PlaybackState::Loading;
        });
    }

    fn stop_decoder(&mut self) {
        if let Some(decoder) = self.decoder.take() {
            // 不 join：线程可能正阻塞在网络读取，取消标志会让它在下一次读取时退出。
            decoder.cancel.store(true, Ordering::Release);
        }
        self.stream_status = None;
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

    fn fail(&mut self, error: String) {
        self.stop_sink();
        self.stop_decoder();
        self.simulation = None;
        self.playing = false;
        self.rebuffering = false;
        self.decoder_finished = false;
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
        self.stop_decoder();
        self.simulation = None;
        self.position = Duration::ZERO;
        self.last_tick = Instant::now();
        self.playing = false;
        self.rebuffering = false;
        self.decoder_finished = false;
        self.stable_since = None;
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
                    cached,
                }) => self.load_remote(track_key, url, duration, cached),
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
            return;
        }
        // 重新缓冲或仍在等待解码线程 Ready 时，先保持 Loading。
        if self.rebuffering {
            self.autoplay = true;
            return;
        }
        if let Some(sink) = self.sink.as_ref() {
            sink.play();
        }
        self.autoplay = true;
        self.playing = true;
        self.last_tick = Instant::now();
        self.update(|snapshot| snapshot.state = PlaybackState::Playing);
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
            return;
        }
        self.advance_position();
        if let Some(sink) = self.sink.as_ref() {
            sink.pause();
        }
        self.autoplay = false;
        self.playing = false;
        let position = self.position;
        self.update(|snapshot| {
            snapshot.position = position;
            snapshot.state = PlaybackState::Paused;
        });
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
        let target = if duration.is_zero() {
            position
        } else {
            position.min(duration)
        };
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
            return;
        }

        let Some(decoder) = self.decoder.as_ref() else {
            return;
        };
        let autoplay = self.playing || self.snapshot_state() == PlaybackState::Playing;
        if decoder.tx.send(DecoderCommand::Seek(target)).is_err() {
            self.update(|snapshot| {
                snapshot.warning = Some("解码线程已退出，无法跳转".into());
            });
            return;
        }

        // 释放旧 sink 会丢弃旧 consumer，解码线程据此停下旧环，
        // seek 成功后重新建环并发送新的 Ready。
        self.stop_sink();
        self.stream_status = None;
        self.playing = false;
        self.rebuffering = true;
        self.decoder_finished = false;
        self.autoplay = autoplay;
        self.stable_since = None;
        self.position = target;
        self.last_tick = Instant::now();
        self.update(|snapshot| {
            snapshot.position = target;
            snapshot.state = PlaybackState::Loading;
        });
    }

    /// 按墙钟推进进度。仅在真正出声（`playing` 且未 rebuffering）时计时。
    fn advance_position(&mut self) {
        let now = Instant::now();
        let elapsed = now.saturating_duration_since(self.last_tick);
        self.last_tick = now;
        if !self.playing || self.rebuffering {
            return;
        }
        self.position = self.position.saturating_add(elapsed);
        let duration = self.snapshot_duration();
        if !duration.is_zero() {
            self.position = self.position.min(duration);
        }
    }

    fn pump_decoder_events(&mut self) {
        loop {
            let Some(decoder) = self.decoder.as_ref() else {
                return;
            };
            let event = match decoder.events.try_recv() {
                Ok(event) => event,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    // 正常播完后线程退出也会断开，此时不是错误。
                    if self.snapshot_state() == PlaybackState::Loading {
                        self.fail("解码线程意外退出".into());
                    }
                    return;
                }
            };
            match event {
                DecoderEvent::Ready {
                    consumer,
                    info,
                    status,
                    position,
                } => self.attach_stream(consumer, info, status, position),
                DecoderEvent::Finished => self.decoder_finished = true,
                DecoderEvent::Error(error) => {
                    self.fail(error);
                    return;
                }
            }
        }
    }

    fn attach_stream(
        &mut self,
        consumer: PcmConsumer,
        info: StreamInfo,
        status: Arc<StreamStatus>,
        position: Duration,
    ) {
        self.stop_sink();
        let duration = {
            let current = self.snapshot_duration();
            if current.is_zero() {
                info.total_duration.unwrap_or(Duration::ZERO)
            } else {
                current
            }
        };
        self.stream_status = Some(Arc::clone(&status));
        self.position = position;
        self.last_tick = Instant::now();
        self.rebuffering = false;
        self.decoder_finished = false;
        self.stable_since = Some(Instant::now());

        let Some(handle) = self.handle.as_ref() else {
            let warning = self
                .device_warning
                .clone()
                .unwrap_or_else(|| "音频设备不可用，降级为本地时间轴".into());
            self.start_simulation(duration, warning);
            return;
        };

        let sink = match Sink::try_new(handle) {
            Ok(sink) => sink,
            Err(error) => {
                self.fail(format!("创建播放通道失败: {error}"));
                return;
            }
        };
        sink.set_volume(self.snapshot_volume());
        sink.append(RingSource::new(
            consumer,
            info,
            status,
            duration,
            self.equalizer.clone(),
        ));
        self.sink = Some(sink);
        self.playing = self.autoplay;
        if self.autoplay {
            if let Some(sink) = self.sink.as_ref() {
                sink.play();
            }
        } else if let Some(sink) = self.sink.as_ref() {
            sink.pause();
        }
        self.update(|snapshot| {
            snapshot.position = position;
            snapshot.duration = duration;
            snapshot.simulated = false;
            snapshot.state = if self.autoplay {
                PlaybackState::Playing
            } else {
                PlaybackState::Paused
            };
        });
    }

    /// 检测 underrun、恢复水位和播放结束。
    fn monitor_stream(&mut self) {
        let Some(status) = self.stream_status.as_ref().map(Arc::clone) else {
            return;
        };
        let buffered = status.buffered.load(Ordering::Acquire);
        let producer_done = status.producer_done.load(Ordering::Acquire);

        // `buffered` 只由解码线程写入，最后一帧之后不再更新，因此不能用它
        // 判断“已播完”；`Sink::empty()` 在 RingSource 返回 None 后才为真，
        // 与 `producer_done` 一起才是可靠的结束信号。
        if producer_done
            && self.sink.as_ref().is_some_and(Sink::empty)
            && self.snapshot_state() == PlaybackState::Playing
        {
            let duration = self.snapshot_duration();
            self.position = duration;
            self.playing = false;
            self.rebuffering = false;
            self.update(|snapshot| {
                snapshot.position = duration;
                snapshot.state = PlaybackState::Finished;
            });
            return;
        }

        if !self.rebuffering
            && self.playing
            && !producer_done
            && status.underrun.swap(false, Ordering::AcqRel)
        {
            // 音频回调已经读到空环：先暂停输出，等水位恢复再继续。
            self.advance_position();
            if let Some(sink) = self.sink.as_ref() {
                sink.pause();
            }
            self.rebuffering = true;
            self.stable_since = None;
            status.raise_resume();
            let position = self.position;
            self.update(|snapshot| {
                snapshot.position = position;
                snapshot.state = PlaybackState::Loading;
            });
            return;
        }

        if self.rebuffering && buffered >= status.resume_level() {
            self.rebuffering = false;
            self.last_tick = Instant::now();
            self.stable_since = Some(Instant::now());
            if self.autoplay {
                self.playing = true;
                if let Some(sink) = self.sink.as_ref() {
                    sink.play();
                }
                self.update(|snapshot| snapshot.state = PlaybackState::Playing);
            } else {
                self.playing = false;
                if let Some(sink) = self.sink.as_ref() {
                    sink.pause();
                }
                self.update(|snapshot| snapshot.state = PlaybackState::Paused);
            }
            return;
        }

        if self.playing && !self.rebuffering {
            if self
                .stable_since
                .is_some_and(|since| since.elapsed() >= Duration::from_secs(STABLE_RESET_SECONDS))
            {
                status.reset_resume();
                self.stable_since = Some(Instant::now());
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
            return;
        }

        self.pump_decoder_events();
        self.advance_position();
        self.monitor_stream();

        if matches!(
            self.snapshot_state(),
            PlaybackState::Playing | PlaybackState::Paused
        ) {
            let position = self.position;
            self.update(|snapshot| snapshot.position = position);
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

fn run(rx: Receiver<Command>, snapshot: Arc<Mutex<PlaybackSnapshot>>, equalizer: EqualizerHandle) {
    let mut engine = Engine::new(snapshot, equalizer);
    loop {
        match rx.recv_timeout(Duration::from_millis(TICK_MILLIS)) {
            Ok(Command::LoadRemote {
                track_key,
                url,
                duration,
                cached,
            }) => engine.load_remote(track_key, url, duration, cached),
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

/// 支持 HTTP Range 的音频流读取器。
///
/// 解码器需要 `Read + Seek`。这里不把整首音频下载进内存：
/// 顺序读取直接复用当前响应，向后跳转时重新发起 Range 请求；
/// 服务端忽略 Range 时退化为丢弃前缀，仍保持定位语义正确。
struct HttpRangeReader {
    client: reqwest::blocking::Client,
    url: String,
    referer: Option<String>,
    user_agent: Option<String>,
    state: Mutex<HttpRangeState>,
    cancel: Arc<AtomicBool>,
    /// 边播边写的缓存文件；只在从头顺序读取时写入。
    cache: Option<AudioCacheWriter>,
}

struct HttpRangeState {
    response: Option<reqwest::blocking::Response>,
    position: u64,
    len: Option<u64>,
    eof: bool,
}

impl HttpRangeReader {
    fn open(
        play: &PlayUrl,
        cancel: Arc<AtomicBool>,
        cache: Option<AudioCacheWriter>,
    ) -> Result<Self, String> {
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(15 * 60))
            .build()
            .map_err(|error| error.to_string())?;
        let reader = Self {
            client,
            url: play.url.clone(),
            referer: play.referer.clone(),
            user_agent: play.user_agent.clone(),
            state: Mutex::new(HttpRangeState {
                response: None,
                position: 0,
                len: None,
                eof: false,
            }),
            cancel,
            cache,
        };
        {
            let mut state = reader
                .state
                .lock()
                .map_err(|_| "音频读取状态不可用".to_string())?;
            reader
                .open_at(&mut state, 0)
                .map_err(|error| error.to_string())?;
        }
        Ok(reader)
    }

    fn open_at(&self, state: &mut HttpRangeState, position: u64) -> io::Result<()> {
        self.check_cancel()?;
        let mut request = self.client.get(&self.url);
        if let Some(referer) = self.referer.as_deref() {
            request = request.header(reqwest::header::REFERER, referer);
        }
        if let Some(user_agent) = self.user_agent.as_deref() {
            request = request.header(reqwest::header::USER_AGENT, user_agent);
        }
        if position > 0 {
            request = request.header(reqwest::header::RANGE, format!("bytes={position}-"));
        }

        let response = request.send().map_err(io_other)?;
        let status = response.status();
        if !status.is_success() {
            return Err(io::Error::other(format!("HTTP {status}")));
        }

        let total = response
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            .and_then(content_range_total)
            .or_else(|| response.content_length().map(|length| length + position));
        if total.is_some_and(|length| length > MAX_AUDIO_BYTES) {
            return Err(io::Error::other(format!(
                "音频超过 {} MB 上限",
                MAX_AUDIO_BYTES / 1024 / 1024
            )));
        }

        let response = if position > 0 && status == reqwest::StatusCode::OK {
            discard_prefix(response, position)?
        } else {
            response
        };

        state.response = Some(response);
        state.position = position;
        state.len = total;
        state.eof = false;
        Ok(())
    }

    fn check_cancel(&self) -> io::Result<()> {
        if self.cancel.load(Ordering::Acquire) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "解码已取消"));
        }
        Ok(())
    }

    fn len(&self) -> Option<u64> {
        self.state.lock().ok().and_then(|state| state.len)
    }
}

impl Read for HttpRangeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.check_cancel()?;
        if buf.is_empty() {
            return Ok(0);
        }
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("音频读取状态不可用"))?;
        if state.eof {
            return Ok(0);
        }
        if state.response.is_none() {
            let position = state.position;
            self.open_at(&mut state, position)?;
        }
        let read = state
            .response
            .as_mut()
            .ok_or_else(|| io::Error::other("音频连接已关闭"))?
            .read(buf)?;
        // 只在严格顺序读取时写缓存：一旦发生跳转，已有的部分文件就不再完整。
        if let Some(cache) = self.cache.as_mut() {
            if state.position == cache.written() {
                cache.append(&buf[..read]);
            } else {
                self.cache = None;
            }
        }
        if read == 0 {
            state.eof = true;
            state.response = None;
            if let Some(cache) = self.cache.as_mut() {
                cache.finish(state.len);
            }
            self.cache = None;
        } else {
            state.position = state.position.saturating_add(read as u64);
        }
        Ok(read)
    }
}

impl Seek for HttpRangeReader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("音频读取状态不可用"))?;
        let target = match from {
            SeekFrom::Start(position) => position,
            SeekFrom::Current(delta) => checked_seek_target(state.position, delta)?,
            SeekFrom::End(delta) => {
                let len = state.len.ok_or_else(|| {
                    io::Error::new(io::ErrorKind::Unsupported, "音频长度未知，无法从末尾定位")
                })?;
                checked_seek_target(len, delta)?
            }
        };
        if target == state.position && state.response.is_some() && !state.eof {
            return Ok(target);
        }
        // 跳转会破坏顺序写入，放弃本次缓存（部分文件由 Drop 清理）。
        self.cache = None;
        state.response = None;
        self.open_at(&mut state, target)?;
        Ok(target)
    }
}

impl MediaSource for HttpRangeReader {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        self.len()
    }
}

/// 纯 Symphonia 解码流。
///
/// 不再实现 `rodio::Source`：解码在独立线程里推进，输出侧只看 PCM 环形缓冲。
/// 保留真实的 `byte_len` 以支持 FLAC/MP4 的精确跳转。
struct SymphoniaStream {
    decoder: Box<dyn SymphoniaDecoder>,
    format: Box<dyn FormatReader>,
    track_id: u32,
    total_duration: Option<Duration>,
    buffer: SampleBuffer<i16>,
    spec: SignalSpec,
    current_frame_offset: usize,
}

impl SymphoniaStream {
    fn new(source: Box<dyn MediaSource>, hint: Option<&str>) -> Result<Self, String> {
        let stream = MediaSourceStream::new(source, Default::default());
        let mut probe_hint = Hint::new();
        if let Some(extension) = hint {
            probe_hint.with_extension(extension);
        }
        let probed = symphonia::default::get_probe()
            .format(
                &probe_hint,
                stream,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )
            .map_err(|error| format!("无法识别音频格式: {error}"))?;
        let mut format = probed.format;

        let (track_id, codec_params, total_duration) = {
            let track = format
                .tracks()
                .iter()
                .find(|track| track.codec_params.codec != CODEC_TYPE_NULL)
                .ok_or_else(|| "音频没有可用轨道".to_string())?;
            let total = track
                .codec_params
                .time_base
                .zip(track.codec_params.n_frames)
                .map(|(base, frames)| time_to_duration(base.calc_time(frames)));
            (track.id, track.codec_params.clone(), total)
        };

        let mut decoder = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .map_err(|error| format!("创建音频解码器失败: {error}"))?;

        let mut decode_errors = 0;
        loop {
            let packet = match format.next_packet() {
                Ok(packet) => packet,
                Err(SymphoniaError::IoError(error)) => {
                    return Err(format!("音频没有可解码数据: {error}"));
                }
                Err(error) => return Err(format!("读取音频失败: {error}")),
            };
            if packet.track_id() != track_id {
                continue;
            }
            match decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    let buffer = sample_buffer(decoded, &spec);
                    return Ok(Self {
                        decoder,
                        format,
                        track_id,
                        total_duration,
                        buffer,
                        spec,
                        current_frame_offset: 0,
                    });
                }
                Err(SymphoniaError::DecodeError(_)) => {
                    decode_errors += 1;
                    if decode_errors > MAX_DECODE_RETRIES {
                        return Err("连续解码失败".into());
                    }
                }
                Err(error) => return Err(format!("解码音频失败: {error}")),
            }
        }
    }

    fn info(&self) -> StreamInfo {
        StreamInfo {
            channels: self.spec.channels.count() as u16,
            sample_rate: self.spec.rate,
            total_duration: self.total_duration,
        }
    }

    fn decode_next(&mut self) -> Result<bool, String> {
        let mut decode_errors = 0;
        loop {
            let packet = match self.format.next_packet() {
                Ok(packet) => packet,
                Err(SymphoniaError::IoError(error))
                    if error.kind() == io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(false);
                }
                Err(SymphoniaError::IoError(error)) => {
                    return Err(format!("读取音频失败: {error}"));
                }
                Err(error) => return Err(format!("读取音频失败: {error}")),
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    self.buffer = sample_buffer(decoded, &spec);
                    self.spec = spec;
                    self.current_frame_offset = 0;
                    return Ok(true);
                }
                Err(SymphoniaError::DecodeError(_)) => {
                    decode_errors += 1;
                    if decode_errors > MAX_DECODE_RETRIES {
                        return Err("连续解码失败".into());
                    }
                }
                Err(error) => return Err(format!("解码音频失败: {error}")),
            }
        }
    }

    fn seek(&mut self, pos: Duration) -> Result<(), String> {
        let target = self
            .total_duration
            .map(|total| pos.min(total.saturating_sub(Duration::from_millis(1))))
            .unwrap_or(pos);
        let seeked = self
            .format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: target.as_secs_f64().into(),
                    track_id: None,
                },
            )
            .map_err(|error| format!("音频跳转失败: {error}"))?;
        self.refine_position(seeked)
            .map_err(|error| format!("音频跳转失败: {error}"))
    }

    fn pending_len(&self) -> usize {
        self.buffer
            .samples()
            .len()
            .saturating_sub(self.current_frame_offset)
    }

    fn pending_samples(&self) -> &[i16] {
        &self.buffer.samples()[self.current_frame_offset..]
    }

    fn advance_pending(&mut self, count: usize) {
        self.current_frame_offset = self
            .current_frame_offset
            .saturating_add(count)
            .min(self.buffer.samples().len());
    }

    fn refine_position(&mut self, seeked: SeekedTo) -> Result<(), SymphoniaError> {
        let mut samples_to_pass = seeked.required_ts.saturating_sub(seeked.actual_ts);
        let packet = loop {
            let packet = self.format.next_packet()?;
            if packet.track_id() != self.track_id {
                continue;
            }
            if packet.dur() > samples_to_pass {
                break packet;
            }
            samples_to_pass -= packet.dur();
        };

        let mut decoded = self.decoder.decode(&packet);
        for _ in 0..MAX_DECODE_RETRIES {
            if decoded.is_ok() {
                break;
            }
            let packet = self.format.next_packet()?;
            if packet.track_id() == self.track_id {
                decoded = self.decoder.decode(&packet);
            }
        }
        let decoded = decoded?;
        let spec = *decoded.spec();
        self.buffer = sample_buffer(decoded, &spec);
        self.spec = spec;
        self.current_frame_offset =
            samples_to_pass.saturating_mul(self.spec.channels.count() as u64) as usize;
        Ok(())
    }
}

fn sample_buffer(decoded: AudioBufferRef<'_>, spec: &SignalSpec) -> SampleBuffer<i16> {
    let duration = units::Duration::from(decoded.capacity() as u64);
    let mut buffer = SampleBuffer::<i16>::new(duration, *spec);
    buffer.copy_interleaved_ref(decoded);
    buffer
}

fn time_to_duration(time: units::Time) -> Duration {
    Duration::new(
        time.seconds,
        (time.frac.clamp(0.0, 1.0) * 1_000_000_000.0) as u32,
    )
}

fn discard_prefix(
    mut response: reqwest::blocking::Response,
    bytes: u64,
) -> io::Result<reqwest::blocking::Response> {
    let skipped = io::copy(&mut response.by_ref().take(bytes), &mut io::sink())?;
    if skipped != bytes {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "服务端未返回完整的音频前缀",
        ));
    }
    Ok(response)
}

fn checked_seek_target(base: u64, delta: i64) -> io::Result<u64> {
    if delta >= 0 {
        base.checked_add(delta as u64)
    } else {
        base.checked_sub(delta.unsigned_abs())
    }
    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "音频定位越界"))
}

fn content_range_total(value: &str) -> Option<u64> {
    value.rsplit_once('/')?.1.trim().parse().ok()
}

fn io_other(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

fn open_audio_file(path: &Path) -> Result<File, String> {
    let metadata = std::fs::metadata(path).map_err(|error| error.to_string())?;
    if metadata.len() > MAX_AUDIO_BYTES {
        return Err(format!(
            "音频超过 {} MB 上限",
            MAX_AUDIO_BYTES / 1024 / 1024
        ));
    }
    File::open(path).map_err(|error| error.to_string())
}

/// 边播边写的音频缓存文件。
///
/// 先写到 `<name>.part`，读完整首且长度与服务端声明一致后才改名为正式文件；
/// 中途跳转、切歌或出错时丢弃 `.part`，保证缓存里只有完整文件。
struct AudioCacheWriter {
    file: Option<std::io::BufWriter<File>>,
    part: PathBuf,
    final_path: PathBuf,
    written: u64,
}

impl AudioCacheWriter {
    fn create(final_path: &Path) -> Option<Self> {
        let part = final_path.with_extension("part");
        if let Some(parent) = final_path.parent() {
            std::fs::create_dir_all(parent).ok()?;
        }
        let file = File::create(&part).ok()?;
        Some(Self {
            file: Some(std::io::BufWriter::new(file)),
            part,
            final_path: final_path.to_path_buf(),
            written: 0,
        })
    }

    fn written(&self) -> u64 {
        self.written
    }

    fn append(&mut self, bytes: &[u8]) {
        let Some(file) = self.file.as_mut() else {
            return;
        };
        if file.write_all(bytes).is_ok() {
            self.written = self.written.saturating_add(bytes.len() as u64);
        } else {
            self.file = None;
        }
    }

    /// 读完时调用：长度对上（或服务端未声明长度）才落成正式文件。
    fn finish(&mut self, expected: Option<u64>) {
        let Some(mut file) = self.file.take() else {
            return;
        };
        if file.flush().is_err() {
            return;
        }
        drop(file);
        if expected.is_some_and(|expected| expected != self.written) {
            let _ = std::fs::remove_file(&self.part);
            return;
        }
        let _ = std::fs::rename(&self.part, &self.final_path);
    }
}

impl Drop for AudioCacheWriter {
    fn drop(&mut self) {
        if self.file.take().is_some() {
            let _ = std::fs::remove_file(&self.part);
        }
    }
}

/// 音频缓存文件路径：`<dir>/<track_key 的哈希>-<url 的哈希>.audio`。
///
/// 带上直链哈希：直链换了（音质不同或重新签名）就不会误用旧文件。
fn cached_audio_path(dir: Option<&Path>, track_key: &str, url: &PlayUrl) -> Option<PathBuf> {
    let dir = dir?;
    let mut track_hash: u64 = 0xcbf29ce484222325;
    for byte in track_key.bytes() {
        track_hash = (track_hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    }
    let mut url_hash: u64 = 0xcbf29ce484222325;
    for byte in url.url.bytes() {
        url_hash = (url_hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    }
    Some(dir.join(format!("{track_hash:016x}-{url_hash:016x}.audio")))
}

fn hint_from_path(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|extension| extension.to_str())
        .and_then(normalize_audio_hint)
}

fn hint_from_url(url: &str) -> Option<String> {
    let path = url.split('?').next().unwrap_or(url);
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.')
        .map(|(_, extension)| extension)
        .and_then(normalize_audio_hint)
}

fn normalize_audio_hint(extension: &str) -> Option<String> {
    let extension = extension.to_ascii_lowercase();
    match extension.as_str() {
        "mp3" | "flac" | "aac" | "wav" | "ogg" | "oga" => Some(extension),
        "m4a" | "mp4" => Some("mp4".into()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn default_snapshot_is_idle() {
        let snapshot = PlaybackSnapshot::default();
        assert_eq!(snapshot.state, PlaybackState::Idle);
        assert!(!snapshot.simulated);
        assert_eq!(snapshot.volume, 0.7);
    }

    #[test]
    fn content_range_total_reads_total_size() {
        assert_eq!(content_range_total("bytes 0-1023/29364978"), Some(29364978));
        assert_eq!(content_range_total("bytes */1024"), Some(1024));
        assert_eq!(content_range_total("invalid"), None);
    }

    #[test]
    fn ring_source_outputs_silence_on_underrun_then_ends() {
        let info = StreamInfo {
            channels: 2,
            sample_rate: 44_100,
            total_duration: Some(Duration::from_secs(30)),
        };
        let ring = HeapRb::<i16>::new(16);
        let (mut producer, consumer) = ring.split();
        let status = Arc::new(StreamStatus::new(info));
        let mut source = RingSource::new(
            consumer,
            info,
            Arc::clone(&status),
            Duration::from_secs(30),
            EqualizerHandle::default(),
        );

        assert_eq!(producer.push_slice(&[7, 8, 9, 10]), 4);
        status.buffered.fetch_add(4, Ordering::AcqRel);

        assert_eq!(source.next(), Some(7));
        assert_eq!(source.next(), Some(8));
        assert_eq!(source.next(), Some(9));
        assert_eq!(source.next(), Some(10));
        // 消费端不再回写水位；`buffered` 由解码线程独占维护。
        assert_eq!(status.buffered.load(Ordering::Acquire), 4);

        // 生产者尚未结束时，空环输出静音并标记 underrun。
        assert_eq!(source.next(), Some(0));
        assert!(status.underrun.swap(false, Ordering::AcqRel));

        status.producer_done.store(true, Ordering::Release);
        assert_eq!(source.next(), None);
    }

    #[test]
    fn ring_source_applies_equalizer_to_pcm_blocks() {
        let info = StreamInfo {
            channels: 1,
            sample_rate: 44_100,
            total_duration: None,
        };
        let ring = HeapRb::<i16>::new(16);
        let (mut producer, consumer) = ring.split();
        let status = Arc::new(StreamStatus::new(info));
        let equalizer = EqualizerHandle::new(
            EqualizerSettings::disabled()
                .with_enabled(true)
                .with_preamp_db(6.0),
        );
        let mut source =
            RingSource::new(consumer, info, status, Duration::from_secs(30), equalizer);

        assert_eq!(producer.push_slice(&[5_000, -5_000]), 2);
        let boosted = source.next().expect("第一个样本");
        let lowered = source.next().expect("第二个样本");
        assert!((i32::from(boosted) - 9_976).abs() <= 1);
        assert!((i32::from(lowered) + 9_976).abs() <= 1);
    }

    #[test]
    fn resume_watermark_grows_and_resets() {
        let info = StreamInfo {
            channels: 2,
            sample_rate: 1_000,
            total_duration: None,
        };
        let status = StreamStatus::new(info);
        let base = status.resume_level();
        assert_eq!(base, info.samples_per_millis() * RESUME_MILLIS);

        status.raise_resume();
        assert!(status.resume_level() > base);
        for _ in 0..32 {
            status.raise_resume();
        }
        assert!(status.resume_level() <= info.samples_per_millis() * MAX_RESUME_MILLIS);

        status.reset_resume();
        assert_eq!(status.resume_level(), base);
    }

    #[test]
    fn decoded_pcm_matches_generated_wav() {
        let path = std::env::temp_dir().join(format!(
            "music-player-pcm-{}-{:?}.wav",
            std::process::id(),
            std::thread::current().id()
        ));
        let sample_rate = 8_000;
        let seconds = 2;
        write_test_wav(&path, seconds, sample_rate);
        let expected: Vec<i16> = (0..(sample_rate * seconds) as usize)
            .map(|index| ((index as f32 * 0.05).sin() * 8_000.0) as i16)
            .collect();

        let session = spawn_decoder(
            DecodeInput::File {
                path: path.clone(),
                hint: Some("wav".into()),
            },
            Duration::ZERO,
        );
        let decoded = drain_decoder(&session);
        let _ = std::fs::remove_file(path);
        // Symphonia 的 WAV demuxer 在文件末尾会丢掉不足一个 packet 的数据；
        // 这里验证已解出的部分逐样本一致，且缺失不超过一个 packet。
        assert!(
            decoded.len() > expected.len() / 2,
            "只解出 {} 个样本",
            decoded.len()
        );
        assert!(decoded.len() + 4608 >= expected.len());
        assert_eq!(&decoded[..], &expected[..decoded.len()]);
    }

    /// 消费解码线程输出的全部 PCM，直到流结束且环形缓冲连续为空。
    fn drain_decoder(session: &DecoderSession) -> Vec<i16> {
        let mut consumer = None;
        let mut finished = false;
        let mut idle_after_finish = 0;
        let mut decoded = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            while let Ok(event) = session.events.try_recv() {
                match event {
                    DecoderEvent::Ready {
                        consumer: ready, ..
                    } => consumer = Some(ready),
                    DecoderEvent::Finished => finished = true,
                    DecoderEvent::Error(error) => panic!("解码失败: {error}"),
                }
            }
            let popped = consumer.as_mut().map_or(0, |consumer| {
                let mut buffer = [0_i16; 1024];
                let popped = consumer.pop_slice(&mut buffer);
                decoded.extend_from_slice(&buffer[..popped]);
                popped
            });
            if finished && popped == 0 {
                idle_after_finish += 1;
                if idle_after_finish >= 5 {
                    break;
                }
            } else {
                idle_after_finish = 0;
            }
            thread::sleep(Duration::from_millis(2));
        }
        decoded
    }

    #[test]
    fn decoder_reports_ready_and_reseek_position() {
        let path = std::env::temp_dir().join(format!(
            "music-player-decoder-{}-{:?}.wav",
            std::process::id(),
            std::thread::current().id()
        ));
        write_test_wav(&path, 10, 8_000);

        let session = spawn_decoder(
            DecodeInput::File {
                path: path.clone(),
                hint: Some("wav".into()),
            },
            Duration::ZERO,
        );
        let DecoderEvent::Ready { position, .. } = session
            .events
            .recv_timeout(Duration::from_secs(5))
            .expect("首次 Ready")
        else {
            panic!("首次事件不是 Ready");
        };
        assert_eq!(position, Duration::ZERO);

        session
            .tx
            .send(DecoderCommand::Seek(Duration::from_millis(1_500)))
            .expect("发送 seek");
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut replayed = None;
        while Instant::now() < deadline {
            match session.events.recv_timeout(Duration::from_millis(200)) {
                Ok(DecoderEvent::Ready { position, .. }) => {
                    replayed = Some(position);
                    break;
                }
                Ok(DecoderEvent::Finished) => break,
                Ok(DecoderEvent::Error(error)) => panic!("解码失败: {error}"),
                Err(_) => {}
            }
        }
        assert_eq!(replayed, Some(Duration::from_millis(1_500)));

        drop(session);
        let _ = std::fs::remove_file(path);
    }

    fn write_test_wav(path: &Path, seconds: u32, sample_rate: u32) {
        std::fs::write(path, test_wav_bytes(seconds, sample_rate)).expect("写入测试 WAV");
    }

    fn test_wav_bytes(seconds: u32, sample_rate: u32) -> Vec<u8> {
        let samples = (seconds * sample_rate) as usize;
        let data_len = samples * 2;
        let mut bytes = Vec::with_capacity(44 + data_len);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&(data_len as u32).to_le_bytes());
        for index in 0..samples {
            let value = ((index as f32 * 0.05).sin() * 8_000.0) as i16;
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn remote_stream_decodes_same_samples_as_local_file() {
        let sample_rate = 8_000;
        let bytes = test_wav_bytes(2, sample_rate);
        let expected: Vec<i16> = (0..(sample_rate * 2) as usize)
            .map(|index| ((index as f32 * 0.05).sin() * 8_000.0) as i16)
            .collect();
        let url = serve_audio(bytes);
        let session = spawn_decoder(
            DecodeInput::Remote {
                url: PlayUrl {
                    url,
                    quality: music_core::Quality::Low128,
                    expires_in: None,
                    referer: None,
                    user_agent: None,
                },
                hint: Some("wav".into()),
                cached: None,
            },
            Duration::ZERO,
        );
        let decoded = drain_decoder(&session);
        assert!(!decoded.is_empty(), "远程流没有解出样本");
        let mismatched = decoded
            .iter()
            .zip(expected.iter())
            .position(|(actual, wanted)| actual != wanted);
        assert!(
            mismatched.is_none(),
            "第 {:?} 个样本不同（已解出 {} 个）: decoded {:?} / expected {:?}",
            mismatched,
            decoded.len(),
            &decoded[..8.min(decoded.len())],
            &expected[..8]
        );
    }

    #[test]
    fn range_reader_seeks_and_reopens_stream() {
        let data: Vec<u8> = (0..=255u8).cycle().take(4096).collect();
        let url = serve_audio(data.clone());
        let play = PlayUrl {
            url,
            quality: music_core::Quality::Low128,
            expires_in: None,
            referer: None,
            user_agent: None,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let mut reader = HttpRangeReader::open(&play, cancel, None).expect("open range reader");

        let mut first = [0u8; 16];
        reader.read_exact(&mut first).expect("read first");
        assert_eq!(first.as_slice(), &data[..16]);

        reader.seek(SeekFrom::Start(1024)).expect("seek start");
        let mut middle = [0u8; 16];
        reader.read_exact(&mut middle).expect("read middle");
        assert_eq!(middle.as_slice(), &data[1024..1040]);

        reader.seek(SeekFrom::End(-16)).expect("seek end");
        let mut tail = [0u8; 16];
        reader.read_exact(&mut tail).expect("read tail");
        assert_eq!(tail.as_slice(), &data[4080..]);
    }

    fn serve_audio(data: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test server");
        let address = listener.local_addr().expect("test server address");
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    continue;
                };
                let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
                let mut request_line = String::new();
                if reader.read_line(&mut request_line).is_err() {
                    continue;
                }
                let mut range_start = 0usize;
                for line in reader.lines().map_while(Result::ok) {
                    if line.is_empty() {
                        break;
                    }
                    let lower = line.to_ascii_lowercase();
                    if let Some(value) = lower.strip_prefix("range: bytes=") {
                        if let Ok(start) = value.trim_end_matches('-').parse::<usize>() {
                            range_start = start.min(data.len());
                        }
                    }
                }
                let body = &data[range_start..];
                let status = if range_start == 0 {
                    "200 OK"
                } else {
                    "206 Partial Content"
                };
                let content_range = if range_start == 0 {
                    String::new()
                } else {
                    format!(
                        "Content-Range: bytes {}-{}/{}\r\n",
                        range_start,
                        data.len().saturating_sub(1),
                        data.len()
                    )
                };
                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{content_range}Connection: close\r\n\r\n",
                    body.len()
                );
                if stream.write_all(header.as_bytes()).is_ok() {
                    let _ = stream.write_all(body);
                }
            }
        });
        format!("http://{address}/audio")
    }

    #[test]
    fn cache_writer_keeps_only_complete_files() {
        let dir = std::env::temp_dir().join(format!(
            "music-player-cache-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let path = dir.join("track.audio");

        // 完整读完：正式文件存在，内容一致，没有残留 .part。
        let mut writer = AudioCacheWriter::create(&path).expect("create cache writer");
        writer.append(b"hello");
        writer.append(b" world");
        writer.finish(Some(11));
        assert_eq!(std::fs::read(&path).unwrap(), b"hello world");
        assert!(!path.with_extension("part").exists());

        // 长度不符：丢弃，不留下正式文件。
        let _ = std::fs::remove_file(&path);
        let mut writer = AudioCacheWriter::create(&path).expect("create cache writer");
        writer.append(b"short");
        writer.finish(Some(100));
        assert!(!path.exists());
        assert!(!path.with_extension("part").exists());

        // 中途丢弃（跳转/切歌）：同样不留下任何文件。
        let mut writer = AudioCacheWriter::create(&path).expect("create cache writer");
        writer.append(b"partial");
        drop(writer);
        assert!(!path.exists());
        assert!(!path.with_extension("part").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
