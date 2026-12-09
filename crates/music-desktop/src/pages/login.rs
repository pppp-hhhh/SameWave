//! 平台账号登录。
//!
//! 网易云与酷狗走适配器真实的扫码流程；QQ 网页登录需要图片二维码，
//! 当前桌面端明确引导用户用 CLI 导入浏览器 Cookie，不伪造二维码。

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, Hsla, IntoElement, ParentElement, Styled, div, px,
};
use music_core::{PlatformId, PlatformStatus};
use music_service::session::PlatformSession;

use crate::app::DesktopApp;
use crate::components::{error_banner, loading_block};
use crate::model::{LoginView, Page};
use crate::pages::{greet, page_scroll};
use crate::theme;

impl DesktopApp {
    pub fn page_login(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let sessions = self.state.sessions.clone();
        let login = self.state.login_view.clone();
        let notice = self.state.notice.clone();

        let mut page = page_scroll("page-login");
        page = page.child(
            div()
                .w_full()
                .flex()
                .items_end()
                .justify_between()
                .child(greet("", "平台账号"))
                .child(
                    div().pb(px(22.)).flex().items_center().gap(px(8.)).child(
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
                            .id("login-refresh-all")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_sessions(cx);
                            }))
                            .child(Icon::new(IconName::RefreshCw).size(px(14.)))
                            .child("刷新登录态"),
                    ),
                ),
        );

        if let Some(notice) = notice {
            page = page.child(div().mb(px(16.)).child(error_banner(notice)));
        }
        if let Some(error) = login.error.clone() {
            page = page.child(div().mb(px(16.)).child(error_banner(error)));
        }
        if login.busy.is_none() && !login.status.is_empty() {
            page = page.child(
                div()
                    .mb(px(16.))
                    .text_size(px(13.))
                    .text_color(theme::text_2())
                    .child(login.status.clone()),
            );
        }

        page = page.child(
            div()
                .w_full()
                .grid()
                .grid_cols(3)
                .items_start()
                .gap(px(18.))
                .children(PlatformId::all().into_iter().map(|platform| {
                    account_card(platform, session_for(&sessions, platform), &login, cx)
                })),
        );

        page = page.child(
            div()
                .mt(px(18.))
                .w_full()
                .rounded(px(theme::R_MD))
                .bg(theme::surface())
                .px(px(18.))
                .py(px(14.))
                .flex()
                .items_center()
                .gap(px(9.))
                .child(
                    Icon::new(IconName::ShieldCheck)
                        .size(px(16.))
                        .text_color(theme::text_3()),
                )
                .child(
                    div()
                        .flex_1()
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .text_color(theme::text_2())
                        .child(
                            "凭据只存本地文件（Unix 权限 0600）· 不上传 · 不写日志 · 不做账号池；\
                             空播放 URL 一律报「需登录 / 无版权」，不绕过付费。",
                        ),
                )
                .child(
                    div()
                        .h(px(34.))
                        .px(px(14.))
                        .rounded_full()
                        .bg(theme::surface_2())
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .hover(|style| style.bg(theme::surface_3()))
                        .id("login-open-settings")
                        .on_click(cx.listener(|this, _, _, cx| this.go(Page::Settings, cx)))
                        .child("换源设置"),
                ),
        );

        page.into_any_element()
    }
}

