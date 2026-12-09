//! 聚合搜索。

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, Window, div, px,
};
use music_core::{PlatformId, SearchCategory, SearchHit, Track};
use std::rc::Rc;
use std::sync::Arc;

use crate::app::{DesktopApp, search_hit_category};
use crate::components::{
    empty_state, error_banner, format_duration, loading_block, platform_dots, track_subtitle,
};
use crate::model::LoadStatus;
use crate::pages::{TrackMenuEnv, greet, track_menu, track_menu_env};
use crate::theme;

/// 顶部导航的顺序：综合在最前，其后按类型。
const NAV_CATEGORIES: [SearchCategory; 6] = [
    SearchCategory::Song,
    SearchCategory::Album,
    SearchCategory::Artist,
    SearchCategory::Playlist,
    SearchCategory::Mv,
    SearchCategory::Lyric,
];

/// 结果行统一高度；分页列表按它做虚拟滚动。
const RESULT_ROW_HEIGHT: f32 = 56.;

impl DesktopApp {
    pub fn page_search(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let status = self.state.search_view.status;
        let hits = self.state.search_view.hits.clone();
        let errors = self.state.search_view.errors.clone();
        let keyword = self.state.search_view.query.clone();
        let input_keyword = self.state.search_keyword.clone();
        let suggestions = self.state.search_view.suggestions.clone();
        let suggestions_for = self.state.search_view.suggestions_for.clone();
        let limit = self.state.search_view.limit;
        let exhausted = self.state.search_view.exhausted;
        let category = self.state.search_category;
        let multi_category = self.state.search_nav_all;
        let elapsed = self.state.search_view.elapsed_ms;
        let status_line = if elapsed > 0 {
            format!(
                "三个平台并发 · 用时 {:.2} 秒 · {} 条结果",
                elapsed as f32 / 1000.,
                hits.len()
            )
        } else {
            self.status_line()
        };

        // 页面本身不滚动：搜索框、导航栏固定在顶部，只有结果区滚动。
        let mut page = div()
            .id("page-search")
            .size_full()
            .px(px(32.))
            .pb(px(104.))
            .flex()
            .flex_col();
        page = page.child(greet(status_line, "搜索"));
        page = page.child(
            div()
                .w_full()
                .h(px(56.))
                .mb(px(18.))
                .px(px(22.))
                .rounded_full()
                .bg(theme::surface())
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    Icon::new(IconName::Search)
                        .size(px(20.))
                        .text_color(theme::text_3()),
                )
                .child(
                    Input::new(&self.search_input)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .cleanable(true)
                        .text_size(px(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex_1(),
                )
                .child(
                    div()
                        .flex_none()
                        .rounded(px(6.))
                        .bg(theme::surface_2())
                        .px(px(7.))
                        .py(px(3.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text_3())
                        .child("⌘K"),
                ),
        );

        // 已经有搜索结果时不再显示输入联想，避免它和结果区一起滚动。
        let showing_results =
            !keyword.trim().is_empty() && !hits.is_empty() && status != LoadStatus::Loading;
        if !showing_results
            && !input_keyword.trim().is_empty()
            && suggestions_for == input_keyword.trim()
            && !suggestions.is_empty()
        {
            page = page.child(
                div()
                    .w_full()
                    .mb(px(14.))
                    .rounded(px(theme::R_MD))
                    .bg(theme::surface())
                    .p(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .px(px(10.))
                            .py(px(5.))
                            .text_size(px(10.))
                            .text_color(theme::text_3())
                            .child("输入联想"),
                    )
                    .children(suggestions.iter().enumerate().map(|(index, suggestion)| {
                        let text = suggestion.clone();
                        div()
                            .h(px(34.))
                            .px(px(10.))
                            .rounded(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .text_size(px(13.))
                            .text_color(theme::text_2())
                            .cursor_pointer()
                            .hover(|style| style.bg(theme::surface_2()).text_color(theme::text()))
                            .id(format!("search-suggestion-{index}"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.apply_search_text(text.clone(), window, cx);
                            }))
                            .child(Icon::new(IconName::Search).size(px(13.)))
                            .child(suggestion.clone())
                    })),
            );
        }

        // 顶部导航：综合 + 各类型，点击切换成独立页面。
        page = page.child(
            div()
                .mb(px(20.))
                .flex()
                .gap(px(8.))
                .child(category_chip("综合", hits.len(), multi_category, None, cx))
                .children(NAV_CATEGORIES.into_iter().map(|value| {
                    let count = hits
                        .iter()
                        .filter(|hit| search_hit_category(hit) == Some(value))
                        .count();
                    let active = !multi_category && category == value;
                    category_chip(value.display_name(), count, active, Some(value), cx)
                })),
        );

        if !errors.is_empty() {
            page = page.child(div().mb(px(14.)).child(error_banner(errors.join("；"))));
        }

        if keyword.trim().is_empty() {
            page = page.child(
                div()
                    .w_full()
                    .rounded(px(theme::R_CARD))
                    .bg(theme::surface())
                    .child(
                        div()
                            .w_full()
                            .py(px(48.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(14.))
                            .child(
                                div()
                                    .text_size(px(17.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("搜索"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme::text_3())
                                    .child("按歌名、歌手或专辑搜索"),
                            )
                            .child(div().flex().gap(px(8.)).children(
                                ["晴天", "周杰伦", "叶惠美"].into_iter().map(|hint| {
                                    let text = hint.to_string();
                                    div()
                                        .h(px(34.))
                                        .px(px(14.))
                                        .rounded_full()
                                        .bg(theme::surface_2())
                                        .text_size(px(13.))
                                        .text_color(theme::text_2())
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .hover(|style| {
                                            style.bg(theme::surface_3()).text_color(theme::text())
                                        })
                                        .id(format!("search-hint-{hint}"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.apply_search_text(text.clone(), window, cx);
                                        }))
                                        .child(hint)
                                }),
                            )),
                    ),
            );
        } else if matches!(status, LoadStatus::Loading) && hits.is_empty() {
            page = page.child(loading_block("三个平台正在并发搜索"));
        } else if hits.is_empty() {
            page = page.child(empty_state(
                IconName::SearchX,
                "没有找到结果",
                "换一个关键词，或切换分类后再试。单个平台失败不会影响其他平台的结果。",
            ));
        } else {
            // 综合页展示全部；类型页只展示该类型，形成独立页面。
            let visible: Vec<SearchHit> = hits
                .iter()
                .filter(|hit| multi_category || search_hit_category(hit) == Some(category))
                .cloned()
                .collect();
            if visible.is_empty() {
                page = page.child(empty_state(
                    IconName::SearchX,
                    "这个类型没有结果",
                    "换一个关键词，或回到「综合」查看其他类型。",
                ));
            } else {
                let current_key = self.current_track().map(|track| track.key());
                let menu_env = track_menu_env(self);
                let track_hits = Arc::<[Track]>::from(
                    hits.iter()
                        .filter_map(|hit| match hit {
                            SearchHit::Track(track) => Some(track.clone()),
                            _ => None,
                        })
                        .collect::<Vec<_>>(),
                );
                let rows = Arc::<[SearchHit]>::from(visible);
                let item_sizes = Rc::new(vec![
                    gpui_kit::size(px(0.), px(RESULT_ROW_HEIGHT));
                    rows.len()
                ]);
                let menu_env = Arc::new(menu_env);
                let view = cx.entity();
                let list = gpui_kit::base::v_virtual_list(
                    view,
                    "search-result-list",
                    item_sizes,
                    move |_, range, _, cx| {
                        range
                            .map(|index| {
                                result_row(
                                    index,
                                    rows[index].clone(),
                                    Arc::clone(&rows),
                                    Arc::clone(&track_hits),
                                    current_key.clone(),
                                    &menu_env,
                                    cx,
                                )
                            })
                            .collect::<Vec<_>>()
                    },
                )
                .track_scroll(
                    self.list_scrolls
                        .entry("search-result-list")
                        .or_insert_with(gpui_kit::base::VirtualListScrollHandle::new),
                );
                page = page.child(div().flex_1().min_h_0().w_full().child(list));
            }
            page = page.child(category_footer(
                category,
                multi_category,
                limit,
                exhausted,
                status,
                cx,
            ));
        }

        page.into_any_element()
    }

    pub fn apply_search_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.state.search_keyword = text.clone();
        self.state.page = crate::model::Page::Search;
        // 点联想条目即视为确定查询：清掉联想，别再弹回来。
        self.search_suggest_seq = self.search_suggest_seq.wrapping_add(1);
        self.state.search_view.suggestions.clear();
        self.state.search_view.suggestions_for.clear();
        let _ = self.search_input.update(cx, |state, cx| {
            state.set_value(text.clone(), window, cx);
        });
        self.run_search(cx);
    }
}

/// 顶部导航项：`category = None` 表示「综合」。
fn category_chip(
    label: &str,
    count: usize,
    active: bool,
    category: Option<SearchCategory>,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    let id = format!("search-nav-{label}");
    div()
        .h(px(36.))
        .px(px(16.))
        .rounded_full()
        .flex()
        .items_center()
        .gap(px(5.))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .bg(if active {
            theme::text()
        } else {
            theme::surface()
        })
        .text_color(if active { theme::bg() } else { theme::text_2() })
        .cursor_pointer()
        .hover(move |style| {
            if active {
                style.opacity(0.9)
            } else {
                style.bg(theme::surface_2()).text_color(theme::text())
            }
        })
        .id(id)
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(category) = category {
                this.set_search_category(category, cx);
            } else {
                this.show_search_all(cx);
            }
        }))
        .child(label.to_string())
        .when(count > 0, |this| {
            this.child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .opacity(0.8)
                    .child(count.to_string()),
            )
        })
        .into_any_element()
}

