//! 左侧窄图标栏。

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, px};

use crate::app::DesktopApp;
use crate::model::Page;
use crate::theme;

impl DesktopApp {
    pub fn render_rail(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let active = self.state.page;
        div()
            .w(px(theme::RAIL_WIDTH))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(46.))
            .pb(px(16.))
            .child(
                div()
                    .size(px(34.))
                    .mb(px(26.))
                    .flex_none()
                    .rounded(px(11.))
                    .bg(theme::text())
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .id("rail-logo")
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Home, cx)))
                    .child(
                        Icon::new(IconName::AudioLines)
                            .size(px(20.))
                            .text_color(theme::bg()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(nav_button(
                        IconName::House,
                        "首页",
                        active == Page::Home,
                        cx.listener(|this, _, _, cx| this.go(Page::Home, cx)),
                    ))
                    .child(nav_button(
                        IconName::Compass,
                        "发现",
                        active == Page::Discover,
                        cx.listener(|this, _, _, cx| this.go(Page::Discover, cx)),
                    ))
                    .child(nav_button(
                        IconName::Library,
                        "音乐库",
                        active == Page::Library,
                        cx.listener(|this, _, _, cx| this.go(Page::Library, cx)),
                    ))
                    .child(nav_button(
                        IconName::Search,
                        "搜索",
                        active == Page::Search,
                        cx.listener(|this, _, _, cx| this.go(Page::Search, cx)),
                    )),
            )
            .child(div().flex_1())
            .child(
                div()
                    .size(px(44.))
                    .rounded(px(14.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_color(if active == Page::Settings {
                        theme::text()
                    } else {
                        theme::text_2()
                    })
                    .bg(if active == Page::Settings {
                        theme::surface_2()
                    } else {
                        theme::bg()
                    })
                    .hover(|style| style.bg(theme::surface()).text_color(theme::text()))
                    .id("rail-settings")
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Settings, cx)))
                    .child(Icon::new(IconName::Settings).size(px(21.))),
            )
            .child(
                div()
                    .mt(px(10.))
                    .size(px(34.))
                    .rounded_full()
                    .bg(theme::cover_colors("account").0)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::text())
                    .cursor_pointer()
                    .hover(|style| style.opacity(0.88))
                    .id("rail-account")
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Login, cx)))
                    .child(self.avatar_initial()),
            )
            .into_any_element()
    }
}

fn nav_button(
    icon: IconName,
    label: &'static str,
    active: bool,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .size(px(44.))
        .flex_none()
        .rounded(px(theme::R_MD))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(if active {
            theme::surface_2()
        } else {
            theme::bg()
        })
        .text_color(if active {
            theme::text()
        } else {
            theme::text_2()
        })
        .hover(|style| style.bg(theme::surface()).text_color(theme::text()))
        .id(format!("rail-nav-{label}"))
        .on_click(handler)
        .aria_label(label)
        .child(Icon::new(icon).size(px(21.)))
        .into_any_element()
}
