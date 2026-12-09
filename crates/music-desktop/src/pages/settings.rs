//! 播放、平台与存储设置。
//!
//! 这里只操作 `AppConfig` 中真实存在的字段。自动换源与换源提示是
//! `resolve_playable` 的固定行为，因此只展示状态，不做无法落地的开关。

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, Hsla, IntoElement, ParentElement, Styled, div, px,
};
use music_core::{PlatformId, PlatformStatus, Quality};
use music_store::config::Theme;

use crate::app::DesktopApp;
use crate::components::{divider, error_banner};
use crate::model::{Page, SettingsTab};
use crate::pages::{greet, page_scroll};
use crate::theme;

impl DesktopApp {
    pub fn page_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.state.settings_tab;
        let quality = self.config.default_quality;
        let cache_limit = self.config.cache_limit_mb;
        let cache_dir = self.cache_root().display().to_string();
        let cache_dir_custom = self.config.cache_dir.is_some();
        let order = self.config.platform_order.clone();
        let local_count = self.local.len();
        let local_roots = self.local.roots().len();
        let config_path = self
            .config_store
            .as_ref()
            .map(|store| store.path().display().to_string())
            .unwrap_or_else(|| "配置目录不可用".into());
        let notice = self.state.notice.clone();
        let sessions = self.state.sessions.clone();

        let mut page = page_scroll("page-settings");
        page = page.child(greet("", "设置"));

        if let Some(notice) = notice {
            page = page.child(div().mb(px(16.)).child(error_banner(notice)));
        }

