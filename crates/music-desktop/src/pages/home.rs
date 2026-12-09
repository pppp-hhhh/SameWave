//! 首页：每日推荐、漫游入口与推荐歌单。

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, px};
use music_core::{PlatformId, Track};
use std::sync::Arc;

use crate::app::DesktopApp;
use crate::components::{empty_state, loading_block, pill};
use crate::model::{DailyRecommendation, LoadStatus, Page};
use crate::pages::{
    TrackMenuEnv, greet, page_scroll, playlist_tile, section_header, track_menu, track_menu_env,
};
use crate::theme;

impl DesktopApp {
    pub fn page_home(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let account = self.account_name();
        let greeting = match account {
            Some(name) => format!("晚上好，{name}"),
            None => "晚上好".into(),
        };
        let recommended = self.state.home_view.recommended.clone();
        let status = self.state.home_view.status;
        let error = self.state.home_view.error.clone();
        let library_count = self.state.library_view.playlists.len();
        let local_count = self.local.len();
        let daily_tracks = self.state.home_view.daily_tracks();
        let hero_track = daily_tracks.first().cloned();
        let fm_tracks = self.state.home_view.fm_tracks.clone();
        let fm_track = fm_tracks.first().cloned();
        let daily_count = daily_tracks.len();
        let daily_summary = PlatformId::all()
            .into_iter()
            .map(|platform| {
                let count = self
                    .state
                    .home_view
                    .daily_for(platform)
                    .map_or(0, |daily| daily.tracks.len());
                format!(
                    "{} {count}",
                    platform.display_name().trim_end_matches("音乐")
                )
            })
            .collect::<Vec<_>>()
            .join(" · ");
        let status_line = self.status_line();
        let menu_env = track_menu_env(self);

        let mut page = page_scroll("page-home");
        page = page.child(greet("", greeting));

        page = page.child(
            div()
                .w_full()
                .grid()
                .grid_cols(2)
                .gap(px(16.))
                .child(hero_card(
                    "每天 6:00 更新",
                    "每日精选",
                    if daily_count > 0 {
                        format!(
                            "从《{}》开始 · {daily_summary}",
                            hero_track
                                .as_ref()
                                .map(|track| track.title.as_str())
                                .unwrap_or("")
                        )
                    } else if matches!(status, LoadStatus::Loading) {
                        "正在获取三个平台的每日推荐".into()
                    } else {
                        "登录平台后，分别加载每日推荐".into()
                    },
                    hero_track.clone(),
                    daily_tracks.clone(),
                    cx,
                ))
                .child(hero_card(
                    "私人漫游",
                    "三平台私人 FM",
                    if fm_tracks.is_empty() {
                        format!("{status_line} · 网易云未接入，酷狗/QQ 登录后可用")
                    } else {
                        format!(
                            "{} 首 · 从《{}》开始",
                            fm_tracks.len(),
                            fm_track
                                .as_ref()
                                .map(|track| track.title.as_str())
                                .unwrap_or("")
                        )
                    },
                    fm_track,
                    fm_tracks,
                    cx,
                )),
        );

        page = page.child(section_header("每日推荐", div()));
        page = page.child(div().w_full().grid().grid_cols(3).gap(px(16.)).children(
            PlatformId::all().into_iter().map(|platform| {
                daily_platform_card(
                    platform,
                    self.state.home_view.daily_for(platform),
                    status,
                    &menu_env,
                    cx,
                )
            }),
        ));

        page = page.child(
            div()
                .w_full()
                .grid()
                .grid_cols(3)
                .gap(px(16.))
                .mt(px(16.))
                .child(mini_card(
                    "library",
                    "音乐库",
                    &format!("三个平台 · {library_count} 个歌单"),
                    IconName::Library,
                    cx.listener(|this, _, _, cx| this.go(Page::Library, cx)),
                ))
                .child(mini_card(
                    "search",
                    "搜索发现",
                    "三个平台并发搜索",
                    IconName::Sparkles,
                    cx.listener(|this, _, _, cx| this.go(Page::Search, cx)),
                ))
                .child(mini_card(
                    "local",
                    "本地音乐",
                    &format!("已索引 · {local_count} 首"),
                    IconName::Disc3,
                    cx.listener(|this, _, _, cx| this.go(Page::Local, cx)),
                )),
        );

        if let Some(error) = error {
            page = page.child(
                div()
                    .mt(px(18.))
                    .child(crate::components::error_banner(error)),
            );
        }

        page = page.child(section_header(
            "为你推荐",
            div()
                .flex()
                .gap(px(8.))
                .child(round_icon(
                    IconName::ChevronLeft,
                    cx.listener(|this, _, _, cx| this.refresh_home(cx)),
                ))
                .child(round_icon(
                    IconName::ChevronRight,
                    cx.listener(|this, _, _, cx| this.refresh_home(cx)),
                )),
        ));

        match status {
            LoadStatus::Loading if recommended.is_empty() => {
                page = page.child(loading_block("正在加载推荐歌单"));
            }
            _ if recommended.is_empty() => {
                page = page.child(
                    div()
                        .w_full()
                        .rounded(px(theme::R_CARD))
                        .bg(theme::surface())
                        .child(empty_state(
                            IconName::Compass,
                            "还没有推荐歌单",
                            "登录任意平台后，这里会汇总网易云榜单、酷狗推荐和你的收藏。",
                        )),
                );
            }
            _ => {
                page = page.child(
                    div().w_full().grid().grid_cols(6).gap(px(16.)).children(
                        recommended
                            .iter()
                            .take(12)
                            .map(|playlist| playlist_tile(playlist, 166., cx)),
                    ),
                );
            }
        }

        page.into_any_element()
    }

