//! 正在播放、评论、队列与相似歌曲。
//!
//! 页面背景取自当前封面主色的压暗版本；歌词游标、评论、队列与相似歌曲
//! 全部读取真实状态，没有数据时给出明确空态。

mod comments;
mod heading;
pub(crate) mod lyrics;
mod queue;
mod similar;

use gpui_kit::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};
use music_core::Track;

use crate::app::DesktopApp;
use crate::model::NowTab;
use crate::theme;

use self::heading::{cover_panel, now_heading, now_tab_button};

impl DesktopApp {
    pub fn page_now_playing(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let track = self.current_track();
        let seed = track
            .as_ref()
            .map(Track::key)
            .unwrap_or_else(|| "empty".into());
        let tint = theme::tint_for_cover(self.state.now_artwork.color, &seed);
        let tab = self.state.now_tab;
        let wide = tab != NowTab::Now;
        let cover = cover_panel(
            track.as_ref(),
            &seed,
            &self.state.now_artwork,
            if wide { 330. } else { 460. },
            self.state.snapshot.state == music_player::play::PlaybackState::Playing,
        );
        let target = self.state.playback_view.target.clone();
        let availability = self.state.playback_view.availability.clone();

        let mut left = div()
            .w(px(if wide { 640. } else { 520. }))
            .flex_none()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .pr(px(24.))
            .child(now_heading(
                track.as_ref(),
                target.as_ref(),
                availability.as_ref(),
            ));

        left = left.child(match tab {
            NowTab::Now => self.lyric_panel.clone().into_any_element(),
            NowTab::Comments => self.now_comments(track.as_ref(), cx),
            NowTab::Queue => self.now_queue(cx),
            NowTab::Similar => self.now_similar(track.as_ref(), cx),
        });

        let stage = div()
            .flex_1()
            .min_h_0()
            .flex()
            .pt(px(18.))
            .pl(px(56.))
            .pr(px(36.))
            .pb(px(92.))
            .child(left)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(cover),
            );

        let mut root = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(theme::gradient(160., tint, theme::bg()))
            .text_color(theme::text())
            .flex()
            .flex_col()
            .child(
                div().w_full().flex().justify_center().pt(px(20.)).child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(now_tab_button(
                            NowTab::Now,
                            "正在播放",
                            tab == NowTab::Now,
                            cx.listener(|this, _, _, cx| {
                                this.set_now_tab(NowTab::Now, cx);
                            }),
                        ))
                        .child(now_tab_button(
                            NowTab::Comments,
                            "评论",
                            tab == NowTab::Comments,
                            cx.listener(|this, _, _, cx| {
                                this.set_now_tab(NowTab::Comments, cx);
                            }),
                        ))
                        .child(now_tab_button(
                            NowTab::Queue,
                            "队列",
                            tab == NowTab::Queue,
                            cx.listener(|this, _, _, cx| {
                                this.set_now_tab(NowTab::Queue, cx);
                            }),
                        ))
                        .child(now_tab_button(
                            NowTab::Similar,
                            "相似",
                            tab == NowTab::Similar,
                            cx.listener(|this, _, _, cx| {
                                this.set_now_tab(NowTab::Similar, cx);
                            }),
                        )),
                ),
            )
            .child(stage);

        if self.state.write_comment_open {
            root = root.child(self.write_comment_sheet(track.as_ref(), cx));
        }

        root.into_any_element()
    }
}
