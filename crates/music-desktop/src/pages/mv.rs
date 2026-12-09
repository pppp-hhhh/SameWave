//! MV 详情与清晰度直链。
//!
//! 桌面端没有内嵌视频播放器，因此这里展示真实详情、签名直链和系统播放入口，
//! 不伪造“站内播放成功”。

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, FontWeight, IntoElement, ParentElement, Styled, div, px,
};
use music_core::{MvDetail, MvItem};

use crate::app::DesktopApp;
use crate::components::{error_banner, format_count, format_duration, loading_block};
use crate::model::LoadStatus;
use crate::pages::{back_button, page_scroll};
use crate::theme;

impl DesktopApp {
    pub fn page_mv(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let view = self.state.mv_view.item.clone();
        let detail = self.state.mv_view.detail.clone();
        let play_url = self.state.mv_view.play_url.clone();
        let quality = self.state.mv_view.quality;
        let status = self.state.mv_view.status;
        let url_status = self.state.mv_view.url_status;
        let error = self.state.mv_view.error.clone();

        let Some(item) = view else {
            return div()
                .size_full()
                .p(px(32.))
                .child(crate::components::empty_state(
                    IconName::Video,
                    "还没有打开 MV",
                    "从搜索页切换到 MV 分类，选择一条真实结果。",
                ))
                .into_any_element();
        };

        let cover = detail.as_ref().map_or(&item, |detail| &detail.mv);
        let title = cover.title.clone();
        let artists = if cover.artists.is_empty() {
            "未知歌手".to_string()
        } else {
            cover
                .artists
                .iter()
                .map(|artist| artist.name.clone())
                .collect::<Vec<_>>()
                .join(" / ")
        };
        let cover_seed = format!("mv-{}", cover.mv_id);
        let qualities = detail
            .as_ref()
            .map(|detail| detail.qualities.clone())
            .unwrap_or_default();

        let mut page = page_scroll("page-mv").pt(px(40.));
        page = page.child(div().mb(px(14.)).child(back_button(cx)));
        page = page.child(
            div()
                .w_full()
                .flex()
                .items_start()
                .gap(px(30.))
                .child(
                    div()
                        .w(px(380.))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(
                            div()
                                .w_full()
                                .aspect_ratio(16. / 9.)
                                .rounded(px(theme::R_CARD))
                                .overflow_hidden()
                                .relative()
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .child(crate::components::cover::cover_rect(
                                    cover.cover_url.as_deref(),
                                    &cover_seed,
                                    &cover.title,
                                    380.,
                                    214.,
                                ))
                                .child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .bg(theme::text().opacity(0.12))
                                        .flex()
                                        .flex_col()
                                        .items_center()
                                        .justify_center()
                                        .gap(px(10.))
                                        .text_color(theme::text())
                                        .child(
                                            div()
                                                .size(px(58.))
                                                .rounded_full()
                                                .bg(theme::text().opacity(0.92))
                                                .text_color(theme::bg())
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(Icon::new(IconName::Play).size(px(24.))),
                                        )
                                        .child(
                                            div()
                                                .rounded_full()
                                                .bg(theme::bg().opacity(0.72))
                                                .px(px(10.))
                                                .py(px(4.))
                                                .text_size(px(11.))
                                                .child("MV 直链由系统播放器打开"),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .rounded(px(theme::R_MD))
                                .bg(theme::surface())
                                .p(px(14.))
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::text_2())
                                        .child("可用清晰度"),
                                )
                                .child(div().flex().flex_wrap().gap(px(7.)).children((0..=3).map(
                                    |index| {
                                        let value = [240_u32, 480, 720, 1080][index];
                                        let supported = qualities.is_empty()
                                            || qualities.iter().any(|quality| quality.br == value);
                                        let active = quality == value;
                                        div()
                                            .h(px(30.))
                                            .px(px(12.))
                                            .rounded_full()
                                            .bg(if active {
                                                theme::text()
                                            } else {
                                                theme::surface_2()
                                            })
                                            .text_color(if active {
                                                theme::bg()
                                            } else if supported {
                                                theme::text_2()
                                            } else {
                                                theme::text_3().opacity(0.45)
                                            })
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .hover(move |style| {
                                                if active {
                                                    style.opacity(0.9)
                                                } else {
                                                    style
                                                        .bg(theme::surface_3())
                                                        .text_color(theme::text())
                                                }
                                            })
                                            .id(format!("mv-quality-{value}"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.load_mv_quality(value, cx);
                                            }))
                                            .child(format!("{value}p"))
                                    },
                                )))
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .line_height(px(17.))
                                        .text_color(theme::text_3())
                                        .child(if qualities.is_empty() {
                                            "平台详情未列出清晰度；点击档位会真实请求直链。"
                                                .to_string()
                                        } else {
                                            format!("平台返回 {} 个清晰度档位", qualities.len())
                                        }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme::text_3())
                                .child(format!("MV · {}", item.source.display_name())),
                        )
                        .child(
                            div()
                                .text_size(px(36.))
                                .line_height(px(42.))
                                .font_weight(FontWeight::BOLD)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(theme::text_2())
                                .child(artists),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(14.))
                                .text_size(px(12.))
                                .text_color(theme::text_3())
                                .child(format_duration(item.duration_secs))
                                .when_some(
                                    detail.as_ref().and_then(|d| d.play_count),
                                    |row, count| {
                                        row.child(format!(
                                            "{} 次播放",
                                            format_count(count as usize)
                                        ))
                                    },
                                )
                                .when_some(
                                    detail.as_ref().and_then(|d| d.comment_count),
                                    |row, count| {
                                        row.child(format!(
                                            "{} 条评论",
                                            format_count(count as usize)
                                        ))
                                    },
                                )
                                .when_some(
                                    detail.as_ref().and_then(|d| d.publish_date.clone()),
                                    |row, date| row.child(date),
                                ),
                        )
                        .child(
                            div()
                                .mt(px(4.))
                                .text_size(px(13.))
                                .line_height(px(21.))
                                .text_color(theme::text_2())
                                .child(
                                    detail
                                        .as_ref()
                                        .and_then(|detail| detail.description.clone())
                                        .filter(|text| !text.trim().is_empty())
                                        .unwrap_or_else(|| "平台没有返回 MV 简介。".into()),
                                ),
                        )
                        .child(div().flex_1())
                        .child(mv_url_panel(
                            &item,
                            play_url.as_ref(),
                            quality,
                            url_status,
                            cx,
                        )),
                ),
        );

        if matches!(status, LoadStatus::Loading) && detail.is_none() {
            page = page.child(div().mt(px(20.)).child(loading_block("正在加载 MV 详情")));
        }
        if let Some(error) = error {
            page = page.child(div().mt(px(18.)).child(error_banner(error)));
        }
        if status == LoadStatus::Failed && detail.is_none() && self.state.mv_view.error.is_none() {
            page = page.child(div().mt(px(18.)).child(error_banner("MV 详情加载失败")));
        }
        page = page.child(
            div()
                .mt(px(20.))
                .text_size(px(11.))
                .line_height(px(18.))
                .text_color(theme::text_3())
                .child("若系统播放器报 403，回到本页切换清晰度重新获取直链。"),
        );
        page.into_any_element()
    }
}

