//! 正在播放页的歌词面板。
//!
//! 面板是独立实体：播放进度、字号、开关与滚动动画只重绘歌词本身，不会带着
//! 封面、播放条整页重建。默认跟随当前行；用户一旦滚轮或触控板滚动，就锁定
//! 当前浏览位置、不再被播放进度拖走，直到点「回到当前」或点击某一行 seek。
//! 当前行按播放进度逐字由暗变亮；显示位置逐帧平滑逼近目标，每行高度固定。

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClipboardItem, Context, FontWeight, IntoElement, ParentElement, Render,
    ScrollDelta, ScrollEvent, SharedString, Styled, StyledText, Task, Window, div, px,
};
use music_core::LyricLine;

use crate::model::LyricData;
use crate::theme;

/// 视口顶部与底部各多渲染的行数：亚像素平移不会露出空白。
const VIEW_BUFFER_LINES: usize = 2;
/// 平滑滚动的时间常数（秒）：越小越跟手，越大越柔。
const SMOOTH_TAU: f32 = 0.06;
/// 位置收敛阈值（单位：行），小于它就认为已经到位。
const SETTLE_EPSILON: f32 = 0.004;
/// 平滑滚动的推进间隔，约 125Hz，足够跟上高刷屏。
const ANIMATION_TICK_MS: u64 = 8;
/// 动画超过这么久没推进就认为停摆，渲染改用目标位置，避免滚不动。
const ANIMATION_STALE: Duration = Duration::from_millis(200);
/// 字体档位范围。
const FONT_MIN: f32 = 20.;
const FONT_MAX: f32 = 42.;

type SeekHandler = Arc<dyn Fn(Duration, &mut Window, &mut App) + 'static>;
type NoticeHandler = Arc<dyn Fn(String, &mut Window, &mut App) + 'static>;

/// 歌词滚动状态：目标位置与显示位置分离，由帧动画插值。
#[derive(Clone, Copy, Debug)]
struct LyricScroll {
    /// 手动浏览时锁定的中心行；`None` 表示跟随播放进度。
    manual: Option<f32>,
    /// 当前显示的中心行。
    position: f32,
    /// 目标中心行：手动浏览时取 `manual`，否则取当前播放行。
    target: f32,
    /// 帧动画是否已在调度。
    animating: bool,
    /// 上一帧的时刻，用于帧率无关的插值。
    last_frame: Option<Instant>,
    /// 是否已经按当前歌词对齐过；换歌词后第一帧直接落位，不做长距离动画。
    ready: bool,
}

impl Default for LyricScroll {
    fn default() -> Self {
        Self {
            manual: None,
            position: 0.,
            target: 0.,
            animating: false,
            last_frame: None,
            ready: false,
        }
    }
}

/// 行度量：所有行共用同一高度，平移量才能换算成精确像素。
#[derive(Clone, Copy, Debug)]
struct Metrics {
    base: f32,
    active: f32,
    /// 主文本行的固定高度，取当前行与非当前行行高的较大值。
    main: f32,
    /// 翻译行高度；关闭时为 0。
    translated: f32,
    /// 罗马音行高度；关闭时为 0。
    romanized: f32,
    /// 单行总高度。
    row: f32,
}

/// 按字号与开关算出一行的高度度量。
///
/// 行高必须固定：内容平移量按「行数 × 行高」换算，各行高度不一致会让当前行
/// 随累计行数漂移，看起来就是滚动手感发飘。
fn metrics_for(font_size: f32, show_translation: bool, show_romanized: bool) -> Metrics {
    let base = font_size.clamp(FONT_MIN, FONT_MAX);
    let active = (base * 1.55).clamp(40., 60.);
    // 活动行字号更大，行内文本高度取两者较大值，保证两种行都能完整放下。
    let main = (active * 1.08).max(base * 1.3);
    let translated = if show_translation { 22. } else { 0. };
    let romanized = if show_romanized { 20. } else { 0. };
    let sub_rows = usize::from(show_translation) + usize::from(show_romanized);
    // 主行 + 副行 + 副行之间的 2px 间隙，末尾多留 10px 呼吸空间。
    let row = main + translated + romanized + sub_rows as f32 * 2. + 10.;
    Metrics {
        base,
        active,
        main,
        translated,
        romanized,
        row,
    }
}

pub struct LyricPanel {
    data: Option<Arc<LyricData>>,
    error: Option<String>,
    position: Duration,
    font_size: f32,
    show_translation: bool,
    show_romanized: bool,
    show_time: bool,
    background: bool,
    /// 平滑滚动任务句柄；动画结束时清空。
    animation_task: Option<Task<()>>,
    scroll: LyricScroll,
    on_seek: SeekHandler,
    on_notice: NoticeHandler,
}

impl LyricPanel {
    pub fn new(on_seek: SeekHandler, on_notice: NoticeHandler) -> Self {
        Self {
            data: None,
            error: None,
            position: Duration::ZERO,
            font_size: 26.,
            show_translation: true,
            show_romanized: false,
            show_time: false,
            background: true,
            animation_task: None,
            scroll: LyricScroll::default(),
            on_seek,
            on_notice,
        }
    }

