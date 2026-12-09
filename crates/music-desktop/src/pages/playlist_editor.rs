//! 歌单编辑浮层。

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, px};
use music_core::PlatformId;

use crate::app::DesktopApp;
use crate::components::error_banner;
use crate::model::PlaylistEditorMode;
use crate::theme;

impl DesktopApp {
    pub fn render_playlist_editor(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.state.playlist_editor.clone() else {
            return div().into_any_element();
        };
        let title = match editor.mode {
            PlaylistEditorMode::Create => "新建歌单",
            PlaylistEditorMode::Edit => "编辑歌单",
            PlaylistEditorMode::Delete => "删除歌单",
        };
        let writable = PlatformId::all()
            .into_iter()
            .filter(|platform| {
                self.platforms
                    .get(platform)
                    .is_some_and(|adapter| adapter.capabilities().playlist_write)
            })
            .collect::<Vec<_>>();
        let writable_empty = writable.is_empty();

        let mut body = div()
            .w(px(560.))
            .max_h(px(680.))
            .occlude()
            .rounded(px(theme::R_CARD))
            .bg(theme::surface())
            .p(px(22.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .shadow_lg()
            .id("playlist-editor-body")
            .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(19.))
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.))
                            .text_color(theme::text_3())
                            .text_ellipsis()
                            .child(if editor.playlist_title.is_empty() {
                                "只写入你已经登录的平台".to_string()
                            } else {
                                editor.playlist_title.clone()
                            }),
                    )
                    .child(
                        div()
                            .size(px(30.))
                            .rounded_full()
                            .bg(theme::surface_2())
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(theme::text_3())
                            .cursor_pointer()
                            .hover(|style| style.bg(theme::surface_3()).text_color(theme::text()))
                            .id("playlist-editor-close")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.close_playlist_editor(cx);
                            }))
                            .child(Icon::new(IconName::X).size(px(14.))),
                    ),
            );

        if editor.mode == PlaylistEditorMode::Delete {
            body = body.child(
                div()
                    .rounded(px(theme::R_MD))
                    .bg(theme::danger().opacity(0.12))
                    .border_1()
                    .border_color(theme::danger().opacity(0.28))
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::danger())
                            .child(format!("确定删除「{}」？", editor.playlist_title)),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(19.))
                            .text_color(theme::text_2())
                            .child(format!(
                                "会调用 {} 的真实删除接口。删除后歌单与平台上的曲目关系由平台处理，无法在本地撤销。",
                                editor.platform.display_name()
                            )),
                    ),
            );
        } else {
            if editor.mode == PlaylistEditorMode::Create {
                body =
                    body.child(editor_label("平台"))
                        .child(div().flex().flex_wrap().gap(px(7.)).children(
                            writable.into_iter().map(|platform| {
                                let active = editor.platform == platform;
                                div()
                                    .h(px(34.))
                                    .px(px(13.))
                                    .rounded_full()
                                    .bg(if active {
                                        theme::text()
                                    } else {
                                        theme::surface_2()
                                    })
                                    .text_color(if active { theme::bg() } else { theme::text_2() })
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .cursor_pointer()
                                    .hover(move |style| {
                                        if active {
                                            style.opacity(0.9)
                                        } else {
                                            style.bg(theme::surface_3()).text_color(theme::text())
                                        }
                                    })
                                    .id(format!("playlist-editor-platform-{platform}"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_playlist_editor_platform(platform, cx);
                                    }))
                                    .child(
                                        div()
                                            .size(px(7.))
                                            .rounded_full()
                                            .bg(theme::platform_color(platform)),
                                    )
                                    .child(platform.display_name())
                            }),
                        ))
                        .when(writable_empty, |body| {
                            body.child(error_banner(
                                "当前没有可写的平台，请先登录支持歌单写入的账号",
                            ))
                        });
            }

            body = body
                .child(editor_label("名称"))
                .child(
                    div()
                        .h(px(44.))
                        .rounded(px(theme::R_MD))
                        .bg(theme::surface_2())
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .child(
                            Input::new(&self.playlist_name_input)
                                .appearance(false)
                                .bordered(false)
                                .flex_1(),
                        ),
                )
                .child(editor_label("简介"))
                .child(
                    div()
                        .h(px(100.))
                        .rounded(px(theme::R_MD))
                        .bg(theme::surface_2())
                        .p(px(10.))
                        .flex()
                        .child(
                            Textarea::new(&self.playlist_desc_input)
                                .appearance(false)
                                .bordered(false)
                                .h(px(80.)),
                        ),
                )
                .child(editor_label("标签"))
                .child(
                    div()
                        .h(px(44.))
                        .rounded(px(theme::R_MD))
                        .bg(theme::surface_2())
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .child(
                            Input::new(&self.playlist_tags_input)
                                .appearance(false)
                                .bordered(false)
                                .flex_1(),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(editor_label("选项"))
                        .child(editor_toggle(
                            "私密歌单",
                            editor.private,
                            editor.mode == PlaylistEditorMode::Create,
                            "playlist-editor-private",
                            cx.listener(|this, _, _, cx| {
                                this.toggle_playlist_editor_private(cx);
                            }),
                        ))
                        .when(editor.mode == PlaylistEditorMode::Edit, |row| {
                            row.child(editor_toggle(
                                "已收藏",
                                editor.subscribed,
                                true,
                                "playlist-editor-subscribed",
                                cx.listener(|this, _, _, cx| {
                                    this.toggle_playlist_editor_subscribed(cx);
                                }),
                            ))
                        })
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(10.))
                                .text_color(theme::text_3())
                                .child(if editor.mode == PlaylistEditorMode::Edit {
                                    "私密状态以平台详情为准"
                                } else {
                                    "仅新建时可设置"
                                }),
                        ),
                );
        }

        if let Some(error) = editor.error.clone() {
            body = body.child(error_banner(error));
        }

        body =
            body.child(
                div()
                    .mt(px(2.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .child(div().text_size(px(11.)).text_color(theme::text_3()).child(
                        if editor.busy {
                            "正在调用平台接口…"
                        } else {
                            "失败时会保留平台原样错误，不伪造成功"
                        },
                    ))
                    .child(div().flex_1())
                    .when(editor.mode == PlaylistEditorMode::Edit, |row| {
                        row.child(
                            div()
                                .h(px(36.))
                                .px(px(14.))
                                .rounded_full()
                                .bg(theme::danger().opacity(0.12))
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::danger())
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .cursor_pointer()
                                .hover(|style| style.bg(theme::danger().opacity(0.22)))
                                .id("playlist-editor-delete")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_delete_playlist(cx);
                                }))
                                .child(Icon::new(IconName::Trash).size(px(13.)))
                                .child("删除"),
                        )
                    })
                    .child(editor_button(
                        "取消",
                        false,
                        "playlist-editor-cancel",
                        cx.listener(|this, _, _, cx| this.close_playlist_editor(cx)),
                    ))
                    .child(editor_button(
                        match editor.mode {
                            PlaylistEditorMode::Create => "创建",
                            PlaylistEditorMode::Edit => "保存",
                            PlaylistEditorMode::Delete => "确认删除",
                        },
                        true,
                        "playlist-editor-save",
                        cx.listener(|this, _, window, cx| {
                            this.save_playlist_editor(window, cx);
                        }),
                    )),
            );

        div()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .right(px(0.))
            .bottom(px(0.))
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::bg().opacity(0.74))
            .id("playlist-editor-scrim")
            .on_click(cx.listener(|this, _, _, cx| this.close_playlist_editor(cx)))
            .child(body)
            .into_any_element()
    }
}