        let sidebar = div()
            .w(px(196.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(settings_nav(
                SettingsTab::Playback,
                IconName::Headphones,
                "播放",
                tab == SettingsTab::Playback,
                cx.listener(|this, _, _, cx| {
                    this.state.settings_tab = SettingsTab::Playback;
                    cx.notify();
                }),
            ))
            .child(settings_nav(
                SettingsTab::Appearance,
                IconName::Palette,
                "外观与系统",
                tab == SettingsTab::Appearance,
                cx.listener(|this, _, _, cx| {
                    this.state.settings_tab = SettingsTab::Appearance;
                    cx.notify();
                }),
            ))
            .child(settings_nav(
                SettingsTab::Platforms,
                IconName::ArrowLeftRight,
                "平台与换源",
                tab == SettingsTab::Platforms,
                cx.listener(|this, _, _, cx| {
                    this.state.settings_tab = SettingsTab::Platforms;
                    cx.notify();
                }),
            ))
            .child(settings_nav(
                SettingsTab::Storage,
                IconName::HardDrive,
                "缓存与存储",
                tab == SettingsTab::Storage,
                cx.listener(|this, _, _, cx| {
                    this.state.settings_tab = SettingsTab::Storage;
                    cx.notify();
                }),
            ))
            .child(settings_nav(
                SettingsTab::About,
                IconName::Info,
                "关于",
                tab == SettingsTab::About,
                cx.listener(|this, _, _, cx| {
                    this.state.settings_tab = SettingsTab::About;
                    cx.notify();
                }),
            ));

        let content = match tab {
            SettingsTab::Playback => self.playback_settings(quality, cx),
            SettingsTab::Appearance => self.appearance_settings(cx),
            SettingsTab::Platforms => self.platform_settings(&order, &sessions, cx),
            SettingsTab::Storage => self.storage_settings(
                cache_limit,
                &cache_dir,
                cache_dir_custom,
                &config_path,
                local_count,
                local_roots,
                cx,
            ),
            SettingsTab::About => self.about_settings(cx),
        };

        page = page.child(
            div()
                .w_full()
                .max_w(px(1040.))
                .flex()
                .items_start()
                .gap(px(32.))
                .child(sidebar)
                .child(div().flex_1().min_w_0().child(content)),
        );

        page.into_any_element()
    }

    fn playback_settings(&self, quality: Quality, cx: &mut Context<Self>) -> AnyElement {
        let segment = div()
            .flex()
            .flex_none()
            .gap(px(2.))
            .p(px(3.))
            .rounded_full()
            .bg(theme::surface_2())
            .child(quality_segment(
                "128k",
                quality == Quality::Low128,
                cx.listener(|this, _, _, cx| this.set_quality(Quality::Low128, cx)),
            ))
            .child(quality_segment(
                "320k",
                quality == Quality::High320,
                cx.listener(|this, _, _, cx| this.set_quality(Quality::High320, cx)),
            ))
            .child(quality_segment(
                "无损",
                quality == Quality::Flac,
                cx.listener(|this, _, _, cx| this.set_quality(Quality::Flac, cx)),
            ));

        settings_group("播放")
            .child(setting_row(
                "默认音质",
                "取流时按各平台档位映射；QQ 的 320k 走 M800（MP3），无损不可用时显式报错。",
                segment.into_any_element(),
            ))
            .child(setting_row(
                "自动换源",
                "当前实现始终在无版权、空 URL 或需登录时按平台顺序继续尝试下一家。",
                status_switch(true, "始终开启"),
            ))
            .child(setting_row(
                "换源提示",
                "换源结果会写入播放条提示，包括来源平台与匹配说明。",
                status_switch(true, "始终开启"),
            ))
            .child(
                div()
                    .px(px(20.))
                    .py(px(14.))
                    .text_size(px(12.))
                    .line_height(px(19.))
                    .text_color(theme::text_3())
                    .child(format!("当前档位：{}", quality.as_str())),
            )
            .into_any_element()
    }

    fn appearance_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let preference = self.config.theme;
        let effective = if self.state.effective_light {
            "浅色"
        } else {
            "深色"
        };
        let media_status = self.system_media.status();
        let media_available = self.system_media.available();
        let shortcut_status = self.global_shortcuts.status();
        let shortcuts_available = self.global_shortcuts.available();
        let tray_status = self.tray.status();
        let tray_available = self.tray.available();
        let segment = div()
            .flex()
            .flex_none()
            .gap(px(2.))
            .p(px(3.))
            .rounded_full()
            .bg(theme::surface_2())
            .child(theme_segment(
                "跟随系统",
                preference == Theme::System,
                cx.listener(|this, _, window, cx| this.set_theme(Theme::System, window, cx)),
            ))
            .child(theme_segment(
                "深色",
                preference == Theme::Dark,
                cx.listener(|this, _, window, cx| this.set_theme(Theme::Dark, window, cx)),
            ))
            .child(theme_segment(
                "浅色",
                preference == Theme::Light,
                cx.listener(|this, _, window, cx| this.set_theme(Theme::Light, window, cx)),
            ));

        let mut page = settings_group("外观")
            .child(setting_row(
                "主题",
                format!("偏好会写入本机配置；当前实际生效：{effective}。"),
                segment.into_any_element(),
            ))
            .child(
                div()
                    .px(px(20.))
                    .py(px(14.))
                    .text_size(px(12.))
                    .line_height(px(19.))
                    .text_color(theme::text_3())
                    .child(
                        "浅色与深色使用同一套布局和圆角 token；切歌、弹层和播放页都会即时重绘。",
                    ),
            )
            .child(
                settings_group("系统能力")
                    .child(setting_row(
                        "系统媒体控制",
                        "macOS 使用 Now Playing 与媒体键；Linux 使用 MPRIS。状态来自真实控制器注册结果。",
                        status_pill(media_available, &media_status),
                    ))
                    .child(setting_row(
                        "全局快捷键",
                        "应用在后台时仍然生效；与系统或其他应用冲突时会显示注册结果。",
                        status_pill(shortcuts_available, &shortcut_status),
                    ))
                    .child(setting_row(
                        "Last.fm",
                        "凭据只从 LASTFM_API_KEY / LASTFM_API_SECRET / LASTFM_SESSION_KEY 读取，不写入本机配置。",
                        status_pill(
                            !self.lastfm_status.starts_with("未配置")
                                && !self.lastfm_status.contains("失败")
                                && !self.lastfm_status.contains("不完整"),
                            &self.lastfm_status,
                        ),
                    ))
                    .child(setting_row(
                        "菜单栏 / 托盘",
                        "菜单包含显示主窗口、迷你播放器、播放控制与主题切换。",
                        status_pill(tray_available, &tray_status),
                    ))
                    .child(setting_row(
                        "迷你播放器",
                        "独立小窗，与主窗口共享真实播放状态、队列和控制命令。",
                        div()
                            .h(px(36.))
                            .px(px(16.))
                            .rounded_full()
                            .bg(theme::surface_2())
                            .flex()
                            .items_center()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .hover(|style| style.bg(theme::surface_3()))
                            .id("settings-open-mini")
                            .on_click(cx.listener(|this, _, _, cx| this.open_mini_player(cx)))
                            .child("打开迷你播放器")
                            .into_any_element(),
                    ))
                    .child(
                        div()
                            .px(px(20.))
                            .py(px(14.))
                            .flex()
                            .flex_col()
                            .gap(px(7.))
                            .children(
                                [
                                    crate::global_shortcuts::ShortcutAction::PlayPause,
                                    crate::global_shortcuts::ShortcutAction::Next,
                                    crate::global_shortcuts::ShortcutAction::Previous,
                                    crate::global_shortcuts::ShortcutAction::VolumeUp,
                                    crate::global_shortcuts::ShortcutAction::VolumeDown,
                                ]
                                .into_iter()
                                .map(|action| {
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(12.))
                                        .text_size(px(12.))
                                        .text_color(theme::text_3())
                                        .child(
                                            div()
                                                .w(px(120.))
                                                .flex_none()
                                                .text_color(theme::text_2())
                                                .child(action.label()),
                                        )
                                        .child(action.keys())
                                        .into_any_element()
                                }),
                            ),
                    ),
            );
        page = page.child(
            div()
                .px(px(20.))
                .py(px(14.))
                .text_size(px(12.))
                .line_height(px(19.))
                .text_color(theme::text_3())
                .child(
                    "云盘上传与插件音乐源仍需要 Platform 层先提供统一写入/插件接口，桌面端不会用假入口冒充可用。",
                ),
        );
        page.into_any_element()
    }

    fn platform_settings(
        &self,
        order: &[PlatformId],
        sessions: &[music_service::session::PlatformSession],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut rows = vec![
            div()
                .px(px(20.))
                .pt(px(16.))
                .pb(px(4.))
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text_3())
                .child("平台顺序")
                .into_any_element(),
        ];

        for (index, platform) in order.iter().copied().enumerate() {
            let session = sessions.iter().find(|item| item.platform == platform);
            let status = session.and_then(|item| item.status.as_ref().ok());
            let (state_label, state_color) = platform_state(status, session);
            let is_first = index == 0;
            let is_last = index + 1 == order.len();
            rows.push(
                div()
                    .w_full()
                    .h(px(58.))
                    .px(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .border_t_1()
                    .border_color(theme::line())
                    .child(
                        div()
                            .w(px(18.))
                            .flex_none()
                            .text_size(px(13.))
                            .text_color(theme::text_3())
                            .text_center()
                            .child((index + 1).to_string()),
                    )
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
                            .min_w_0()
                            .text_size(px(14.))
                            .child(platform.display_name()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(13.))
                            .text_color(state_color)
                            .child(state_label),
                    )
                    .child(order_button(
                        format!("platform-up-{platform}"),
                        IconName::ChevronUp,
                        !is_first,
                        cx.listener(move |this, _, _, cx| {
                            this.move_platform_up(platform, cx);
                        }),
                    ))
                    .child(order_button(
                        format!("platform-down-{platform}"),
                        IconName::ChevronDown,
                        !is_last,
                        cx.listener(move |this, _, _, cx| {
                            this.move_platform_down(platform, cx);
                        }),
                    ))
                    .into_any_element(),
            );
        }

        rows.push(
            div()
                .p(px(20.))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(div().flex_1())
                .child(
                    div()
                        .h(px(36.))
                        .px(px(16.))
                        .rounded_full()
                        .bg(theme::surface_2())
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .hover(|style| style.bg(theme::surface_3()))
                        .id("settings-open-login")
                        .on_click(cx.listener(|this, _, _, cx| this.go(Page::Login, cx)))
                        .child("管理账号"),
                )
                .into_any_element(),
        );

        div()
            .w_full()
            .rounded(px(theme::R_CARD))
            .bg(theme::surface())
            .overflow_hidden()
            .children(rows)
            .into_any_element()
    }

    fn storage_settings(
        &self,
        cache_limit: u64,
        cache_dir: &str,
        cache_dir_custom: bool,
        config_path: &str,
        local_count: usize,
        local_roots: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let limits = [256_u64, 512, 1024, 2048];
        let segment = div()
            .flex()
            .flex_none()
            .gap(px(2.))
            .p(px(3.))
            .rounded_full()
            .bg(theme::surface_2())
            .children(limits.into_iter().map(|limit| {
                cache_segment(
                    limit,
                    cache_limit == limit,
                    cx.listener(move |this, _, _, cx| this.set_cache_limit(limit, cx)),
                )
            }));

        settings_group("缓存与存储")
            .child(setting_row(
                "音频缓存上限",
                "音频与封面共用这个上限，只缓存在本机。",
                segment.into_any_element(),
            ))
            .child(setting_row(
                "缓存位置",
                cache_dir,
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .h(px(36.))
                            .px(px(16.))
                            .rounded_full()
                            .bg(theme::surface_2())
                            .flex()
                            .items_center()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .hover(|style| style.bg(theme::surface_3()))
                            .id("settings-choose-cache-dir")
                            .on_click(cx.listener(|this, _, _, cx| this.choose_cache_dir(cx)))
                            .child("选择位置…"),
                    )
                    .when(cache_dir_custom, |row| {
                        row.child(
                            div()
                                .h(px(36.))
                                .px(px(16.))
                                .rounded_full()
                                .bg(theme::surface_2())
                                .flex()
                                .items_center()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .hover(|style| style.bg(theme::surface_3()))
                                .id("settings-reset-cache-dir")
                                .on_click(cx.listener(|this, _, _, cx| this.reset_cache_dir(cx)))
                                .child("恢复默认"),
                        )
                    })
                    .into_any_element(),
            ))
            .child(setting_row(
                "本地音乐库",
                &format!("已索引 {local_count} 首 · {local_roots} 个扫描目录"),
                div()
                    .h(px(36.))
                    .px(px(16.))
                    .rounded_full()
                    .bg(theme::surface_2())
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::surface_3()))
                    .id("settings-open-local")
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Local, cx)))
                    .child("打开本地库")
                    .into_any_element(),
            ))
            .child(setting_row(
                "配置文件",
                "只保存偏好，不保存 Cookie、token 或播放直链；Unix 权限为 0600。",
                div()
                    .max_w(px(360.))
                    .text_size(px(12.))
                    .text_color(theme::text_3())
                    .text_ellipsis()
                    .child(config_path.to_string())
                    .into_any_element(),
            ))
            .child(
                div()
                    .p(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        Icon::new(IconName::ShieldCheck)
                            .size(px(15.))
                            .text_color(theme::text_3()),
                    )
                    .child(div()),
            )
            .into_any_element()
    }

    fn about_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        settings_group("关于")
            .child(setting_row(
                "合源",
                "多平台音乐聚合播放器 · 单曲换源与歌单迁移",
                div()
                    .text_size(px(13.))
                    .text_color(theme::text_3())
                    .child(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .into_any_element(),
            ))
            .child(setting_row(
                "接入方式",
                "网易云网页版 · 酷狗公开接口 / live · QQ 社区 Web · 本地文件。",
                div()
                    .h(px(36.))
                    .px(px(16.))
                    .rounded_full()
                    .bg(theme::surface_2())
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::surface_3()))
                    .id("settings-about-home")
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Home, cx)))
                    .child("回到首页")
                    .into_any_element(),
            ))
            .child(
                div()
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(divider())
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(22.))
                            .text_color(theme::text_2())
                            .child(
                                "个人自用工具：只使用你自己的账号与网页 Cookie，不绕过付费/会员；\
                                 空播放 URL 会明确报「需登录」或「不可播」。音频不转存、不对外提供。",
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(20.))
                            .text_color(theme::text_3())
                            .child(
                                "签名材料与设备标识只从外部环境注入；桌面端不内置任何真实盐值或指纹。",
                            ),
                    ),
            )
            .into_any_element()
    }
}