    /// 替换歌词内容；内容变化时滚动位置回到当前行。返回是否有变化。
    pub fn set_lyric(&mut self, data: Option<Arc<LyricData>>, error: Option<String>) -> bool {
        let same_data = match (&self.data, &data) {
            (None, None) => true,
            (Some(current), Some(next)) => Arc::ptr_eq(current, next),
            _ => false,
        };
        if same_data && self.error == error {
            return false;
        }
        if !same_data {
            self.scroll = LyricScroll::default();
        }
        self.data = data;
        self.error = error;
        true
    }

    /// 同步播放进度。
    ///
    /// 返回值表示「是否需要重绘」：当前行要按逐字进度刷新，所以有歌词时
    /// 每次位置变化都会重绘；没有任何歌词时只更新状态。
    pub fn set_position(&mut self, position: Duration) -> bool {
        if self.position == position {
            return false;
        }
        self.position = position;
        self.data.as_ref().is_some_and(|data| !data.is_empty())
    }

    /// 当前播放行下标。
    pub fn current_line_index(&self) -> Option<usize> {
        self.data
            .as_ref()
            .and_then(|data| data.cursor.line_index_at(self.position))
    }

    fn metrics(&self) -> Metrics {
        metrics_for(self.font_size, self.show_translation, self.show_romanized)
    }

    /// 把手动锁定位置（或当前播放行）写进目标位置，必要时启动平滑动画。
    fn sync_scroll(&mut self, cx: &mut Context<Self>) {
        let Some(data) = self.data.as_ref() else {
            self.scroll = LyricScroll::default();
            return;
        };
        if data.is_empty() {
            return;
        }
        let current = data.cursor.line_index_at(self.position).unwrap_or(0) as f32;
        if !self.scroll.ready {
            // 换歌词后的第一帧直接落位，不做长距离动画。
            self.scroll = LyricScroll {
                manual: None,
                position: current,
                target: current,
                ready: true,
                ..LyricScroll::default()
            };
            return;
        }
        let target = self.scroll.manual.unwrap_or(current);
        if (target - self.scroll.target).abs() < f32::EPSILON {
            return;
        }
        self.scroll.target = target;
        self.kick_animation(cx);
    }

