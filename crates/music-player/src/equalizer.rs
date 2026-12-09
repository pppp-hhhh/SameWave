//! 10 段图形均衡器。
//!
//! 使用 RBJ cookbook 的 peaking EQ，按八度划分频段；每个声道独立维护
//! biquad 状态，支持立体声与多声道 PCM。处理位置固定在解码之后、rodio
//! 输出之前，因此与网易云、酷狗、QQ 的音频来源无关。
//!
//! 实时参数通过 [`EqualizerHandle`] 的原子快照发布，音频回调只读取原子值，
//! 不获取系统互斥锁。尚未实现：响度归一化、淡入淡出、播放速率与 gapless。

use std::hint::spin_loop;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;

/// 均衡器频段数量。
pub const BAND_COUNT: usize = 10;

/// 10 段均衡器的中心频率。
pub const BAND_FREQUENCIES_HZ: [f32; BAND_COUNT] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0, 16_000.0,
];

/// 单段增益下限（dB）。
pub const MIN_GAIN_DB: f32 = -12.0;
/// 单段增益上限（dB）。
pub const MAX_GAIN_DB: f32 = 12.0;
/// 前级增益下限（dB）。
pub const MIN_PREAMP_DB: f32 = -12.0;
/// 前级增益上限（dB）。
pub const MAX_PREAMP_DB: f32 = 12.0;

const BAND_Q: f32 = 1.0;
const PCM_SCALE: f32 = 32_768.0;

/// 内置均衡器预设。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EqualizerPreset {
    Flat,
    Pop,
    Rock,
    Classical,
    Vocal,
    Bass,
    Treble,
}

impl EqualizerPreset {
    /// 全部预设，供设置界面枚举。
    pub const ALL: [Self; 7] = [
        Self::Flat,
        Self::Pop,
        Self::Rock,
        Self::Classical,
        Self::Vocal,
        Self::Bass,
        Self::Treble,
    ];

    /// 中文显示名。
    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "平直",
            Self::Pop => "流行",
            Self::Rock => "摇滚",
            Self::Classical => "古典",
            Self::Vocal => "人声",
            Self::Bass => "低音",
            Self::Treble => "高音",
        }
    }

    /// 预设的 10 段增益（dB）。
    pub fn gains_db(self) -> [f32; BAND_COUNT] {
        match self {
            Self::Flat => [0.0; BAND_COUNT],
            Self::Pop => [-1.0, 1.0, 3.0, 3.0, 1.0, -1.0, -1.0, 1.0, 2.0, 2.0],
            Self::Rock => [5.0, 4.0, 3.0, 1.0, -1.0, -1.0, 1.0, 3.0, 4.0, 5.0],
            Self::Classical => [4.0, 3.0, 2.0, 0.0, -1.0, -1.0, 0.0, 2.0, 3.0, 4.0],
            Self::Vocal => [-2.0, -3.0, -1.0, 2.0, 4.0, 5.0, 4.0, 2.0, -1.0, -2.0],
            Self::Bass => [8.0, 6.0, 4.0, 2.0, 0.0, -1.0, -2.0, -3.0, -4.0, -5.0],
            Self::Treble => [-5.0, -4.0, -3.0, -2.0, -1.0, 0.0, 2.0, 4.0, 6.0, 8.0],
        }
    }
}

/// 均衡器参数。
///
/// 构造时会把前级与各段增益限制在公开范围内；默认关闭，避免播放行为
/// 在用户未显式开启音效时发生变化。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqualizerSettings {
    enabled: bool,
    preamp_db: f32,
    gains_db: [f32; BAND_COUNT],
}

impl EqualizerSettings {
    /// 关闭均衡器且所有增益归零。
    pub const fn disabled() -> Self {
        Self {
            enabled: false,
            preamp_db: 0.0,
            gains_db: [0.0; BAND_COUNT],
        }
    }

