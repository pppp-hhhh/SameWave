use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::input::Textarea;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, px};
use music_core::{CommentSort, Track};

use crate::app::DesktopApp;
use crate::components::{empty_state, error_banner, format_count, format_reason, loading_block};
use crate::model::LoadStatus;
use crate::theme;

impl DesktopApp {
    pub(super) fn now_comments(
        &mut self,
        track: Option<&Track>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sort = self.state.comments_view.sort;
        let status = self.state.comments_view.status;
        let items = self.state.comments_view.items.clone();
        let error = self.state.comments_view.error.clone();
        let stale = track
            .map(|track| self.state.comments_view.track_key != track.key())
            .unwrap_or(false);

        let head = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(16.))
            .mt(px(22.))
            .mb(px(6.))
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .child(comment_sort_button(
                        "最热",
                        sort == CommentSort::Hot,
                        cx.listener(|this, _, _, cx| {
                            this.reload_comments(CommentSort::Hot, cx);
                        }),
                    ))
                    .child(comment_sort_button(
                        "最新",
                        sort == CommentSort::New,
                        cx.listener(|this, _, _, cx| {
                            this.reload_comments(CommentSort::New, cx);
                        }),
                    )),
            )
            .child(div().flex_1())
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme::text().opacity(0.68))
                    .child(if items.is_empty() {
                        "暂无评论".to_string()
                    } else {
                        format!("已加载 {} 条", format_count(items.len()))
                    }),
            )
            .child(
                div()
                    .h(px(34.))
                    .px(px(14.))
                    .rounded_full()
                    .bg(theme::text().opacity(0.16))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::text().opacity(0.26)))
                    .id("now-write-comment")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.write_comment_open = true;
                        cx.notify();
                    }))
                    .child(Icon::new(IconName::Plus).size(px(14.)))
                    .child("写评论"),
            );

        let body = if track.is_none() || stale {
            div()
                .flex_1()
                .child(empty_state(
                    IconName::MessageSquare,
                    "还没有可评论的曲目",
                    "先播放一首歌，评论会按当前曲目从平台加载。",
                ))
                .into_any_element()
        } else if let Some(error) = error {
            div()
                .flex_1()
                .pt(px(12.))
                .child(error_banner(format_reason(&error)))
                .into_any_element()
        } else if matches!(status, LoadStatus::Loading) && items.is_empty() {
            div()
                .flex_1()
                .pt(px(12.))
                .child(loading_block("正在加载评论"))
                .into_any_element()
        } else if items.is_empty() {
            div()
                .flex_1()
                .child(empty_state(
                    IconName::MessageSquare,
                    "还没有评论",
                    "这个平台当前没有返回评论，或该曲目还没有人留言。",
                ))
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .mt(px(4.))
                .pr(px(8.))
                .id("now-comment-list")
                .overflow_y_scroll()
                .children(items.iter().map(comment_row))
                .into_any_element()
        };

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(head)
            .child(body)
            .into_any_element()
    }

    pub(super) fn write_comment_sheet(
        &mut self,
        track: Option<&Track>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let song = track
            .map(|track| format!("{} · {}", track.title, track.artist_names()))
            .unwrap_or_else(|| "没有在播放".into());
        let count = self.state.comment_draft.chars().count();

        div()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .right(px(0.))
            .bottom(px(0.))
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::bg().opacity(0.72))
            .id("write-comment-scrim")
            .child(
                div()
                    .w(px(560.))
                    .rounded(px(theme::R_CARD))
                    .bg(theme::surface())
                    .p(px(22.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .shadow_lg()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div()
                                    .text_size(px(17.))
                                    .font_weight(FontWeight::BOLD)
                                    .child("写评论"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(12.))
                                    .text_color(theme::text_3())
                                    .text_ellipsis()
                                    .child(song),
                            )
                            .child(
                                div()
                                    .size(px(28.))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(theme::text_3())
                                    .cursor_pointer()
                                    .hover(|style| {
                                        style.bg(theme::surface_2()).text_color(theme::text())
                                    })
                                    .id("write-comment-close")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.write_comment_open = false;
                                        cx.notify();
                                    }))
                                    .child(Icon::new(IconName::X).size(px(14.))),
                            ),
                    )
                    .child(
                        div()
                            .h(px(128.))
                            .rounded(px(theme::R_MD))
                            .bg(theme::surface_2())
                            .p(px(14.))
                            .flex()
                            .child(
                                Textarea::new(&self.comment_input)
                                    .h(px(100.))
                                    .appearance(false)
                                    .bordered(false),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme::text_3())
                                    .child("当前平台不支持写评论"),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme::text_3())
                                    .child(format!("{count} / 500")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(12.))
                                    .line_height(px(18.))
                                    .text_color(theme::text_3())
                                    .child("发布失败的原因会显示在页面顶部。"),
                            )
                            .child(sheet_button(
                                "write-comment-cancel",
                                "取消",
                                false,
                                cx.listener(|this, _, _, cx| {
                                    this.state.write_comment_open = false;
                                    cx.notify();
                                }),
                            ))
                            .child(sheet_button(
                                "write-comment-publish",
                                "发布",
                                true,
                                cx.listener(|this, _, _, cx| this.publish_comment(cx)),
                            )),
                    ),
            )
            .into_any_element()
    }

    pub fn publish_comment(&mut self, cx: &mut Context<Self>) {
        let text = self.state.comment_draft.trim();
        self.state.notice = Some(if text.is_empty() {
            "评论内容不能为空".into()
        } else {
            "当前 Platform trait 没有评论写入接口，桌面端不会伪造发布成功。".into()
        });
        cx.notify();
    }
}

