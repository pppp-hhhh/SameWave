//! 发现：平台推荐与榜单入口。

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, px};
use music_core::{PlatformId, Playlist};

use crate::app::DesktopApp;
use crate::components::{empty_state, loading_block, pill};
use crate::model::{LoadStatus, Page};
use crate::pages::{greet, page_scroll, playlist_tile, section_header};
use crate::theme;

impl DesktopApp {
    pub fn page_discover(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let recommended = self.state.home_view.recommended.clone();
        let status = self.state.home_view.status;
        let local_count = self.local.len();

        let mut page = page_scroll("page-discover");
        page = page.child(greet("", "发现"));

        page = page.child(
            div()
                .w_full()
                .rounded(px(theme::R_CARD))
                .bg(theme::surface())
                .p(px(22.))
                .flex()
                .items_center()
                .gap(px(18.))
                .child(
                    div()
                        .size(px(72.))
                        .flex_none()
                        .rounded(px(18.))
                        .bg(theme::gradient(
                            150.,
                            theme::cover_colors("discover").0,
                            theme::cover_colors("discover").1,
                        ))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(Icon::new(IconName::Compass).size(px(28.))),
                )
                .child(
                    div().flex_1().min_w_0().child(
                        div()
                            .text_size(px(22.))
                            .font_weight(FontWeight::BOLD)
                            .child("三个平台一起逛"),
                    ),
                )
                .child(
                    pill()
                        .id("discover-search")
                        .on_click(cx.listener(|this, _, _, cx| this.go(Page::Search, cx)))
                        .child(Icon::new(IconName::Search).size(px(14.)))
                        .child("搜索"),
                )
                .child(
                    div()
                        .h(px(36.))
                        .px(px(16.))
                        .rounded_full()
                        .bg(theme::surface_2())
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .hover(|style| style.bg(theme::surface_3()))
                        .id("discover-queue")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_now_playing(crate::model::NowTab::Queue, cx);
                        }))
                        .child(Icon::new(IconName::ListMusic).size(px(14.)))
                        .child("队列"),
                ),
        );

        page = page.child(
            div()
                .mt(px(16.))
                .w_full()
                .grid()
                .grid_cols(3)
                .gap(px(16.))
                .child(discover_mini(
                    "网易云榜单",
                    "官方榜单与每日推荐",
                    IconName::Sparkles,
                    cx.listener(|this, _, _, cx| this.go(Page::Home, cx)),
                ))
                .child(discover_mini(
                    "酷狗推荐",
                    "公开接口的推荐歌单",
                    IconName::Radio,
                    cx.listener(|this, _, _, cx| this.refresh_home(cx)),
                ))
                .child(discover_mini(
                    "本地音乐",
                    &format!("已索引 {local_count} 首"),
                    IconName::Disc3,
                    cx.listener(|this, _, _, cx| this.go(Page::Local, cx)),
                )),
        );

        if matches!(status, LoadStatus::Loading) && recommended.is_empty() {
            page = page.child(
                div()
                    .mt(px(24.))
                    .child(loading_block("正在并发获取平台推荐")),
            );
        } else if recommended.is_empty() {
            page = page.child(div().mt(px(24.)).child(empty_state(
                IconName::Compass,
                "暂时没有发现内容",
                "登录平台或稍后刷新；也可以直接搜索歌曲开始播放。",
            )));
        } else {
            for platform in PlatformId::all() {
                let items: Vec<Playlist> = recommended
                    .iter()
                    .filter(|playlist| playlist.source == platform)
                    .cloned()
                    .collect();
                if items.is_empty() {
                    continue;
                }
                page = page.child(section_header(
                    format!("{} · 推荐", platform.display_name()),
                    div()
                        .text_size(px(13.))
                        .text_color(theme::text_3())
                        .child(format!("{} 个歌单", items.len())),
                ));
                page = page.child(
                    div().w_full().grid().grid_cols(6).gap(px(16.)).children(
                        items
                            .iter()
                            .take(12)
                            .map(|playlist| playlist_tile(playlist, 166., cx)),
                    ),
                );
            }
        }

        page.into_any_element()
    }
}

fn discover_mini(
    title: &str,
    subtitle: &str,
    icon: IconName,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .h(px(76.))
        .rounded(px(theme::R_LG))
        .bg(theme::surface())
        .px(px(16.))
        .flex()
        .items_center()
        .gap(px(12.))
        .cursor_pointer()
        .hover(|style| style.bg(theme::surface_2()))
        .id(format!("discover-mini-{title}"))
        .on_click(handler)
        .child(
            div()
                .size(px(42.))
                .flex_none()
                .rounded(px(11.))
                .bg(theme::surface_2())
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(icon).size(px(18.))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::text_3())
                        .text_ellipsis()
                        .child(subtitle.to_string()),
                ),
        )
        .into_any_element()
}