    pub fn refresh_home(&mut self, cx: &mut Context<Self>) {
        self.state.home_view.status = LoadStatus::Loading;
        let platforms = std::sync::Arc::clone(&self.platforms);
        let handle = self.spawn_network(async move {
            let netease = platforms.get(&PlatformId::Netease);
            let kugou = platforms.get(&PlatformId::Kugou);
            let qq = platforms.get(&PlatformId::QQ);
            let (
                toplist,
                recommended,
                netease_daily,
                kugou_daily,
                qq_daily,
                netease_fm,
                kugou_fm,
                qq_fm,
            ) = tokio::join!(
                async {
                    match netease {
                        Some(platform) => platform.toplist().await.map_err(|e| e.to_string()),
                        None => Err("未注册网易云".into()),
                    }
                },
                async {
                    match kugou {
                        Some(platform) => platform
                            .recommended_playlists(10, 0)
                            .await
                            .map_err(|e| e.to_string()),
                        None => Err("未注册酷狗".into()),
                    }
                },
                async {
                    match netease {
                        Some(platform) => platform
                            .daily_recommendations(48)
                            .await
                            .map_err(|e| e.to_string()),
                        None => Err("未注册网易云".into()),
                    }
                },
                async {
                    match kugou {
                        Some(platform) => platform
                            .daily_recommendations(48)
                            .await
                            .map_err(|e| e.to_string()),
                        None => Err("未注册酷狗".into()),
                    }
                },
                async {
                    match qq {
                        Some(platform) => platform
                            .daily_recommendations(48)
                            .await
                            .map_err(|e| e.to_string()),
                        None => Err("未注册 QQ 音乐".into()),
                    }
                },
                async {
                    match netease {
                        Some(platform) => platform.personal_fm(30).await.map_err(|e| e.to_string()),
                        None => Err("未注册网易云".into()),
                    }
                },
                async {
                    match kugou {
                        Some(platform) => platform.personal_fm(30).await.map_err(|e| e.to_string()),
                        None => Err("未注册酷狗".into()),
                    }
                },
                async {
                    match qq {
                        Some(platform) => platform.personal_fm(30).await.map_err(|e| e.to_string()),
                        None => Err("未注册 QQ 音乐".into()),
                    }
                },
            );
            let mut playlists = Vec::new();
            let mut errors = Vec::new();
            match toplist {
                Ok(mut items) => playlists.append(&mut items),
                Err(error) => errors.push(error),
            }
            match recommended {
                Ok(mut items) => playlists.append(&mut items),
                Err(error) => errors.push(error),
            }
            use std::collections::HashSet;
            let mut seen_playlists = HashSet::new();
            playlists.retain(|playlist| {
                seen_playlists.insert((playlist.source, playlist.playlist_id.clone()))
            });
            let daily = vec![
                daily_bucket(PlatformId::Netease, netease_daily),
                daily_bucket(PlatformId::Kugou, kugou_daily),
                daily_bucket(PlatformId::QQ, qq_daily),
            ];
            let mut fm_tracks = Vec::new();
            for result in [netease_fm, kugou_fm, qq_fm] {
                if let Ok(mut tracks) = result {
                    fm_tracks.append(&mut tracks);
                }
            }
            let mut seen_fm = HashSet::new();
            fm_tracks.retain(|track| seen_fm.insert(track.key()));
            (playlists, daily, fm_tracks, errors)
        });
        let task = cx.spawn(async move |this, cx| {
            let (playlists, daily, fm_tracks, errors) = handle.await.unwrap_or_else(|error| {
                (Vec::new(), Vec::new(), Vec::new(), vec![error.to_string()])
            });
            let _ = this.update(cx, |app, cx| {
                app.state.home_view.recommended = playlists;
                app.state.home_view.daily = daily;
                app.state.home_view.fm_tracks = fm_tracks;
                app.state.home_view.error = (!errors.is_empty()).then(|| errors.join("；"));
                let has_daily = app
                    .state
                    .home_view
                    .daily
                    .iter()
                    .any(|daily| !daily.tracks.is_empty());
                app.state.home_view.status =
                    if app.state.home_view.recommended.is_empty() && !has_daily {
                        LoadStatus::Failed
                    } else {
                        LoadStatus::Ready
                    };
                cx.notify();
            });
        });
        self.tasks.push(task);
    }
}