/// 结果列表下方的状态与「加载更多」。
fn category_footer(
    category: SearchCategory,
    multi_category: bool,
    limit: usize,
    exhausted: bool,
    status: LoadStatus,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    div()
        .w_full()
        .mt(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme::text_3())
                .child(format!(
                    "{} · 当前每个平台上限 {limit} 条",
                    if multi_category {
                        "综合".to_string()
                    } else {
                        category.display_name().to_string()
                    }
                )),
        )
        .when(!exhausted, |row| {
            row.child(
                div()
                    .h(px(34.))
                    .px(px(16.))
                    .rounded_full()
                    .bg(theme::surface())
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::text_2())
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::surface_2()).text_color(theme::text()))
                    .id("search-load-more")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if multi_category {
                            this.load_more_search(cx);
                        } else {
                            this.request_search_category_if_empty(category, cx);
                        }
                    }))
                    .child(Icon::new(IconName::ChevronDown).size(px(13.)))
                    .child(if matches!(status, LoadStatus::Loading) {
                        "加载中…"
                    } else {
                        "加载更多"
                    }),
            )
        })
        .into_any_element()
}

/// 单条搜索结果；行型不同但高度统一，供虚拟列表使用。
fn result_row(
    _index: usize,
    hit: SearchHit,
    _rows: Arc<[SearchHit]>,
    track_hits: Arc<[Track]>,
    current_key: Option<String>,
    menu_env: &TrackMenuEnv,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    match &hit {
        SearchHit::Track(track) => {
            let found = platform_presence(track, &track_hits);
            SearchTrackRow::new(
                track.clone(),
                found,
                current_key.as_deref() == Some(track.key().as_str()),
                track_hits,
                menu_env,
                cx,
            )
        }
        SearchHit::Album(album) => search_hit_row(
            IconName::Disc3,
            &album.title,
            &album
                .artists
                .iter()
                .map(|a| a.name.clone())
                .collect::<Vec<_>>()
                .join("/"),
            album.source,
            hit.clone(),
            cx,
        ),
        SearchHit::Artist(artist) => search_hit_row(
            IconName::UserRound,
            &artist.name,
            "歌手",
            artist.source,
            hit.clone(),
            cx,
        ),
        SearchHit::Playlist(playlist) => search_hit_row(
            IconName::ListMusic,
            &playlist.title,
            &playlist.creator.clone().unwrap_or_else(|| "歌单".into()),
            playlist.source,
            hit.clone(),
            cx,
        ),
        SearchHit::Mv(mv) => search_hit_row(
            IconName::Video,
            &mv.title,
            &format!(
                "MV · {}",
                mv.artists
                    .iter()
                    .map(|a| a.name.clone())
                    .collect::<Vec<_>>()
                    .join("/")
            ),
            mv.source,
            hit.clone(),
            cx,
        ),
        SearchHit::Lyric(lyric) => search_hit_row(
            IconName::MessageSquareText,
            &lyric.title,
            lyric
                .snippet
                .as_deref()
                .unwrap_or("歌词命中 · 点击按歌名再搜"),
            lyric.source,
            hit.clone(),
            cx,
        ),
    }
}

