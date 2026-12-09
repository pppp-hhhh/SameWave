//! 歌手详情。

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, px};
use music_core::Album;
use std::sync::Arc;

use crate::app::DesktopApp;
use crate::components::{empty_state, error_banner, loading_block, pill, platform_dots};
use crate::model::LoadStatus;
use crate::pages::{back_button, page_scroll, section_header, track_menu, track_menu_env};
use crate::theme;

impl DesktopApp {
    pub fn page_artist(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let summary = self.state.artist_view.summary.clone();
        let hot = Arc::clone(&self.state.artist_view.hot_songs);
        let detail = self.state.artist_view.detail.as_ref();
        let followed = detail.is_some_and(|detail| detail.followed);
        let music_count = detail.and_then(|detail| detail.music_count);
        let album_count = detail.and_then(|detail| detail.album_count);
        let mv_count = detail.and_then(|detail| detail.mv_count);
        let albums = detail
            .map(|detail| detail.albums.clone())
            .unwrap_or_default();
        let status = self.state.artist_view.status;
        let error = self.state.artist_view.error.clone();
        let current_key = self.current_track().map(|track| track.key());

        let Some(summary) = summary else {
            return page_scroll("page-artist")
                .child(empty_state(
                    IconName::UserRound,
                    "还没有打开歌手",
                    "从搜索结果或专辑里打开一位歌手。",
                ))
                .into_any_element();
        };

        let queue = Arc::clone(&hot);
        let menu_env = track_menu_env(self);
        let first = hot.first().cloned();
        let all = Arc::clone(&hot);
        let stats = format!(
            "{} 首单曲 · {} 张专辑 · {} 个 MV",
            music_count.map_or("-".into(), |n| n.to_string()),
            album_count.map_or("-".into(), |n| n.to_string()),
            mv_count.map_or("-".into(), |n| n.to_string()),
        );

        let mut page = page_scroll("page-artist");
        page = page.child(div().mt(px(18.)).child(back_button(cx)));
        page = page.child(
            div()
                .mt(px(24.))
                .flex()
                .items_center()
                .gap(px(20.))
                .child(crate::components::cover::round_cover(
                    summary.cover_url.as_deref(),
                    &format!("artist-{}", summary.artist_id),
                    &summary.name,
                    108.,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme::text_3())
                                .child(format!("歌手 · {}", summary.source.display_name())),
                        )
                        .child(
                            div()
                                .text_size(px(44.))
                                .line_height(px(48.))
                                .font_weight(FontWeight::BOLD)
                                .child(summary.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme::text_3())
                                .child(stats),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            pill()
                                .id("artist-play")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(track) = first.clone() {
                                        this.play_from_list(track, all.to_vec(), cx);
                                    }
                                }))
                                .child(Icon::new(IconName::Play).size(px(14.)))
                                .child("播放"),
                        )
                        .child(
                            div()
                                .h(px(36.))
                                .px(px(14.))
                                .rounded_full()
                                .bg(theme::surface_2())
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_size(px(13.))
                                .text_color(theme::text_2())
                                .child(
                                    Icon::new(if followed {
                                        IconName::Check
                                    } else {
                                        IconName::Plus
                                    })
                                    .size(px(13.)),
                                )
                                .child(if followed { "已关注" } else { "关注" }),
                        ),
                ),
        );

        if let Some(error) = error {
            page = page.child(error_banner(error));
        }
        if !albums.is_empty() {
            page = page.child(section_header("最新发布", div()));
            if let Some(album) = albums.first() {
                page = page.child(latest_album(album, cx));
            }
        }

        page = page.child(section_header(
            "热门曲目",
            div()
                .text_size(px(13.))
                .text_color(theme::text_3())
                .child(format!("{} 首", hot.len())),
        ));
        if matches!(status, LoadStatus::Loading) && hot.is_empty() {
            page = page.child(loading_block("正在获取歌手热门曲目"));
        } else if hot.is_empty() {
            page = page.child(empty_state(
                IconName::Music,
                "没有热门曲目",
                "平台未返回这位歌手的歌曲列表。",
            ));
        } else {
            let mut list = div().w_full().flex().flex_col().gap(px(2.));
            for (index, track) in hot.iter().enumerate() {
                let playing = current_key.as_deref() == Some(track.key().as_str());
                let click_track = track.clone();
                let click_queue = Arc::clone(&queue);
                let menu = track_menu(track.clone(), Arc::clone(&queue), None, None, &menu_env);
                list = list.child(
                    div()
                        .h(px(56.))
                        .px(px(10.))
                        .rounded(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .bg(if playing {
                            theme::surface_2()
                        } else {
                            theme::bg()
                        })
                        .hover(|style| style.bg(theme::surface()))
                        .cursor_pointer()
                        .id(format!("artist-hot-{index}-{}", track.key()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.play_from_list(click_track.clone(), click_queue.to_vec(), cx);
                        }))
                        .context_menu(menu)
                        .child(
                            div()
                                .w(px(28.))
                                .flex_none()
                                .text_center()
                                .text_size(px(12.))
                                .text_color(theme::text_3())
                                .child(if playing {
                                    "▶".to_string()
                                } else {
                                    format!("{}", index + 1)
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(crate::components::row::song_identity(&track, 36.)),
                        )
                        .child(div().w(px(110.)).flex_none().child(platform_dots(
                            match track.source {
                                music_core::PlatformId::Netease => [true, false, false],
                                music_core::PlatformId::Kugou => [false, true, false],
                                music_core::PlatformId::QQ => [false, false, true],
                                music_core::PlatformId::Local => [false, false, false],
                            },
                        )))
                        .child(
                            div()
                                .w(px(60.))
                                .flex_none()
                                .text_right()
                                .text_size(px(13.))
                                .text_color(theme::text_3())
                                .child(crate::components::format_duration(track.duration_secs)),
                        ),
                );
            }
            page = page.child(list);
        }

        if !albums.is_empty() {
            page = page.child(section_header(
                "专辑",
                div()
                    .text_size(px(13.))
                    .text_color(theme::text_3())
                    .child(format!("{} 张", albums.len())),
            ));
            page = page.child(
                div()
                    .w_full()
                    .grid()
                    .grid_cols(6)
                    .gap(px(16.))
                    .children(albums.iter().take(12).map(|album| album_tile(album, cx))),
            );
        }

        page.into_any_element()
    }
}