fn daily_bucket(platform: PlatformId, result: Result<Vec<Track>, String>) -> DailyRecommendation {
    match result {
        Ok(tracks) => DailyRecommendation {
            platform,
            tracks,
            error: None,
        },
        Err(error) => DailyRecommendation {
            platform,
            tracks: Vec::new(),
            error: Some(error),
        },
    }
}

fn hero_card(
    kicker: &str,
    title: &str,
    subtitle: String,
    track: Option<Track>,
    queue: Vec<Track>,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    let has_track = track.is_some();
    let play_track = track.clone();
    let play_queue = queue.clone();
    let mut stack = div()
        .absolute()
        .right(px(-18.))
        .top(px(0.))
        .bottom(px(0.))
        .w(px(240.))
        .overflow_hidden();
    for (index, (right, top, size, alpha)) in [
        (108., 16., 118., 0.72),
        (56., 28., 124., 0.86),
        (-6., 22., 130., 1.0),
    ]
    .into_iter()
    .enumerate()
    {
        let item = queue.get(index);
        let seed = item
            .map(Track::key)
            .unwrap_or_else(|| format!("hero-{title}-{index}"));
        let item_title = item.map_or(title, |track| track.title.as_str());
        stack = stack.child(
            div()
                .absolute()
                .right(px(right))
                .top(px(top))
                .size(px(size))
                .opacity(alpha)
                .child(crate::components::cover::cover(
                    item.and_then(|track| track.cover_url.as_deref()),
                    &seed,
                    item_title,
                    size,
                )),
        );
    }

    div()
        .relative()
        .h(px(180.))
        .rounded(px(theme::R_CARD))
        .overflow_hidden()
        .bg(theme::surface())
        .px(px(24.))
        .py(px(22.))
        .flex()
        .items_center()
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(13.))
                        .text_color(theme::text_3())
                        .child(
                            Icon::new(if kicker.contains("漫游") {
                                IconName::AudioLines
                            } else {
                                IconName::Clock
                            })
                            .size(px(13.)),
                        )
                        .child(kicker.to_string()),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .text_size(px(28.))
                        .line_height(px(32.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::text())
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .mt(px(7.))
                        .max_w(px(360.))
                        .text_size(px(13.))
                        .text_color(theme::text_2())
                        .text_ellipsis()
                        .child(subtitle),
                )
                .child(
                    pill()
                        .mt(px(16.))
                        .w(px(104.))
                        .justify_center()
                        .id(format!("home-hero-play-{title}"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(track) = play_track.clone() {
                                this.play_from_list(track, play_queue.clone(), cx);
                            } else {
                                this.go(Page::Login, cx);
                            }
                        }))
                        .child(Icon::new(IconName::Play).size(px(14.)))
                        .child(if has_track { "播放" } else { "去登录" }),
                ),
        )
        .child(stack)
        .into_any_element()
}