fn editor_label(label: &str) -> AnyElement {
    div()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::text_3())
        .child(label.to_string())
        .into_any_element()
}

fn editor_toggle(
    label: &str,
    active: bool,
    enabled: bool,
    id: &'static str,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .h(px(30.))
        .px(px(11.))
        .rounded_full()
        .bg(if active {
            theme::text()
        } else {
            theme::surface_2()
        })
        .text_color(if active { theme::bg() } else { theme::text_2() })
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .flex()
        .items_center()
        .gap(px(5.))
        .when(enabled, |button| button.cursor_pointer())
        .id(id)
        .when(enabled, |button| {
            button.on_click(handler).hover(move |style| {
                if active {
                    style.opacity(0.9)
                } else {
                    style.bg(theme::surface_3()).text_color(theme::text())
                }
            })
        })
        .child(label.to_string())
        .into_any_element()
}

fn editor_button(
    label: &'static str,
    primary: bool,
    id: &'static str,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .h(px(36.))
        .px(px(18.))
        .rounded_full()
        .bg(if primary {
            theme::text()
        } else {
            theme::surface_2()
        })
        .text_color(if primary {
            theme::bg()
        } else {
            theme::text_2()
        })
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(move |style| {
            if primary {
                style.opacity(0.9)
            } else {
                style.bg(theme::surface_3()).text_color(theme::text())
            }
        })
        .id(id)
        .on_click(handler)
        .child(label)
        .into_any_element()
}