    /// 启动推进任务。
    ///
    /// 用后台定时器而不是帧回调驱动：帧回调依赖窗口当帧可见，一旦窗口被遮挡
    /// 就停摆，滚动看起来像「没反应」；定时器与窗口状态无关，收尾也更可控。
    fn kick_animation(&mut self, cx: &mut Context<Self>) {
        if self.scroll.animating {
            return;
        }
        self.scroll.animating = true;
        self.scroll.last_frame = Some(Instant::now());
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(ANIMATION_TICK_MS))
                    .await;
                let keep_going = this
                    .update(cx, |panel, cx| {
                        panel.advance_scroll();
                        cx.notify();
                        panel.scroll.animating
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        });
        self.animation_task = Some(task);
    }

    /// 推进一帧：位置按时间常数逼近目标，到位后停止。
    fn advance_scroll(&mut self) {
        let now = Instant::now();
        let elapsed = self
            .scroll
            .last_frame
            .map(|last| now.duration_since(last).as_secs_f32())
            .unwrap_or(ANIMATION_TICK_MS as f32 / 1000.)
            .clamp(0., 0.1);
        self.scroll.last_frame = Some(now);
        let next = next_position(self.scroll.position, self.scroll.target, elapsed);
        if (next - self.scroll.target).abs() <= SETTLE_EPSILON {
            self.scroll.position = self.scroll.target;
            self.scroll.animating = false;
            self.scroll.last_frame = None;
            self.animation_task = None;
        } else {
            self.scroll.position = next;
        }
    }

    /// 回到当前行：解除手动锁定并让目标重新跟随。
    fn recenter(&mut self, cx: &mut Context<Self>) {
        self.scroll.manual = None;
        self.sync_scroll(cx);
        cx.notify();
    }

    fn toolbar(&self, current: usize, total: usize, cx: &mut Context<Self>) -> AnyElement {
        let manual = self.scroll.manual.is_some();
        let base_size = self.font_size.clamp(FONT_MIN, FONT_MAX);
        div()
            .w_full()
            .mt(px(14.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::text().opacity(0.62))
                    .child(format!("{}/{}", current + 1, total.max(1))),
            )
            .child(lyric_chip(
                "翻译",
                self.show_translation,
                "lyric-toggle-translation",
                cx.listener(|this, _, _, cx| {
                    this.show_translation = !this.show_translation;
                    cx.notify();
                }),
            ))
            .child(lyric_chip(
                "罗马音",
                self.show_romanized,
                "lyric-toggle-romanized",
                cx.listener(|this, _, _, cx| {
                    this.show_romanized = !this.show_romanized;
                    cx.notify();
                }),
            ))
            .child(lyric_chip(
                "时间",
                self.show_time,
                "lyric-toggle-time",
                cx.listener(|this, _, _, cx| {
                    this.show_time = !this.show_time;
                    cx.notify();
                }),
            ))
            .child(lyric_chip(
                "背景",
                self.background,
                "lyric-toggle-background",
                cx.listener(|this, _, _, cx| {
                    this.background = !this.background;
                    cx.notify();
                }),
            ))
            .child(div().flex_1())
            .child(lyric_icon_button(
                IconName::Minus,
                "lyric-font-smaller",
                cx.listener(|this, _, _, cx| {
                    this.font_size = (this.font_size - 2.).clamp(FONT_MIN, FONT_MAX);
                    cx.notify();
                }),
            ))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(theme::text().opacity(0.54))
                    .child(format!("{}px", base_size.round() as i32)),
            )
            .child(lyric_icon_button(
                IconName::Plus,
                "lyric-font-larger",
                cx.listener(|this, _, _, cx| {
                    this.font_size = (this.font_size + 2.).clamp(FONT_MIN, FONT_MAX);
                    cx.notify();
                }),
            ))
            .child(lyric_icon_button(
                IconName::Copy,
                "lyric-copy",
                cx.listener(|this, _, window, cx| {
                    let copied = this
                        .data
                        .as_ref()
                        .map(|data| lyric_plain_text(data.cursor.lyric(), data.cursor.offset_ms()))
                        .unwrap_or_default();
                    if !copied.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(copied));
                        let notice = this.on_notice.clone();
                        notice("已复制全部歌词".into(), window, cx);
                    }
                }),
            ))
            .child(
                div()
                    .h(px(26.))
                    .px(px(9.))
                    .rounded_full()
                    .bg(if manual {
                        theme::text().opacity(0.18)
                    } else {
                        theme::text().opacity(0.08)
                    })
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if manual {
                        theme::text()
                    } else {
                        theme::text().opacity(0.54)
                    })
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::text().opacity(0.16)))
                    .id("lyric-recenter")
                    .on_click(cx.listener(|this, _, _window, cx| this.recenter(cx)))
                    .child(Icon::new(IconName::LocateFixed).size(px(12.)))
                    .child(if manual {
                        "回到当前"
                    } else {
                        "自动跟随"
                    }),
            )
            .into_any_element()
    }

    /// 渲染用的中心行。
    ///
    /// 动画在跑的时候用插值位置；动画停摆（任务没起来或被挂起）时直接用目标位置，
    /// 保证「滚动一定生效」，最差只是少了平滑，不会出现滚不动的假死。
    fn center(&self) -> f32 {
        if self.scroll.animating {
            let stale = self
                .scroll
                .last_frame
                .map(|at| at.elapsed() > ANIMATION_STALE)
                .unwrap_or(true);
            if !stale {
                return self.scroll.position;
            }
        }
        self.scroll.target
    }

    /// 当前布局：起始行、结束行与内容区顶部相对居中位置的像素偏移。
    fn layout(&self, window_height: f32, total: usize) -> LineLayout {
        let row = self.metrics().row;
        layout(self.center(), row, visible_rows(window_height, row), total)
    }

    fn line_block(
        &self,
        window: &Window,
        data: &LyricData,
        index: usize,
        current: usize,
        metrics: &Metrics,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = index == current;
        let focus = focus_opacity(index, Some(current));
        let progress = if active {
            line_progress_at(data, index, self.position)
        } else {
            0.
        };
        let relative_ms = if active {
            line_relative_ms(data, index, self.position)
        } else {
            0
        };
        let timings = if active {
            char_timings(&data.cursor.lyric().lines[index])
        } else {
            None
        };
        let offset_ms = data.cursor.offset_ms();
        let seek_ms = (data.cursor.lyric().lines[index].time_ms as i64 - offset_ms).max(0) as u64;
        let mut block = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.))
            .w_full()
            .min_w_0()
            .h(px(metrics.row))
            .overflow_hidden()
            .rounded(px(8.))
            .px(px(8.))
            .cursor_pointer()
            .hover(|style| style.bg(theme::text().opacity(0.06)))
            .id(format!("lyric-line-{index}"))
            .on_click(cx.listener(move |this, _, window, cx| {
                let on_seek = this.on_seek.clone();
                on_seek(Duration::from_millis(seek_ms), window, cx);
                this.recenter(cx);
            }));
        if self.show_time {
            block = block.child(
                div()
                    .w(px(48.))
                    .flex_none()
                    .text_size(px(10.))
                    .text_color(theme::text().opacity(0.44))
                    .child(data.times[index].clone()),
            );
        }
        let mut text_column = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(2.));
        let text_size = if active { metrics.active } else { metrics.base };
        let line_height = if active {
            metrics.active * 1.08
        } else {
            metrics.base * 1.3
        };
        let weight = if active {
            FontWeight::BOLD
        } else {
            FontWeight::SEMIBOLD
        };
        let text = if active {
            let total = data.lines[index].chars().count();
            styled_lyric_text(
                window,
                &data.lines[index],
                weight,
                |char_index| match &timings {
                    Some(timings) => timed_char_alpha(timings, relative_ms, char_index),
                    None => char_fill_alpha(char_index, total, progress),
                },
            )
        } else {
            div()
                .text_color(theme::text().opacity(focus))
                .child(data.lines[index].clone())
                .into_any_element()
        };
        text_column = text_column.child(
            div()
                .min_h(px(metrics.main))
                .flex()
                .items_center()
                .text_size(px(text_size))
                .line_height(px(line_height))
                .font_weight(weight)
                .child(text),
        );
        if let Some(translated) = data.translated.get(index).and_then(Clone::clone) {
            let alpha = if active {
                0.45 + 0.45 * progress
            } else {
                focus * 0.88
            };
            text_column = text_column.child(
                div()
                    .h(px(metrics.translated))
                    .flex()
                    .items_center()
                    .text_size(px(if active { 15. } else { 13. }))
                    .text_color(theme::text().opacity(alpha))
                    .child(translated),
            );
        }
        if let Some(romanized) = data.romanized.get(index).and_then(Clone::clone) {
            let alpha = if active {
                0.35 + 0.33 * progress
            } else {
                focus * 0.74
            };
            text_column = text_column.child(
                div()
                    .h(px(metrics.romanized))
                    .flex()
                    .items_center()
                    .text_size(px(if active { 14. } else { 12. }))
                    .text_color(theme::text().opacity(alpha))
                    .child(romanized),
            );
        }
        block.child(text_column).into_any_element()
    }

    fn viewport(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let data = self.data.clone();
        let metrics = self.metrics();
        let background = self.background;
        let window_height = window.bounds().size.height.as_f32();
        div()
            .flex_1()
            .min_h_0()
            .mt(px(12.))
            .when(background, |panel| {
                panel
                    .rounded(px(theme::R_MD))
                    .bg(theme::text().opacity(0.035))
                    .px(px(16.))
                    .py(px(16.))
            })
            .overflow_hidden()
            // 视口自己既是 flex 容器又是裁剪边界：`justify_center` 让内容居中，
            // 溢出部分直接被裁掉，所以不需要测量高度。
            .flex()
            .flex_col()
            .justify_center()
            .id("now-lyrics")
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
                let row = this.metrics().row;
                let Some(total) = this.data.as_ref().map(|data| data.len()) else {
                    return;
                };
                if total == 0 {
                    return;
                }
                // 连续滚动时以已锁定的目标为基准累加；第一次滚动从当前目标接管。
                let base = this.scroll.manual.unwrap_or(this.scroll.target);
                let next = scrolled_center(base, event.delta, row, total);
                if (next - base).abs() < f32::EPSILON {
                    return;
                }
                this.scroll.manual = Some(next);
                this.scroll.target = next;
                this.kick_animation(cx);
                cx.notify();
            }))
            .child(match data {
                Some(data) if !data.is_empty() => {
                    let current = self
                        .current_line_index()
                        .unwrap_or(0)
                        .min(data.len().saturating_sub(1));
                    let layout = self.layout(window_height, data.len());
                    let lines = (layout.start..layout.end)
                        .map(|index| self.line_block(window, &data, index, current, &metrics, cx))
                        .collect::<Vec<_>>();
                    div()
                        .relative()
                        .top(px(layout.top))
                        .w_full()
                        .flex()
                        .flex_col()
                        .children(lines)
                        .into_any_element()
                }
                _ => div().into_any_element(),
            })
            .into_any_element()
    }
}