    /// 从预设构造已启用的均衡器参数。
    pub fn preset(preset: EqualizerPreset) -> Self {
        Self {
            enabled: true,
            preamp_db: 0.0,
            gains_db: preset.gains_db(),
        }
    }

    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn with_preamp_db(mut self, preamp_db: f32) -> Self {
        self.preamp_db = sanitize_db(preamp_db, MIN_PREAMP_DB, MAX_PREAMP_DB);
        self
    }

    /// 设置单段增益。越界频段索引会被忽略。
    pub fn with_gain_db(mut self, band: usize, gain_db: f32) -> Self {
        if let Some(slot) = self.gains_db.get_mut(band) {
            *slot = sanitize_db(gain_db, MIN_GAIN_DB, MAX_GAIN_DB);
        }
        self
    }

    /// 一次性设置 10 段增益。
    pub fn with_gains_db(mut self, gains_db: [f32; BAND_COUNT]) -> Self {
        self.gains_db = gains_db.map(|gain_db| sanitize_db(gain_db, MIN_GAIN_DB, MAX_GAIN_DB));
        self
    }

    pub fn is_enabled(self) -> bool {
        self.enabled
    }

    pub fn preamp_db(self) -> f32 {
        self.preamp_db
    }

    pub fn gains_db(self) -> [f32; BAND_COUNT] {
        self.gains_db
    }

    pub fn gain_db(self, band: usize) -> Option<f32> {
        self.gains_db.get(band).copied()
    }

    fn from_stored(enabled: bool, preamp_db: f32, gains_db: [f32; BAND_COUNT]) -> Self {
        Self {
            enabled,
            preamp_db,
            gains_db,
        }
    }
}

impl Default for EqualizerSettings {
    fn default() -> Self {
        Self::disabled()
    }
}

/// 可在播放过程中实时更新的均衡器参数句柄。
///
/// 设置线程写入参数，音频线程在每个 PCM 块开始时读取一份一致的快照。
/// 句柄可克隆并跨线程共享。
#[derive(Debug, Clone)]
pub struct EqualizerHandle {
    state: Arc<EqualizerState>,
}

impl EqualizerHandle {
    pub fn new(settings: EqualizerSettings) -> Self {
        Self {
            state: Arc::new(EqualizerState::new(settings)),
        }
    }

    pub fn set(&self, settings: EqualizerSettings) {
        self.state.store(settings);
    }

    pub fn settings(&self) -> EqualizerSettings {
        self.state.load()
    }
}

impl Default for EqualizerHandle {
    fn default() -> Self {
        Self::new(EqualizerSettings::default())
    }
}

impl From<EqualizerSettings> for EqualizerHandle {
    fn from(settings: EqualizerSettings) -> Self {
        Self::new(settings)
    }
}

#[derive(Debug)]
struct EqualizerState {
    revision: AtomicUsize,
    writing: AtomicBool,
    enabled: AtomicBool,
    preamp_bits: AtomicU32,
    gains_bits: [AtomicU32; BAND_COUNT],
}

impl EqualizerState {
    fn new(settings: EqualizerSettings) -> Self {
        Self {
            revision: AtomicUsize::new(0),
            writing: AtomicBool::new(false),
            enabled: AtomicBool::new(settings.enabled),
            preamp_bits: AtomicU32::new(settings.preamp_db.to_bits()),
            gains_bits: std::array::from_fn(|band| {
                AtomicU32::new(settings.gains_db[band].to_bits())
            }),
        }
    }

    fn store(&self, settings: EqualizerSettings) {
        while self
            .writing
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            spin_loop();
        }