fn settings_group(title: &'static str) -> gpui_kit::Div {
    div()
        .w_full()
        .mb(px(18.))
        .rounded(px(theme::R_CARD))
        .bg(theme::surface())
        .overflow_hidden()
        .child(
            div()
                .px(px(20.))
                .pt(px(16.))
                .pb(px(4.))
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text_3())
                .child(title),
        )
}

fn setting_row(
    label: impl Into<String>,
    description: impl Into<String>,
    control: AnyElement,
) -> AnyElement {
    div()
        .w_full()
        .min_h(px(62.))
        .px(px(20.))
        .py(px(12.))
        .flex()
        .items_center()
        .gap(px(16.))
        .border_t_1()
        .border_color(theme::line())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label.into()),
                )
                .child(
                    div()
                        .mt(px(3.))
                        .text_size(px(13.))
                        .line_height(px(19.))
                        .text_color(theme::text_3())
                        .child(description.into()),
                ),
        )
        .child(control)
        .into_any_element()
}

fn quality_segment(
    label: &'static str,
    active: bool,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .h(px(30.))
        .px(px(14.))
        .rounded_full()
        .flex()
        .items_center()
        .text_size(px(13.))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .bg(if active {
            theme::text()
        } else {
            theme::surface_2()
        })
        .text_color(if active { theme::bg() } else { theme::text_2() })
        .cursor_pointer()
        .hover(move |style| {
            if active {
                style.opacity(0.9)
            } else {
                style.text_color(theme::text())
            }
        })
        .id(format!("quality-{label}"))
        .on_click(handler)
        .child(label)
        .into_any_element()
}