fn account_card(
    platform: PlatformId,
    session: Option<&PlatformSession>,
    login: &LoginView,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    let status = session.and_then(|item| item.status.as_ref().ok());
    let busy = login.busy == Some(platform);
    let (state_label, state_color) = card_state(status, session, busy, login);

    let mut body = div().flex().flex_col().gap(px(14.));
    if busy {
        match login.qr_url.as_deref() {
            Some(url) => {
                body = body
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .justify_center()
                            .child(qr_element(url, 170.)),
                    )
                    .child(
                        div()
                            .text_center()
                            .text_size(px(13.))
                            .text_color(theme::text_2())
                            .child(if login.status.is_empty() {
                                "打开手机 App 扫码登录".to_string()
                            } else {
                                login.status.clone()
                            }),
                    )
                    .child(
                        div()
                            .text_center()
                            .text_size(px(12.))
                            .line_height(px(19.))
                            .text_color(theme::text_3())
                            .child("二维码由当前登录服务器实时生成，过期后重新点击即可。"),
                    );
            }
            None => {
                body = body
                    .child(loading_block(if login.status.is_empty() {
                        "正在连接登录服务器"
                    } else {
                        login.status.as_str()
                    }))
                    .child(
                        div()
                            .text_center()
                            .text_size(px(12.))
                            .text_color(theme::text_3())
                            .child("等待平台返回二维码…"),
                    );
            }
        }
    } else {
        match status {
            Some(PlatformStatus::LoggedIn { account, vip }) => {
                body = body
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .pt(px(6.))
                            .child(
                                div()
                                    .size(px(46.))
                                    .flex_none()
                                    .rounded_full()
                                    .bg(theme::cover_colors(&format!("account-{platform}")).0)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text())
                                    .child(avatar_initial(account)),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_ellipsis()
                                            .child(account.clone()),
                                    )
                                    .child(
                                        div()
                                            .mt(px(2.))
                                            .text_size(px(12.))
                                            .text_color(theme::text_3())
                                            .child(if *vip {
                                                "VIP · 可使用账号允许的高音质"
                                            } else {
                                                "已登录 · 按账号权限取流"
                                            }),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(19.))
                            .text_color(theme::text_3())
                            .child(platform_note(platform)),
                    );
            }
            _ => {
                body = body
                    .child(
                        div()
                            .w_full()
                            .h(px(170.))
                            .rounded(px(theme::R_MD))
                            .bg(theme::surface_2())
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(10.))
                            .child(
                                Icon::new(IconName::QrCode)
                                    .size(px(36.))
                                    .text_color(theme::text_3()),
                            )
                            .child(div().text_size(px(12.)).text_color(theme::text_3()).child(
                                if platform == PlatformId::QQ {
                                    "QQ 网页登录使用浏览器 Cookie"
                                } else {
                                    "点击下方按钮生成登录二维码"
                                },
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(19.))
                            .text_color(theme::text_3())
                            .child(platform_note(platform)),
                    );
            }
        }
    }

    let actions = if busy {
        div()
            .flex()
            .gap(px(8.))
            .child(stretch_button(
                format!("login-refresh-{platform}"),
                IconName::RefreshCw,
                "刷新登录态",
                cx.listener(|this, _, _, cx| this.refresh_sessions(cx)),
            ))
            .into_any_element()
    } else if status.is_some_and(PlatformStatus::is_logged_in) {
        div()
            .flex()
            .gap(px(8.))
            .child(stretch_button(
                format!("login-refresh-{platform}"),
                IconName::RefreshCw,
                "刷新登录态",
                cx.listener(|this, _, _, cx| this.refresh_sessions(cx)),
            ))
            .child(stretch_button(
                format!("login-logout-{platform}"),
                IconName::LogOut,
                "退出",
                cx.listener(move |this, _, _, cx| this.logout_platform(platform, cx)),
            ))
            .into_any_element()
    } else if platform == PlatformId::QQ {
        div()
            .flex()
            .gap(px(8.))
            .child(stretch_button(
                format!("login-refresh-{platform}"),
                IconName::RefreshCw,
                "刷新登录态",
                cx.listener(|this, _, _, cx| this.refresh_sessions(cx)),
            ))
            .into_any_element()
    } else {
        div()
            .flex()
            .gap(px(8.))
            .child(stretch_button(
                format!("login-start-{platform}"),
                IconName::QrCode,
                "扫码登录",
                cx.listener(move |this, _, _, cx| this.start_login(platform, cx)),
            ))
            .child(stretch_button(
                format!("login-logout-{platform}"),
                IconName::LogOut,
                "退出",
                cx.listener(move |this, _, _, cx| this.logout_platform(platform, cx)),
            ))
            .into_any_element()
    };

    let mut card = div()
        .min_h(px(410.))
        .rounded(px(theme::R_CARD))
        .bg(theme::surface())
        .p(px(22.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(9.))
                .child(
                    div()
                        .size(px(9.))
                        .flex_none()
                        .rounded(px(3.))
                        .bg(theme::platform_color(platform)),
                )
                .child(
                    div()
                        .flex_1()
                        .text_size(px(15.))
                        .font_weight(FontWeight::BOLD)
                        .child(platform.display_name()),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(state_color)
                        .child(state_label),
                ),
        )
        .child(body)
        .child(div().flex_1());

    if platform == PlatformId::QQ && status.is_none_or(|status| !status.is_logged_in()) {
        card = card.child(qq_cookie_hint());
    }

    card = card.child(actions);
    card.into_any_element()
}