impl Render for LyricPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_scroll(cx);
        let Some(data) = self.data.clone() else {
            let body = self
                .error
                .clone()
                .unwrap_or_else(|| "歌词会在取流成功后自动加载。".into());
            return lyric_empty("暂无歌词", &body);
        };
        if data.is_empty() {
            return lyric_empty("暂无歌词", "平台没有返回可用的歌词时间轴。");
        }
        let total = data.len();
        let current = data
            .cursor
            .line_index_at(self.position)
            .unwrap_or(0)
            .min(total.saturating_sub(1));
        div()
            .flex_1()
            .min_h_0()
            .mt(px(6.))
            .flex()
            .flex_col()
            .child(self.toolbar(current, total, cx))
            .child(self.viewport(window, cx))
            .into_any_element()
    }
}

/// 一次歌词布局的结果。
#[derive(Clone, Copy, Debug, PartialEq)]
struct LineLayout {
    /// 第一条渲染的行（含）。
    start: usize,
    /// 最后一条渲染的行（不含）。
    end: usize,
    /// 内容区顶部相对视口顶部的像素偏移；负数表示整体上移。
    top: f32,
}

/// 要渲染的行数：按窗口高度估算，宁多勿少。
///
/// 多余的行会被视口裁掉，只多花几个元素的布局开销；估少了就会在视口上下
/// 露出空白。因此这里用整个窗口高度（一定不小于歌词区高度）做上界，
/// 并强制成奇数——奇数行居中时，中间那一行正好是当前行。
fn visible_rows(window_height: f32, row: f32) -> usize {
    let rows = (window_height / row.max(1.)).ceil() as usize + VIEW_BUFFER_LINES * 2;
    rows.max(3) | 1
}

/// 按窗口高度算出要渲染的行与内容偏移。
///
/// `center` 是浮点中心行（跟随播放位置或手动滚动），`row` 是固定行高，
/// `visible` 是渲染行数（奇数）。内容由视口用 `justify_center` 居中，所以这里
/// 只需要给出相对居中位置的偏移：整数部分让当前行落在正中，小数部分换算成
/// 亚像素 `top`，相邻两帧之间就是连续平移。
///
/// 开头和结尾把窗口夹到歌词范围内，避免首尾出现空行。
fn layout(center: f32, row: f32, visible: usize, len: usize) -> LineLayout {
    if len == 0 || row <= 0. {
        return LineLayout {
            start: 0,
            end: 0,
            top: 0.,
        };
    }
    let visible = visible.max(3) | 1;
    // 奇数行居中时，中心行索引 = start + visible / 2（整数除）。
    let half = (visible / 2) as f32;
    let max_start = len.saturating_sub(visible) as f32;
    let clamped = (center - half).clamp(0., max_start.max(0.));
    let start = clamped.floor() as usize;
    let frac = clamped - start as f32;
    LineLayout {
        start,
        end: (start + visible).min(len),
        // 内容整体上移 frac 行，当前行的连续位置就落在视口正中。
        top: -frac * row,
    }
}