fn theme_segment(
    label: &'static str,
    active: bool,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .h(px(30.))
        .px(px(14.))
        .rounded_full()
        .flex()
        .items_center()
        .text_size(px(13.))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .bg(if active {
            theme::text()
        } else {
            theme::surface_2()
        })
        .text_color(if active { theme::bg() } else { theme::text_2() })
        .cursor_pointer()
        .hover(move |style| {
            if active {
                style.opacity(0.9)
            } else {
                style.text_color(theme::text())
            }
        })
        .id(format!("theme-{label}"))
        .on_click(handler)
        .child(label)
        .into_any_element()
}

fn cache_segment(
    limit: u64,
    active: bool,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    let label = if limit >= 1024 {
        format!("{} GB", limit / 1024)
    } else {
        format!("{limit} MB")
    };
    div()
        .h(px(30.))
        .px(px(13.))
        .rounded_full()
        .flex()
        .items_center()
        .text_size(px(13.))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .bg(if active {
            theme::text()
        } else {
            theme::surface_2()
        })
        .text_color(if active { theme::bg() } else { theme::text_2() })
        .cursor_pointer()
        .hover(move |style| {
            if active {
                style.opacity(0.9)
            } else {
                style.text_color(theme::text())
            }
        })
        .id(format!("cache-{limit}"))
        .on_click(handler)
        .child(label)
        .into_any_element()
}