fn latest_album(album: &Album, cx: &mut Context<DesktopApp>) -> AnyElement {
    let click = album.clone();
    let cover_seed = format!("album-{}", album.album_id);
    div()
        .w_full()
        .max_w(px(520.))
        .h(px(96.))
        .rounded(px(theme::R_LG))
        .bg(theme::surface())
        .p(px(14.))
        .flex()
        .items_center()
        .gap(px(14.))
        .cursor_pointer()
        .hover(|style| style.bg(theme::surface_2()))
        .id(format!("artist-latest-{}", album.album_id))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.play_album(click.clone(), cx);
        }))
        .child(crate::components::cover::cover(
            album.cover_url.as_deref(),
            &cover_seed,
            &album.title,
            68.,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::text_3())
                        .child("专辑"),
                )
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::BOLD)
                        .text_ellipsis()
                        .child(album.title.clone()),
                )
                .child(
                    div()
                        .mt(px(2.))
                        .text_size(px(13.))
                        .text_color(theme::text_3())
                        .child(format!(
                            "{} 首 · {}",
                            album.song_count.unwrap_or(0),
                            album.source.display_name()
                        )),
                ),
        )
        .child(
            div()
                .size(px(40.))
                .flex_none()
                .rounded_full()
                .bg(theme::surface_2())
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(IconName::Play).size(px(15.))),
        )
        .into_any_element()
}

fn album_tile(album: &Album, cx: &mut Context<DesktopApp>) -> AnyElement {
    let click = album.clone();
    let cover_seed = format!("album-{}", album.album_id);
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(8.))
        .cursor_pointer()
        .hover(|style| style.opacity(0.86))
        .id(format!("artist-album-{}:{}", album.source, album.album_id))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.play_album(click.clone(), cx);
        }))
        .child(crate::components::cover::cover(
            album.cover_url.as_deref(),
            &cover_seed,
            &album.title,
            166.,
        ))
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_ellipsis()
                .child(album.title.clone()),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme::text_3())
                .text_ellipsis()
                .child(album.source.display_name().to_string()),
        )
        .into_any_element()
}