/// 把滚动事件换算成行数增量。
///
/// GPUI 的 `delta.y` 为正表示视口向上（内容向下走）。像素级增量（触控板、
/// 高精度滚轮）按行高换算并保留小数：早先按 32px 取整会把小幅滚动整段丢掉，
/// 触控板滚动因此一顿一顿；行级增量（普通滚轮）本身就已经是行，保持不变。
///
/// 这里只负责换算；方向映射由 [`scrolled_center`] 统一处理。
fn scroll_lines(delta: ScrollDelta, row_height: f32) -> f32 {
    match delta {
        ScrollDelta::Pixels(delta) => delta.y.as_f32() / row_height.max(1.),
        ScrollDelta::Lines(delta) => delta.y,
    }
}

/// 把滚轮增量应用到歌词中心行。
///
/// GPUI 的 `delta.y` 为正表示内容向下走，也就是查看更早的歌词，因此中心行
/// 要减去增量；负增量查看更晚的歌词。结果限制在 `[0, 最后一行]`。
fn scrolled_center(center: f32, delta: ScrollDelta, row_height: f32, total: usize) -> f32 {
    let max_center = total.saturating_sub(1) as f32;
    (center - scroll_lines(delta, row_height)).clamp(0., max_center)
}

/// 某一行的目标亮度：当前行最亮，距离越远越淡。
fn focus_opacity(index: usize, focus: Option<usize>) -> f32 {
    let Some(focus) = focus else {
        return 0.44;
    };
    match index.abs_diff(focus) {
        0 => 1.0,
        1 => 0.68,
        2 => 0.55,
        _ => 0.44,
    }
}

/// 当前行尚未唱到的字保持的亮度；随进度逐个字提升到 1.0。
const UNSUNG_LYRIC_ALPHA: f32 = 0.5;

fn char_fill_alpha(index: usize, total: usize, progress: f32) -> f32 {
    if total == 0 {
        return 1.0;
    }
    let filled = progress.clamp(0., 1.) * total as f32;
    let mix = (filled - index as f32).clamp(0., 1.);
    UNSUNG_LYRIC_ALPHA + (1.0 - UNSUNG_LYRIC_ALPHA) * mix
}

/// 当前行已经播放的相对毫秒数（含歌词偏移）。
fn line_relative_ms(data: &LyricData, index: usize, position: Duration) -> u32 {
    let Some(line) = data.cursor.lyric().lines.get(index) else {
        return 0;
    };
    let effective = position.as_millis() as i64 + data.cursor.offset_ms();
    (effective - line.time_ms as i64).max(0) as u32
}

/// 把逐字片段映射为整行每个字符的起止时间。
///
/// 行文本可能被 trim 或含有不属于逐字片段的空格，因此按「跳过空白后逐字匹配」
/// 对齐；空格沿用前一个字的结束时间，不会出现一截突然不亮。
fn char_timings(line: &LyricLine) -> Option<Vec<(u32, u32)>> {
    if line.syllables.is_empty() {
        return None;
    }
    let mut timed = Vec::new();
    for syllable in &line.syllables {
        let chars = syllable.text.chars().collect::<Vec<_>>();
        let count = chars.len().max(1) as u64;
        for (index, ch) in chars.into_iter().enumerate() {
            let start = syllable.offset_ms + syllable.duration_ms as u64 * index as u64 / count;
            let end = syllable.offset_ms + syllable.duration_ms as u64 * (index as u64 + 1) / count;
            timed.push((ch, start as u32, end as u32));
        }
    }

    let mut timings = Vec::with_capacity(line.text.chars().count());
    let mut cursor = 0;
    for ch in line.text.chars() {
        if ch.is_whitespace() {
            let end = timings
                .last()
                .map(|(_, end)| *end)
                .unwrap_or_else(|| timed.first().map(|(_, start, _)| *start).unwrap_or(0));
            timings.push((end, end));
            continue;
        }
        while cursor < timed.len() && timed[cursor].0 != ch {
            cursor += 1;
        }
        if let Some((_, start, end)) = timed.get(cursor) {
            timings.push((*start, *end));
            cursor += 1;
        } else {
            let end = timings.last().map(|(_, end)| *end).unwrap_or(0);
            timings.push((end, end));
        }
    }
    Some(timings)
}

fn timed_char_alpha(timings: &[(u32, u32)], relative_ms: u32, index: usize) -> f32 {
    let Some(&(start, end)) = timings.get(index) else {
        return UNSUNG_LYRIC_ALPHA;
    };
    if relative_ms >= end {
        1.0
    } else if relative_ms <= start || end <= start {
        UNSUNG_LYRIC_ALPHA
    } else {
        let mix = (relative_ms - start) as f32 / (end - start) as f32;
        UNSUNG_LYRIC_ALPHA + (1.0 - UNSUNG_LYRIC_ALPHA) * mix
    }
}

