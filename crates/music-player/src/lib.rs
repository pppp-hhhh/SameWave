//! 播放内核 —— 与平台无关。
//!
//! 这一层只消费 music-core 的 PlayUrl 与 Track，
//! 不关心音频来自网易云、酷狗还是 QQ，也不含任何平台逻辑。
//!
//! 模块：
//! - play       : ✅ 独立音频线程、加载 PlayUrl、解码、播控与播放快照
//! - queue      : ✅ 播放队列、循环与随机、下一首/上一首
//! - lyric_sync : ✅ 歌词时间轴同步、偏移校正、当前行/字定位
//! - equalizer  : ✅ 10 段 biquad EQ、预设与实时参数

pub mod equalizer;
pub mod lyric_sync;
pub mod play;
pub mod queue;