fn mv_url_panel(
    item: &MvItem,
    play_url: Option<&music_core::MvPlayUrl>,
    quality: u32,
    status: LoadStatus,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    let url = play_url.map(|url| url.url.clone());
    let actual = play_url.map_or(quality, |url| url.br);
    let mut panel = div()
        .rounded(px(theme::R_MD))
        .bg(theme::surface())
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(Icon::new(IconName::Play).size(px(15.)))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(match status {
                            LoadStatus::Loading => format!("正在获取 {quality}p 直链"),
                            LoadStatus::Failed => "直链获取失败".into(),
                            _ => format!("{actual}p 直链"),
                        }),
                ),
        );
    if let Some(url) = url {
        panel = panel
            .child(
                div()
                    .rounded(px(theme::R_SM))
                    .bg(theme::surface_2())
                    .px(px(10.))
                    .py(px(8.))
                    .text_size(px(11.))
                    .text_color(theme::text_3())
                    .line_clamp(2)
                    .child(url.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .h(px(34.))
                            .px(px(14.))
                            .rounded_full()
                            .bg(theme::text())
                            .text_color(theme::bg())
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .cursor_pointer()
                            .hover(|style| style.opacity(0.9))
                            .id("mv-open-url")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(url) = this
                                    .state
                                    .mv_view
                                    .play_url
                                    .as_ref()
                                    .map(|url| url.url.clone())
                                {
                                    cx.open_url(&url);
                                }
                            }))
                            .child(Icon::new(IconName::ExternalLink).size(px(13.)))
                            .child("交给系统播放器"),
                    )
                    .child(
                        div()
                            .h(px(34.))
                            .px(px(14.))
                            .rounded_full()
                            .bg(theme::surface_2())
                            .text_color(theme::text_2())
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .hover(|style| style.bg(theme::surface_3()).text_color(theme::text()))
                            .id("mv-copy-url")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(url) = this
                                    .state
                                    .mv_view
                                    .play_url
                                    .as_ref()
                                    .map(|url| url.url.clone())
                                {
                                    cx.write_to_clipboard(ClipboardItem::new_string(url));
                                    this.state.notice = Some("已复制 MV 直链".into());
                                    cx.notify();
                                }
                            }))
                            .child("复制直链"),
                    ),
            );
    } else if status == LoadStatus::Loading {
        panel = panel.child(loading_block(format!("正在请求「{}」", item.title)));
    }
    panel.into_any_element()
}

fn _mv_detail_type(_: &MvDetail) {}