fn qq_cookie_hint() -> AnyElement {
    div()
        .w_full()
        .rounded(px(theme::R_SM))
        .bg(theme::surface_2())
        .px(px(12.))
        .py(px(10.))
        .flex()
        .flex_col()
        .gap(px(5.))
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text_2())
                .child("网页 Cookie 导入"),
        )
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme::text_3())
                .child("在终端运行："),
        )
        .child(
            div()
                .text_size(px(11.))
                .line_height(px(17.))
                .text_color(theme::text_2())
                .child("cargo run -- login qq --method web-cookie"),
        )
        .into_any_element()
}

fn stretch_button(
    id: String,
    icon: IconName,
    label: &'static str,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .flex_1()
        .h(px(38.))
        .rounded_full()
        .bg(theme::surface_2())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::text_2())
        .cursor_pointer()
        .hover(|style| style.bg(theme::surface_3()).text_color(theme::text()))
        .id(id)
        .on_click(handler)
        .child(Icon::new(icon).size(px(14.)))
        .child(label)
        .into_any_element()
}

fn card_state(
    status: Option<&PlatformStatus>,
    session: Option<&PlatformSession>,
    busy: bool,
    login: &LoginView,
) -> (String, Hsla) {
    if busy {
        return (
            if login.qr_url.is_some() {
                "等待扫码".into()
            } else {
                "连接中".into()
            },
            theme::positive(),
        );
    }
    match status {
        Some(PlatformStatus::LoggedIn { .. }) => ("已登录".into(), theme::positive()),
        Some(PlatformStatus::Expired) => ("登录态已过期".into(), theme::danger()),
        Some(PlatformStatus::LoggedOut) => ("未登录".into(), theme::text_3()),
        None => match session {
            Some(session) => match &session.status {
                Err(error) => (format!("检查失败: {error}"), theme::danger()),
                Ok(_) => ("检查中".into(), theme::text_3()),
            },
            None => ("检查中".into(), theme::text_3()),
        },
    }
}

fn session_for(sessions: &[PlatformSession], platform: PlatformId) -> Option<&PlatformSession> {
    sessions.iter().find(|session| session.platform == platform)
}

fn avatar_initial(name: &str) -> String {
    name.chars()
        .next()
        .map(|ch| ch.to_string())
        .unwrap_or_else(|| "合".into())
}

fn platform_note(platform: PlatformId) -> &'static str {
    match platform {
        PlatformId::Netease => "固定使用网页版：只用你自己的网页 Cookie，不接入官方 OpenAPI。",
        PlatformId::Kugou => "公开曲库匿名可用；登录后同步收藏并按账号权限取流。",
        PlatformId::QQ => "社区 Web：使用你自己的 Cookie；付费曲需要你自己的会员。",
        PlatformId::Local => "本地文件不需要登录。",
    }
}

fn qr_element(url: &str, size: f32) -> AnyElement {
    let code = match qrcode::QrCode::new(url.as_bytes()) {
        Ok(code) => code,
        Err(error) => {
            return div()
                .size(px(size))
                .rounded(px(theme::R_MD))
                .bg(theme::surface_2())
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.))
                .text_color(theme::danger())
                .child(format!("二维码生成失败: {error}"))
                .into_any_element();
        }
    };
    let width = code.width();
    let padding = 8.0;
    let module = ((size - padding * 2.) / width as f32).floor().max(1.);
    let inner = module * width as f32;
    let colors = code.to_colors();

    let mut rows = Vec::with_capacity(width);
    for y in 0..width {
        let mut runs = Vec::new();
        let mut x = 0;
        while x < width {
            let dark = colors[y * width + x] == qrcode::Color::Dark;
            let start = x;
            x += 1;
            while x < width && (colors[y * width + x] == qrcode::Color::Dark) == dark {
                x += 1;
            }
            runs.push(
                div()
                    .w(px(module * (x - start) as f32))
                    .h(px(module))
                    .flex_none()
                    .bg(if dark { theme::bg() } else { theme::text() })
                    .into_any_element(),
            );
        }
        rows.push(
            div()
                .h(px(module))
                .flex()
                .child(div().flex().children(runs))
                .into_any_element(),
        );
    }

    div()
        .size(px(inner + padding * 2.))
        .rounded(px(theme::R_MD))
        .bg(theme::text())
        .p(px(padding))
        .flex()
        .flex_col()
        .child(div().flex().flex_col().children(rows))
        .into_any_element()
}