fn daily_platform_card(
    platform: PlatformId,
    bucket: Option<&DailyRecommendation>,
    status: LoadStatus,
    menu_env: &TrackMenuEnv,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    let tracks = bucket.map_or_else(Vec::new, |daily| daily.tracks.clone());
    let error = bucket.and_then(|daily| daily.error.clone());
    let count = tracks.len();
    let queue = Arc::<[Track]>::from(tracks.clone());
    let first = tracks.first().cloned();
    let play_queue = tracks.clone();
    let view_tracks = tracks.clone();
    let view_open = !tracks.is_empty();
    let message = if let Some(error) = error {
        error
    } else if matches!(status, LoadStatus::Loading) && tracks.is_empty() {
        "正在加载每日推荐".into()
    } else if tracks.is_empty() {
        "登录对应平台后获取每日推荐".into()
    } else {
        format!("{} 首 · 每天更新", tracks.len())
    };

    let mut preview = div().flex().flex_col().gap(px(4.));
    if tracks.is_empty() {
        preview = preview.child(
            div()
                .h(px(116.))
                .w_full()
                .rounded(px(theme::R_MD))
                .bg(theme::surface_2())
                .px(px(14.))
                .flex()
                .items_center()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme::text_3())
                .child(message.clone()),
        );
    } else {
        for (index, track) in tracks.iter().take(3).enumerate() {
            let item = track.clone();
            let click_queue = Arc::clone(&queue);
            let menu = track_menu(track.clone(), Arc::clone(&queue), None, None, menu_env);
            preview = preview.child(
                div()
                    .h(px(38.))
                    .w_full()
                    .rounded(px(9.))
                    .px(px(7.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::surface_2()))
                    .id(format!("daily-track-{platform}-{index}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.play_from_list(item.clone(), click_queue.to_vec(), cx);
                    }))
                    .context_menu(menu)
                    .child(crate::components::cover::cover(
                        track.cover_url.as_deref(),
                        &track.key(),
                        &track.title,
                        28.,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_ellipsis()
                                    .child(track.title.clone()),
                            )
                            .child(
                                div()
                                    .mt(px(1.))
                                    .text_size(px(10.))
                                    .text_color(theme::text_3())
                                    .text_ellipsis()
                                    .child(track.artist_names()),
                            ),
                    ),
            );
        }
    }

    let play_button = if let Some(track) = first {
        pill()
            .id(format!("daily-play-{platform}"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.play_from_list(track.clone(), play_queue.clone(), cx);
            }))
            .child(Icon::new(IconName::Play).size(px(13.)))
            .child("播放")
            .into_any_element()
    } else {
        div()
            .h(px(34.))
            .rounded_full()
            .bg(theme::surface_2())
            .px(px(14.))
            .flex()
            .items_center()
            .text_size(px(12.))
            .text_color(theme::text_3())
            .child("暂无推荐")
            .into_any_element()
    };

    div()
        .h(px(236.))
        .w_full()
        .min_w_0()
        .rounded(px(theme::R_LG))
        .bg(theme::surface())
        .p(px(14.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .size(px(9.))
                        .rounded(px(3.))
                        .bg(theme::platform_color(platform)),
                )
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(platform.display_name()),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme::text_3())
                        .child(format!("{count} 首")),
                ),
        )
        .child(preview)
        .child(div().flex_1())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(11.))
                        .text_color(theme::text_3())
                        .text_ellipsis()
                        .child(message),
                )
                .when(view_open, |row| {
                    row.child(
                        div()
                            .h(px(30.))
                            .px(px(10.))
                            .rounded_full()
                            .bg(theme::surface_2())
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text_2())
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .hover(|style| style.bg(theme::surface_3()).text_color(theme::text()))
                            .id(format!("daily-open-all-{platform}"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_collection(
                                    "每日推荐",
                                    platform.display_name(),
                                    view_tracks.clone(),
                                    cx,
                                );
                            }))
                            .child("查看全部"),
                    )
                })
                .child(play_button),
        )
        .into_any_element()
}

fn mini_card(
    id: &'static str,
    title: &str,
    subtitle: &str,
    icon: IconName,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    let (from, to) = theme::cover_colors(title);
    let glyph = theme::cover_glyph(title);
    div()
        .h(px(72.))
        .rounded(px(theme::R_LG))
        .bg(theme::surface())
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(12.))
        .cursor_pointer()
        .hover(|style| style.bg(theme::surface_2()))
        .id(id)
        .on_click(handler)
        .child(
            div()
                .size(px(48.))
                .flex_none()
                .rounded(px(10.))
                .bg(theme::gradient(150., from, to))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text().opacity(0.86))
                .child(glyph),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_ellipsis()
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .mt(px(2.))
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .text_size(px(12.))
                        .text_color(theme::text_3())
                        .child(Icon::new(icon).size(px(12.)))
                        .child(subtitle.to_string()),
                ),
        )
        .child(
            div()
                .size(px(32.))
                .flex_none()
                .rounded_full()
                .bg(theme::surface_2())
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::text())
                .child(Icon::new(IconName::Play).size(px(13.))),
        )
        .into_any_element()
}

fn round_icon(
    icon: IconName,
    handler: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .size(px(34.))
        .rounded_full()
        .bg(theme::surface())
        .flex()
        .items_center()
        .justify_center()
        .text_color(theme::text_2())
        .cursor_pointer()
        .hover(|style| style.bg(theme::surface_2()).text_color(theme::text()))
        .id(format!("home-round-{icon:?}"))
        .on_click(handler)
        .child(Icon::new(icon).size(px(16.)))
        .into_any_element()
}
