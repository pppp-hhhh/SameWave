//! 桌面端设计 token。
//!
//! 视觉语言来自 `design/heyuan-desktop/ypm`：纯黑底、深灰分层、白色药丸控件、
//! 大圆角和紧字距的大标题。这里集中维护颜色与尺寸，避免页面里散落魔数。

use gpui_kit::{Hsla, Pixels, px, rgb};
use music_core::PlatformId;
use std::sync::atomic::{AtomicBool, Ordering};

pub const BG_HEX: u32 = 0x0A0A0B;
pub const SURFACE_HEX: u32 = 0x161618;
pub const SURFACE_2_HEX: u32 = 0x1E1E21;
pub const SURFACE_3_HEX: u32 = 0x28282C;
pub const NETEASE_HEX: u32 = 0xC4564A;
pub const KUGOU_HEX: u32 = 0x4A82C4;
pub const QQ_HEX: u32 = 0x4A9E6E;
pub const POSITIVE_HEX: u32 = 0x4CC38A;
pub const DANGER_HEX: u32 = 0xFF6B5E;

pub const R_SM: f32 = 10.;
pub const R_MD: f32 = 14.;
pub const R_LG: f32 = 18.;
pub const R_CARD: f32 = 22.;
pub const R_XL: f32 = 28.;

pub const RAIL_WIDTH: f32 = 84.;
pub const PLAYBAR_HEIGHT: f32 = 58.;

const LIGHT_BG_HEX: u32 = 0xF4F3EF;
const LIGHT_SURFACE_HEX: u32 = 0xFCFBF8;
const LIGHT_SURFACE_2_HEX: u32 = 0xEDEAE3;
const LIGHT_SURFACE_3_HEX: u32 = 0xE2DED5;
const LIGHT_TEXT_HEX: u32 = 0x171716;
const LIGHT_POSITIVE_HEX: u32 = 0x21835A;
const LIGHT_DANGER_HEX: u32 = 0xCC4A40;

static LIGHT_MODE: AtomicBool = AtomicBool::new(false);

/// 切换桌面端运行时主题。
///
/// GPUI Kit 组件主题与这里的业务 token 必须同时切换：前者负责输入框、菜单
/// 等通用控件，后者负责页面背景、文字和卡片。这里只存一个进程内布尔值，
/// 实际偏好仍由 `AppConfig.theme` 持久化。
pub fn set_light_mode(light: bool) {
    LIGHT_MODE.store(light, Ordering::Relaxed);
}

pub fn is_light() -> bool {
    LIGHT_MODE.load(Ordering::Relaxed)
}

pub fn bg() -> Hsla {
    rgb(if is_light() { LIGHT_BG_HEX } else { BG_HEX }).into()
}

pub fn surface() -> Hsla {
    rgb(if is_light() {
        LIGHT_SURFACE_HEX
    } else {
        SURFACE_HEX
    })
    .into()
}

pub fn surface_2() -> Hsla {
    rgb(if is_light() {
        LIGHT_SURFACE_2_HEX
    } else {
        SURFACE_2_HEX
    })
    .into()
}

pub fn surface_3() -> Hsla {
    rgb(if is_light() {
        LIGHT_SURFACE_3_HEX
    } else {
        SURFACE_3_HEX
    })
    .into()
}

pub fn text() -> Hsla {
    rgb(if is_light() { LIGHT_TEXT_HEX } else { 0xFFFFFF }).into()
}

pub fn text_2() -> Hsla {
    text().opacity(0.66)
}

pub fn text_3() -> Hsla {
    text().opacity(0.50)
}

pub fn line() -> Hsla {
    text().opacity(0.08)
}

pub fn positive() -> Hsla {
    rgb(if is_light() {
        LIGHT_POSITIVE_HEX
    } else {
        POSITIVE_HEX
    })
    .into()
}

pub fn danger() -> Hsla {
    rgb(if is_light() {
        LIGHT_DANGER_HEX
    } else {
        DANGER_HEX
    })
    .into()
}

pub fn platform_color(platform: PlatformId) -> Hsla {
    match platform {
        PlatformId::Netease => rgb(NETEASE_HEX).into(),
        PlatformId::Kugou => rgb(KUGOU_HEX).into(),
        PlatformId::QQ => rgb(QQ_HEX).into(),
        PlatformId::Local => text_3(),
    }
}

pub fn platform_short(platform: PlatformId) -> &'static str {
    match platform {
        PlatformId::Netease => "网",
        PlatformId::Kugou => "酷",
        PlatformId::QQ => "Q",
        PlatformId::Local => "本",
    }
}

/// 封面占位色。设计稿不使用外部图片，而是按曲目标识生成稳定渐变。
pub fn cover_colors(seed: &str) -> (Hsla, Hsla) {
    const PALETTE: &[(u32, u32)] = &[
        (0x9B8AA6, 0x584A61),
        (0x8FA598, 0x4B5A51),
        (0xB79A94, 0x6A504B),
        (0x8D9BB0, 0x4A5668),
        (0xB0A48C, 0x615846),
        (0xA79CB8, 0x5C5468),
        (0x94A9A0, 0x4E5E56),
        (0xC79A5E, 0x5E4020),
        (0x7E6E9A, 0x2A2038),
        (0x5E7E9A, 0x1E2A38),
        (0xD03A78, 0x5E0A28),
        (0x7B6A8E, 0x2A2234),
    ];

    let mut hash = 0u64;
    for byte in seed.bytes() {
        hash = hash
            .wrapping_mul(1099511628211)
            .wrapping_add(u64::from(byte));
    }
    let (from, to) = PALETTE[hash as usize % PALETTE.len()];
    (rgb(from).into(), rgb(to).into())
}

pub fn cover_glyph(title: &str) -> String {
    title
        .chars()
        .next()
        .map_or_else(|| "♪".into(), |c| c.to_string())
}

/// 正在播放页的背景底色：取封面主色压暗，保证白色文字始终可读。
pub fn tint(seed: &str) -> Hsla {
    tint_from_hsla(cover_colors(seed).0)
}

/// 真实封面加载完成前使用设计占位色，完成后切换到封面采样色。
pub fn tint_for_cover(color: Option<u32>, seed: &str) -> Hsla {
    color
        .map(|hex| rgb(hex).into())
        .map(tint_from_hsla)
        .unwrap_or_else(|| tint(seed))
}

fn tint_from_hsla(from: Hsla) -> Hsla {
    let saturation = if from.s < 0.05 {
        from.s
    } else if is_light() {
        (from.s * 0.38).clamp(0.08, 0.48)
    } else {
        (from.s * 0.85).clamp(0.18, 0.72)
    };
    Hsla {
        h: from.h,
        s: saturation,
        l: if is_light() {
            0.88
        } else {
            (from.l * 0.36).clamp(0.10, 0.27)
        },
        a: 1.,
    }
}

pub fn radius(value: f32) -> Pixels {
    px(value)
}

pub fn full_radius() -> Pixels {
    px(9999.)
}

pub fn gradient(angle: f32, from: Hsla, to: Hsla) -> gpui_kit::Background {
    gpui_kit::linear_gradient(
        angle,
        gpui_kit::linear_color_stop(from, 0.),
        gpui_kit::linear_color_stop(to, 1.),
    )
}