fn comment_sort_button(
    label: &'static str,
    active: bool,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    let mut button = div()
        .h(px(32.))
        .flex()
        .items_center()
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if active {
            theme::text()
        } else {
            theme::text().opacity(0.66)
        })
        .border_b_2()
        .border_color(if active {
            theme::text()
        } else {
            theme::text().opacity(0.)
        })
        .cursor_pointer()
        .hover(|style| style.text_color(theme::text().opacity(0.85)))
        .id(format!("comment-sort-{label}"));
    button = button.on_click(handler);
    button.child(label).into_any_element()
}

fn comment_row(comment: &music_core::Comment) -> AnyElement {
    let initial = comment
        .user_name
        .chars()
        .next()
        .map(|ch| ch.to_string())
        .unwrap_or_else(|| "?".into());
    let time = relative_time(comment.time_ms);
    div()
        .w_full()
        .py(px(14.))
        .flex()
        .gap(px(12.))
        .border_b_1()
        .border_color(theme::text().opacity(0.10))
        .child(
            div()
                .size(px(34.))
                .flex_none()
                .rounded_full()
                .bg(theme::text().opacity(0.82))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::bg())
                .child(initial),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text())
                                .child(comment.user_name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme::text().opacity(0.66))
                                .child(time),
                        ),
                )
                .child(
                    div()
                        .mt(px(5.))
                        .text_size(px(14.))
                        .line_height(px(22.))
                        .text_color(theme::text().opacity(0.92))
                        .child(comment.content.clone()),
                )
                .when_some(comment.reply_to.clone(), |body, reply| {
                    body.child(
                        div()
                            .mt(px(9.))
                            .pl(px(12.))
                            .border_l_2()
                            .border_color(theme::text().opacity(0.28))
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .text_color(theme::text().opacity(0.70))
                            .child(format!("@{reply}")),
                    )
                })
                .child(
                    div()
                        .mt(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(18.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .text_size(px(12.))
                                .text_color(theme::text().opacity(0.68))
                                .child(Icon::new(IconName::Heart).size(px(13.)))
                                .child(format_count(comment.liked_count as usize)),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme::text().opacity(0.68))
                                .child(comment.source.display_name()),
                        ),
                ),
        )
        .into_any_element()
}

fn sheet_button(
    id: &'static str,
    label: &'static str,
    primary: bool,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .h(px(36.))
        .px(px(20.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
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

fn relative_time(time_ms: u64) -> String {
    if time_ms == 0 {
        return "时间未知".into();
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(time_ms);
    if now <= time_ms {
        return "刚刚".into();
    }
    let minutes = (now - time_ms) / 60_000;
    match minutes {
        0 => "刚刚".into(),
        1..=59 => format!("{minutes} 分钟前"),
        60..=1439 => format!("{} 小时前", minutes / 60),
        _ => format!("{} 天前", minutes / 1440),
    }
}