/// 当前行进度；没有下一行也没有时长的最后一行直接视为唱完。
fn line_progress_at(data: &LyricData, index: usize, position: Duration) -> f32 {
    let lyric = data.cursor.lyric();
    let Some(line) = lyric.lines.get(index) else {
        return 1.0;
    };
    let has_span = lyric
        .lines
        .get(index + 1)
        .is_some_and(|next| next.time_ms > line.time_ms)
        || line.duration_ms.is_some_and(|duration| duration > 0);
    if has_span {
        data.cursor.line_progress(position)
    } else {
        1.0
    }
}

/// 用带颜色 run 的 `StyledText` 渲染当前行，让同一行里的字逐个变亮。
fn styled_lyric_text(
    window: &Window,
    text: &SharedString,
    weight: FontWeight,
    alpha_for: impl Fn(usize) -> f32,
) -> AnyElement {
    let base = window.text_style().to_run(text.len());
    let mut runs = Vec::with_capacity(text.chars().count());
    for (index, ch) in text.chars().enumerate() {
        let mut run = base.clone();
        run.len = ch.len_utf8();
        run.font.weight = weight;
        run.color = theme::text().opacity(alpha_for(index));
        runs.push(run);
    }
    StyledText::new(text.clone())
        .with_runs(runs)
        .into_any_element()
}

/// 帧率无关的指数平滑：位置按时间常数 `SMOOTH_TAU` 逼近目标。
fn next_position(position: f32, target: f32, elapsed: f32) -> f32 {
    if elapsed <= 0. {
        return position;
    }
    let alpha = 1. - (-elapsed / SMOOTH_TAU).exp();
    position + (target - position) * alpha
}

fn lyric_chip(
    label: &'static str,
    active: bool,
    id: &'static str,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .h(px(26.))
        .px(px(9.))
        .rounded_full()
        .bg(if active {
            theme::text().opacity(0.18)
        } else {
            theme::text().opacity(0.07)
        })
        .text_size(px(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if active {
            theme::text()
        } else {
            theme::text().opacity(0.48)
        })
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(|style| style.bg(theme::text().opacity(0.16)))
        .id(id)
        .on_click(handler)
        .child(label)
        .into_any_element()
}

fn lyric_icon_button(
    icon: IconName,
    id: &'static str,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .size(px(26.))
        .rounded_full()
        .bg(theme::text().opacity(0.07))
        .flex()
        .items_center()
        .justify_center()
        .text_color(theme::text().opacity(0.62))
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(theme::text().opacity(0.16))
                .text_color(theme::text())
        })
        .id(id)
        .on_click(handler)
        .child(Icon::new(icon).size(px(12.)))
        .into_any_element()
}

fn lyric_plain_text(lyric: &music_core::Lyric, offset_ms: i64) -> String {
    let mut out = String::new();
    for (index, line) in lyric.lines.iter().enumerate() {
        if !out.is_empty() {
            out.push('\n');
        }
        let effective = (line.time_ms as i64 - offset_ms).max(0) as u64;
        out.push_str(&format!(
            "[{}] {}",
            crate::model::format_lyric_time(effective),
            line.text.trim()
        ));
        if let Some(translated) = lyric
            .translated
            .get(index)
            .filter(|line| !line.text.trim().is_empty())
        {
            out.push('\n');
            out.push_str(&format!("[翻译] {}", translated.text.trim()));
        }
        if let Some(romanized) = lyric
            .romanized
            .get(index)
            .filter(|line| !line.text.trim().is_empty())
        {
            out.push('\n');
            out.push_str(&format!("[罗马音] {}", romanized.text.trim()));
        }
    }
    out
}