        let revision = self.revision.load(Ordering::Relaxed);
        self.revision
            .store(revision.wrapping_add(1), Ordering::Release);
        self.enabled.store(settings.enabled, Ordering::Relaxed);
        self.preamp_bits
            .store(settings.preamp_db.to_bits(), Ordering::Relaxed);
        for (target, gain_db) in self.gains_bits.iter().zip(settings.gains_db) {
            target.store(gain_db.to_bits(), Ordering::Relaxed);
        }
        self.revision
            .store(revision.wrapping_add(2), Ordering::Release);
        self.writing.store(false, Ordering::Release);
    }

    fn load(&self) -> EqualizerSettings {
        loop {
            let before = self.revision.load(Ordering::Acquire);
            if before & 1 != 0 {
                spin_loop();
                continue;
            }
            let enabled = self.enabled.load(Ordering::Relaxed);
            let preamp_db = f32::from_bits(self.preamp_bits.load(Ordering::Relaxed));
            let gains_db = std::array::from_fn(|band| {
                f32::from_bits(self.gains_bits[band].load(Ordering::Relaxed))
            });
            let after = self.revision.load(Ordering::Acquire);
            if before == after {
                return EqualizerSettings::from_stored(enabled, preamp_db, gains_db);
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    bypass: bool,
}

impl Biquad {
    const IDENTITY: Self = Self {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
        bypass: true,
    };

    /// RBJ cookbook peaking EQ，系数已按 a0 归一化。
    fn peaking(frequency_hz: f32, sample_rate: u32, gain_db: f32) -> Self {
        let nyquist = sample_rate as f32 * 0.5;
        if gain_db.abs() < 0.000_001 || frequency_hz >= nyquist || frequency_hz <= 0.0 {
            return Self::IDENTITY;
        }

        let a = 10f32.powf(gain_db / 40.0);
        let omega = 2.0 * std::f32::consts::PI * frequency_hz / sample_rate as f32;
        let sin = omega.sin();
        let cos = omega.cos();
        let alpha = sin / (2.0 * BAND_Q);
        let a0 = 1.0 + alpha / a;
        let coefficients = Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos) / a0,
            a2: (1.0 - alpha / a) / a0,
            bypass: false,
        };
        if [
            coefficients.b0,
            coefficients.b1,
            coefficients.b2,
            coefficients.a1,
            coefficients.a2,
        ]
        .iter()
        .all(|coefficient| coefficient.is_finite())
        {
            coefficients
        } else {
            Self::IDENTITY
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct BiquadState {
    z1: f32,
    z2: f32,
}

/// 有状态的多声道均衡器处理器。
///
/// `process` 可以在任意 PCM 块边界调用；声道轮转跨块保留，因此环形缓冲
/// 一次取出的样本数不是声道数的整数倍时也不会把左右声道串位。
#[derive(Debug)]
pub struct EqualizerProcessor {
    channels: usize,
    sample_rate: u32,
    filters: [Biquad; BAND_COUNT],
    states: Vec<[BiquadState; BAND_COUNT]>,
    settings: EqualizerSettings,
    next_channel: usize,
}

impl EqualizerProcessor {
    /// 按音频流的声道数与采样率创建处理器。`channels` 至少为 1，最多 32；
    /// 非法采样率会按 1 Hz 处理，此时所有频段自动旁路。
    pub fn new(channels: usize, sample_rate: u32) -> Self {
        let channels = channels.clamp(1, 32);
        let sample_rate = sample_rate.max(1);
        Self {
            channels,
            sample_rate,
            filters: [Biquad::IDENTITY; BAND_COUNT],
            states: vec![[BiquadState::default(); BAND_COUNT]; channels],
            settings: EqualizerSettings::default(),
            next_channel: 0,
        }
    }

    /// 处理一块交错 PCM。输入和输出都使用 `i16`，输出会被限制在
    /// `i16::MIN..=i16::MAX`，避免 EQ 或前级增益造成整数回绕。
    pub fn process(&mut self, samples: &mut [i16], settings: &EqualizerSettings) {
        self.refresh_settings(settings);

        if !settings.enabled {
            self.clear_filter_states();
            self.advance_channels(samples.len());
            return;
        }

        let preamp = db_to_amplitude(settings.preamp_db);
        if !self.filters.iter().any(|filter| !filter.bypass) {
            self.clear_filter_states();
            if preamp != 1.0 {
                for sample in samples.iter_mut() {
                    *sample = scale_sample(*sample, preamp);
                }
            }
            self.advance_channels(samples.len());
            return;
        }

        for sample in samples.iter_mut() {
            let channel = self.next_channel;
            self.next_channel += 1;
            if self.next_channel == self.channels {
                self.next_channel = 0;
            }

            let mut value = f32::from(*sample) / PCM_SCALE * preamp;
            for band in 0..BAND_COUNT {
                let filter = self.filters[band];
                if filter.bypass {
                    continue;
                }
                let state = &mut self.states[channel][band];
                let output = filter.b0 * value + state.z1;
                state.z1 = filter.b1 * value - filter.a1 * output + state.z2;
                state.z2 = filter.b2 * value - filter.a2 * output;
                value = output;
            }
            *sample = to_i16(value);
        }
    }

    /// 清空滤波器历史与声道轮转状态。切换音频流时调用。
    pub fn reset(&mut self) {
        self.clear_filter_states();
        self.next_channel = 0;
    }

    fn refresh_settings(&mut self, settings: &EqualizerSettings) {
        if self.settings == *settings {
            return;
        }
        self.settings = *settings;
        for band in 0..BAND_COUNT {
            let next = Biquad::peaking(
                BAND_FREQUENCIES_HZ[band],
                self.sample_rate,
                settings.gains_db[band],
            );
            if self.filters[band].bypass != next.bypass {
                for channel in 0..self.channels {
                    self.states[channel][band] = BiquadState::default();
                }
            }
            self.filters[band] = next;
        }
    }

    fn clear_filter_states(&mut self) {
        for states in &mut self.states {
            *states = [BiquadState::default(); BAND_COUNT];
        }
    }

    fn advance_channels(&mut self, sample_count: usize) {
        self.next_channel = (self.next_channel + sample_count) % self.channels;
    }
}

fn sanitize_db(value: f32, min: f32, max: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(min, max)
    }
}

fn db_to_amplitude(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

fn scale_sample(sample: i16, gain: f32) -> i16 {
    to_i16(f32::from(sample) / PCM_SCALE * gain)
}

fn to_i16(value: f32) -> i16 {
    if value.is_nan() {
        return 0;
    }
    (value * PCM_SCALE)
        .round()
        .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: [i16; 8] = [10_000, -10_000, 3_000, -3_000, 0, 1, -1, 32_767];

    #[test]
    fn flat_preset_is_transparent() {
        let settings = EqualizerSettings::preset(EqualizerPreset::Flat);
        let mut processor = EqualizerProcessor::new(1, 44_100);
        let mut samples = SOURCE;
        processor.process(&mut samples, &settings);
        assert_eq!(samples, SOURCE);
    }

    #[test]
    fn disabled_settings_bypass_filters_and_preamp() {
        let settings = EqualizerSettings::preset(EqualizerPreset::Rock)
            .with_enabled(false)
            .with_preamp_db(MAX_PREAMP_DB);
        let mut processor = EqualizerProcessor::new(2, 44_100);
        let mut samples = SOURCE;
        processor.process(&mut samples, &settings);
        assert_eq!(samples, SOURCE);
    }

    #[test]
    fn preamp_scales_and_clips_samples() {
        let settings = EqualizerSettings::disabled()
            .with_enabled(true)
            .with_preamp_db(6.0);
        let mut processor = EqualizerProcessor::new(1, 44_100);
        let mut samples = [10_000, -10_000, 3_000, -3_000];
        processor.process(&mut samples, &settings);

        let expected = [19_953, -19_953, 5_986, -5_986];
        for (output, expected) in samples.into_iter().zip(expected) {
            assert!((i32::from(output) - expected).abs() <= 1);
        }

        let settings = settings.with_preamp_db(MAX_PREAMP_DB);
        let mut samples = [20_000, -20_000, 32_767, i16::MIN];
        processor.process(&mut samples, &settings);
        assert_eq!(samples, [i16::MAX, i16::MIN, i16::MAX, i16::MIN]);
    }

    #[test]
    fn stereo_filter_state_does_not_leak_between_channels() {
        let settings = EqualizerSettings::disabled()
            .with_enabled(true)
            .with_gain_db(1, MAX_GAIN_DB);
        let mut processor = EqualizerProcessor::new(2, 44_100);
        let mut samples = [10_000, 0, -8_000, 0, 0, 0, 0, 0];
        processor.process(&mut samples, &settings);

        for frame in samples.chunks_exact(2) {
            assert_eq!(frame[1], 0);
        }
        assert!(samples.chunks_exact(2).any(|frame| frame[0] != 0));
    }

    #[test]
    fn arbitrary_block_boundaries_keep_channel_alignment_and_state() {
        let settings = EqualizerSettings::preset(EqualizerPreset::Rock).with_preamp_db(-3.0);
        let input: Vec<i16> = (0..480)
            .map(|index| ((index as f32 * 0.13).sin() * 12_000.0).round() as i16)
            .collect();

        let mut whole = input.clone();
        let mut single = EqualizerProcessor::new(2, 44_100);
        single.process(&mut whole, &settings);

        let mut split = input;
        let mut processor = EqualizerProcessor::new(2, 44_100);
        processor.process(&mut split[..301], &settings);
        processor.process(&mut split[301..], &settings);
        assert_eq!(whole, split);
    }

    #[test]
    fn band_above_nyquist_is_bypassed() {
        let settings = EqualizerSettings::disabled()
            .with_enabled(true)
            .with_gain_db(9, MAX_GAIN_DB);
        let mut processor = EqualizerProcessor::new(1, 8_000);
        let mut samples = SOURCE;
        processor.process(&mut samples, &settings);
        assert_eq!(samples, SOURCE);
    }

    #[test]
    fn presets_have_ten_bounded_gains() {
        for preset in EqualizerPreset::ALL {
            let gains = preset.gains_db();
            assert_eq!(gains.len(), BAND_COUNT);
            assert!(gains
                .iter()
                .all(|gain| (MIN_GAIN_DB..=MAX_GAIN_DB).contains(gain)));
        }
        assert_eq!(EqualizerPreset::Flat.gains_db(), [0.0; BAND_COUNT]);
        assert!(EqualizerPreset::Vocal
            .gains_db()
            .iter()
            .any(|gain| *gain > 0.0));
    }

    #[test]
    fn settings_clamp_invalid_values_and_ignore_bad_band() {
        let settings = EqualizerSettings::disabled()
            .with_enabled(true)
            .with_preamp_db(f32::NAN)
            .with_preamp_db(99.0)
            .with_gain_db(0, f32::NAN)
            .with_gain_db(1, 99.0)
            .with_gain_db(BAND_COUNT, 5.0);

        assert!(settings.is_enabled());
        assert_eq!(settings.preamp_db(), MAX_PREAMP_DB);
        assert_eq!(settings.gain_db(0), Some(0.0));
        assert_eq!(settings.gain_db(1), Some(MAX_GAIN_DB));
        assert_eq!(settings.gain_db(BAND_COUNT), None);
    }

    #[test]
    fn handle_publishes_latest_settings() {
        let handle = EqualizerHandle::default();
        assert_eq!(handle.settings(), EqualizerSettings::default());

        let preset = EqualizerSettings::preset(EqualizerPreset::Rock).with_preamp_db(-2.0);
        handle.set(preset);
        assert_eq!(handle.settings(), preset);

        let custom = EqualizerSettings::disabled()
            .with_enabled(true)
            .with_gain_db(3, 5.0);
        handle.set(custom);
        assert_eq!(handle.settings(), custom);
    }
}