fn status_switch(on: bool, label: &'static str) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme::positive())
                .child(label),
        )
        .child(
            div()
                .w(px(48.))
                .h(px(28.))
                .flex_none()
                .rounded_full()
                .bg(if on {
                    theme::positive()
                } else {
                    theme::surface_3()
                })
                .relative()
                .child(
                    div()
                        .absolute()
                        .top(px(3.))
                        .left(px(if on { 23. } else { 3. }))
                        .size(px(22.))
                        .rounded_full()
                        .bg(theme::text()),
                ),
        )
        .into_any_element()
}

fn status_pill(available: bool, label: &str) -> AnyElement {
    div()
        .max_w(px(360.))
        .rounded_full()
        .bg(if available {
            theme::positive().opacity(0.14)
        } else {
            theme::surface_2()
        })
        .px(px(12.))
        .py(px(7.))
        .text_size(px(11.))
        .text_color(if available {
            theme::positive()
        } else {
            theme::text_3()
        })
        .child(label.to_string())
        .into_any_element()
}

fn settings_nav(
    tab: SettingsTab,
    icon: IconName,
    label: &'static str,
    active: bool,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .h(px(40.))
        .px(px(14.))
        .rounded(px(theme::R_SM))
        .flex()
        .items_center()
        .gap(px(10.))
        .text_size(px(14.))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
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
        .cursor_pointer()
        .hover(|style| style.bg(theme::surface()).text_color(theme::text()))
        .id(format!("settings-tab-{tab:?}"))
        .on_click(handler)
        .child(Icon::new(icon).size(px(17.)))
        .child(label)
        .into_any_element()
}

fn order_button(
    id: String,
    icon: IconName,
    enabled: bool,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    let button = div()
        .size(px(28.))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(if enabled {
            theme::text_2()
        } else {
            theme::text_3().opacity(0.35)
        })
        .id(id);
    if enabled {
        button
            .cursor_pointer()
            .hover(|style| style.bg(theme::surface_2()).text_color(theme::text()))
            .on_click(handler)
            .child(Icon::new(icon).size(px(14.)))
            .into_any_element()
    } else {
        button
            .child(Icon::new(icon).size(px(14.)))
            .into_any_element()
    }
}

fn platform_state(
    status: Option<&PlatformStatus>,
    session: Option<&music_service::session::PlatformSession>,
) -> (String, Hsla) {
    match status {
        Some(PlatformStatus::LoggedIn { account, vip }) => (
            if *vip {
                format!("{account} · VIP")
            } else {
                account.clone()
            },
            theme::positive(),
        ),
        Some(PlatformStatus::Expired) => ("登录态已过期".into(), theme::danger()),
        Some(PlatformStatus::LoggedOut) => ("未登录".into(), theme::text_3()),
        None => match session {
            Some(session) => match &session.status {
                Err(error) => (format!("检查失败: {error}"), theme::danger()),
                Ok(_) => ("检查中".into(), theme::text_3()),
            },
            None => ("正在检查".into(), theme::text_3()),
        },
    }
}