fn lyric_empty(title: &'static str, body: &str) -> AnyElement {
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(10.))
        .child(
            div()
                .text_size(px(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text().opacity(0.72))
                .child(title),
        )
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(theme::text().opacity(0.5))
                .child(body.to_string()),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        Bounds, InputEvent as _, MouseMoveEvent, Point, Size, WindowBounds, WindowOptions, point,
        px,
    };
    use music_core::{Lyric, LyricKind, LyricLine, Syllable};

    fn test_lyric(lines: usize) -> Lyric {
        Lyric {
            kind: LyricKind::Line,
            lines: (0..lines)
                .map(|index| LyricLine {
                    time_ms: index as u64 * 4_000,
                    duration_ms: Some(4_000),
                    text: format!("第 {index} 行歌词"),
                    syllables: Vec::new(),
                })
                .collect(),
            translated: Vec::new(),
            romanized: Vec::new(),
        }
    }

    #[test]
    fn pixels_scroll_keeps_small_deltas() {
        // 触控板一次只给几像素，按行高换算后必须保留小数，不能被取整吞掉。
        let row = 60.;
        assert_eq!(
            scroll_lines(ScrollDelta::Pixels(point(px(0.), px(6.))), row),
            0.1
        );
        assert_eq!(
            scroll_lines(ScrollDelta::Pixels(point(px(0.), px(-6.))), row),
            -0.1
        );
        assert_eq!(
            scroll_lines(ScrollDelta::Pixels(point(px(0.), px(60.))), row),
            1.
        );
    }

    #[test]
    fn lines_scroll_uses_row_units() {
        assert_eq!(scroll_lines(ScrollDelta::Lines(point(0., 3.)), 60.), 3.);
        assert_eq!(scroll_lines(ScrollDelta::Lines(point(0., -1.)), 60.), -1.);
    }

    #[test]
    fn positive_delta_scrolls_toward_earlier_lines() {
        // delta.y 为正 = 内容向下走 = 看更早的歌词，中心行必须减小。
        let center = 20.;
        let earlier = scrolled_center(center, ScrollDelta::Lines(point(0., 3.)), 60., 100);
        let later = scrolled_center(center, ScrollDelta::Lines(point(0., -3.)), 60., 100);
        assert_eq!(earlier, 17.);
        assert_eq!(later, 23.);
    }

    #[test]
    fn scroll_center_clamps_to_lyric_range() {
        assert_eq!(
            scrolled_center(1., ScrollDelta::Lines(point(0., 5.)), 60., 100),
            0.
        );
        assert_eq!(
            scrolled_center(98., ScrollDelta::Lines(point(0., -5.)), 60., 100),
            99.
        );
    }

    #[test]
    fn focus_gradient_peaks_at_current_line() {
        assert_eq!(focus_opacity(5, Some(5)), 1.0);
        assert!(focus_opacity(4, Some(5)) > focus_opacity(3, Some(5)));
        assert!(focus_opacity(3, Some(5)) > focus_opacity(0, Some(5)));
        assert_eq!(focus_opacity(5, None), 0.44);
    }

    #[test]
    fn character_fill_advances_one_character_at_a_time() {
        let total = 4;
        assert_eq!(char_fill_alpha(0, total, 0.), 0.5);
        assert_eq!(char_fill_alpha(3, total, 0.), 0.5);
        assert_eq!(char_fill_alpha(1, total, 0.5), 1.0);
        assert_eq!(char_fill_alpha(2, total, 0.5), 0.5);
        assert!(char_fill_alpha(2, total, 0.75) > char_fill_alpha(3, total, 0.75));
        assert_eq!(char_fill_alpha(3, total, 1.), 1.0);
    }

    #[test]
    fn line_progress_uses_line_span_and_handles_missing_duration() {
        let data = LyricData::new(test_lyric(120));
        assert_eq!(
            line_progress_at(&data, 5, Duration::from_millis(20_000)),
            0.
        );
        assert!((line_progress_at(&data, 5, Duration::from_millis(22_000)) - 0.5).abs() < 1e-6);

        let mut last = test_lyric(1);
        last.lines[0].duration_ms = None;
        let data = LyricData::new(last);
        assert_eq!(line_progress_at(&data, 0, Duration::from_secs(99)), 1.0);
    }

    #[test]
    fn syllable_timings_map_to_each_character() {
        let line = LyricLine {
            time_ms: 0,
            duration_ms: Some(2_000),
            text: "你好 世界".into(),
            syllables: vec![
                Syllable {
                    offset_ms: 0,
                    duration_ms: 500,
                    text: "你".into(),
                },
                Syllable {
                    offset_ms: 500,
                    duration_ms: 500,
                    text: "好".into(),
                },
                Syllable {
                    offset_ms: 1_200,
                    duration_ms: 400,
                    text: "世".into(),
                },
                Syllable {
                    offset_ms: 1_600,
                    duration_ms: 400,
                    text: "界".into(),
                },
            ],
        };
        let timings = char_timings(&line).expect("逐字时间轴");
        assert_eq!(
            timings,
            vec![
                (0, 500),
                (500, 1_000),
                (1_000, 1_000),
                (1_200, 1_600),
                (1_600, 2_000)
            ]
        );
        assert_eq!(timed_char_alpha(&timings, 0, 0), 0.5);
        assert_eq!(timed_char_alpha(&timings, 750, 1), 0.75);
        assert_eq!(timed_char_alpha(&timings, 1_100, 1), 1.0);
    }

    #[test]
    fn next_position_converges_without_overshoot() {
        let mut position = 0.;
        let target = 10.;
        for _ in 0..240 {
            let next = next_position(position, target, 1. / 60.);
            assert!(next >= position && next <= target);
            position = next;
        }
        assert!((target - position).abs() < 0.01);
    }

    #[test]
    fn visible_rows_is_odd_and_covers_window() {
        // 渲染行数必须能盖住窗口高度（否则视口上下会露白），且为奇数
        //（奇数行居中时中间那一行正好是当前行）。
        for window_height in [400., 700., 820., 1400.] {
            let rows = visible_rows(window_height, 73.);
            assert_eq!(rows % 2, 1, "窗口 {window_height} 得到偶数行 {rows}");
            assert!(
                rows as f32 * 73. >= window_height,
                "窗口 {window_height} 只渲染了 {rows} 行，盖不住高度"
            );
        }
    }

    #[test]
    fn layout_keeps_current_line_centered() {
        let row = 60.;
        // 17 行视口（half = 8）：整数中心时当前行落在正中，不需要额外偏移。
        let centered = layout(10., row, 17, 100);
        assert_eq!(centered.start, 2);
        assert_eq!(centered.end, 19);
        assert_eq!(centered.top, 0.);

        // 中心落在半行时，偏移交给 top，范围 (−row, 0]。
        let half = layout(10.5, row, 17, 100);
        assert_eq!(half.start, 2);
        assert!((half.top + 0.5 * row).abs() < 1e-3);
        assert!(half.top.abs() < row);
    }

    #[test]
    fn layout_pins_first_and_last_line() {
        let row = 60.;
        let visible = 17;

        // 开头：窗口贴在第 0 行，不提前留白。
        let top = layout(0., row, visible, 100);
        assert_eq!(top.start, 0);
        assert_eq!(top.end, visible);
        assert_eq!(top.top, 0.);

        // 结尾：窗口停在最后一行，不再往下滚出空白。
        let bottom = layout(999., row, visible, 100);
        assert_eq!(bottom.start, 100 - visible);
        assert_eq!(bottom.end, 100);
        assert_eq!(bottom.top, 0.);
    }

    #[test]
    fn layout_handles_short_lyrics_and_empty() {
        // 空歌词：什么都不渲染。
        assert_eq!(
            layout(0., 60., 17, 0),
            LineLayout {
                start: 0,
                end: 0,
                top: 0.
            }
        );

        // 歌词比窗口还少：全部渲染，首尾都贴住。
        let short = layout(2., 60., 17, 4);
        assert_eq!((short.start, short.end), (0, 4));
        assert_eq!(short.top, 0.);
    }

    #[test]
    fn layout_scroll_is_continuous() {
        // 相邻两帧之间内容位置必须连续，不能出现整行跳变。
        let row = 60.;
        let mut previous: Option<f32> = None;
        for step in 0..200 {
            let center = 20. + step as f32 * 0.05;
            let layout = layout(center, row, 17, 200);
            // 行坐标 0 相对内容的位移；它随 center 连续移动说明内容是平滑平移的。
            let absolute = layout.top - layout.start as f32 * row;
            if let Some(previous) = previous {
                assert!((absolute - previous).abs() < 0.05 * row + 0.01);
            }
            previous = Some(absolute);
        }
    }

    fn open_lyric_panel(
        cx: &mut gpui_kit::TestAppContext,
    ) -> (gpui_kit::AnyWindowHandle, gpui_kit::Entity<LyricPanel>) {
        let data = Arc::new(LyricData::new(test_lyric(120)));
        cx.update(|cx| {
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Point::default(),
                        size: Size {
                            width: px(760.),
                            height: px(820.),
                        },
                    })),
                    ..Default::default()
                },
                cx,
                |_window, cx| {
                    cx.new(|_| {
                        let on_seek = Arc::new(|_: Duration, _: &mut Window, _: &mut App| {})
                            as Arc<dyn Fn(Duration, &mut Window, &mut App) + 'static>;
                        let on_notice = Arc::new(|_: String, _: &mut Window, _: &mut App| {})
                            as Arc<dyn Fn(String, &mut Window, &mut App) + 'static>;
                        let mut panel = LyricPanel::new(on_seek, on_notice);
                        panel.set_lyric(Some(data.clone()), None);
                        panel.set_position(Duration::from_millis(20_000));
                        panel
                    })
                },
            )
            .expect("打开歌词测试窗口")
        })
    }

    fn scroll_lyrics(
        cx: &mut gpui_kit::TestAppContext,
        window: gpui_kit::AnyWindowHandle,
        delta: ScrollDelta,
    ) {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let position = point(px(380.), px(500.));
            window.dispatch_event(
                MouseMoveEvent {
                    position,
                    modifiers: Default::default(),
                    pressed_button: None,
                }
                .to_platform_input(),
                cx,
            );
            window.dispatch_event(
                ScrollEvent {
                    position,
                    delta,
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
        })
        .expect("更新歌词测试窗口");
    }

    #[gpui_kit::test]
    fn wheel_scroll_changes_manual_lyric_position(cx: &mut gpui_kit::TestAppContext) {
        let (window, panel) = open_lyric_panel(cx);
        scroll_lyrics(cx, window, ScrollDelta::Lines(point(0., 4.)));

        let manual = cx.update(|cx| panel.read(cx).scroll.manual);
        assert!(
            matches!(manual, Some(center) if (center - 1.).abs() < 1e-6),
            "滚轮向上应把中心行从 5 移到 1，实际为 {manual:?}"
        );
    }

    #[gpui_kit::test]
    fn per_character_highlight_renders_mid_line(cx: &mut gpui_kit::TestAppContext) {
        let (window, panel) = open_lyric_panel(cx);
        cx.update(|cx| {
            panel.update(cx, |panel, cx| {
                panel.set_position(Duration::from_millis(22_000));
                cx.notify();
            });
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
        })
        .expect("逐字歌词渲染");
    }

    #[gpui_kit::test]
    fn manual_scroll_freezes_until_recentered(cx: &mut gpui_kit::TestAppContext) {
        let (window, panel) = open_lyric_panel(cx);
        scroll_lyrics(cx, window, ScrollDelta::Lines(point(0., 4.)));

        // 播放继续前进时，手动浏览位置不能被当前行拖走。
        cx.update(|cx| {
            panel.update(cx, |panel, cx| {
                panel.set_position(Duration::from_millis(60_000));
                panel.sync_scroll(cx);
            });
        });
        let frozen = cx.update(|cx| panel.read(cx).scroll.target);
        assert!((frozen - 1.).abs() < 1e-6, "手动位置被播放进度拖走了");

        // 回到当前行后重新跟随播放位置（60s 对应第 15 行）。
        cx.update(|cx| {
            panel.update(cx, |panel, cx| panel.recenter(cx));
        });
        let followed = cx.update(|cx| panel.read(cx).scroll.target);
        assert!((followed - 15.).abs() < 1e-6, "回到当前后应跟随第 15 行");
    }
}