struct SearchTrackRow;

impl SearchTrackRow {
    fn new(
        track: Track,
        found: [bool; 3],
        playing: bool,
        queue: Arc<[Track]>,
        menu_env: &TrackMenuEnv,
        cx: &mut Context<DesktopApp>,
    ) -> AnyElement {
        let click_track = track.clone();
        let click_queue = Arc::clone(&queue);
        let menu = track_menu(track.clone(), Arc::clone(&queue), None, None, menu_env);
        div()
            .h(px(56.))
            .w_full()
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
            .id(format!("search-track-{}", track.key()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.play_from_search(click_track.clone(), click_queue.to_vec(), cx);
            }))
            .context_menu(menu)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(crate::components::row::song_identity(&track, 36.)),
            )
            .child(
                div().w(px(220.)).flex_none().child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme::text_3())
                        .text_ellipsis()
                        .child(track_subtitle(&track)),
                ),
            )
            .child(div().w(px(110.)).flex_none().child(platform_dots(found)))
            .child(
                div()
                    .w(px(60.))
                    .flex_none()
                    .text_size(px(13.))
                    .text_color(theme::text_3())
                    .text_right()
                    .child(format_duration(track.duration_secs)),
            )
            .into_any_element()
    }
}

fn search_hit_row(
    icon: IconName,
    title: &str,
    subtitle: &str,
    source: PlatformId,
    hit: SearchHit,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    let (cover_url, cover_seed, round) = match &hit {
        SearchHit::Album(album) => (
            album.cover_url.clone(),
            format!("album-{}-{}", album.source, album.album_id),
            false,
        ),
        SearchHit::Artist(artist) => (
            artist.cover_url.clone(),
            format!("artist-{}-{}", artist.source, artist.artist_id),
            true,
        ),
        SearchHit::Playlist(playlist) => (
            playlist.cover_url.clone(),
            format!("playlist-{}-{}", playlist.source, playlist.playlist_id),
            false,
        ),
        SearchHit::Mv(mv) => (
            mv.cover_url.clone(),
            format!("mv-{}-{}", mv.source, mv.mv_id),
            false,
        ),
        SearchHit::Track(track) => (track.cover_url.clone(), track.key(), false),
        SearchHit::Lyric(_) => (None, title.to_string(), false),
    };
    let click_hit = hit.clone();
    div()
        .h(px(56.))
        .w_full()
        .px(px(10.))
        .rounded(px(12.))
        .flex()
        .items_center()
        .gap(px(12.))
        .hover(|style| style.bg(theme::surface()))
        .cursor_pointer()
        .id(format!("search-hit-{source}-{title}"))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_search_hit(click_hit.clone(), cx);
        }))
        .child(if let Some(url) = cover_url.as_deref() {
            if round {
                crate::components::cover::round_cover(Some(url), &cover_seed, title, 36.)
            } else {
                crate::components::cover::cover(Some(url), &cover_seed, title, 36.)
            }
        } else {
            div()
                .size(px(36.))
                .flex_none()
                .rounded(px(9.))
                .bg(theme::surface_2())
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::text_2())
                .child(Icon::new(icon).size(px(16.)))
                .into_any_element()
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_ellipsis()
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme::text_3())
                        .text_ellipsis()
                        .child(subtitle.to_string()),
                ),
        )
        .child(
            div()
                .w(px(110.))
                .flex_none()
                .child(platform_dots(match source {
                    PlatformId::Netease => [true, false, false],
                    PlatformId::Kugou => [false, true, false],
                    PlatformId::QQ => [false, false, true],
                    PlatformId::Local => [false, false, false],
                })),
        )
        .child(
            div()
                .w(px(60.))
                .flex_none()
                .flex()
                .justify_end()
                .text_color(theme::text_3())
                .child(Icon::new(IconName::ChevronRight).size(px(16.))),
        )
        .into_any_element()
}

fn platform_presence(track: &Track, tracks: &[Track]) -> [bool; 3] {
    let mut result = [false; 3];
    for candidate in tracks {
        if crate::pages::track_matches(track, candidate) {
            match candidate.source {
                PlatformId::Netease => result[0] = true,
                PlatformId::Kugou => result[1] = true,
                PlatformId::QQ => result[2] = true,
                PlatformId::Local => {}
            }
        }
    }
    result
}
