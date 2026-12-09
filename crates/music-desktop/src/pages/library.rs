//! 我的音乐库：喜欢列表、三平台歌单与可用分类入口。
//!
//! 歌单归属优先使用平台返回的创建者：创建者为当前账号或“我”时归入
//! “我创建的”，其余归入“我收藏的”。没有创建者信息的平台仍会出现在
//! “全部”中，不在界面上臆造额外归属。

use std::collections::HashSet;

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, Window, div, px,
};
use music_core::{PlatformId, PlatformStatus, Playlist};

use crate::app::DesktopApp;
use crate::components::{empty_state, error_banner, format_count, loading_block};
use crate::model::{
    FollowedArtists, LibraryTab, LikedCollection, LoadStatus, Page, PlaylistEditor,
    PlaylistEditorMode, PlaylistFilter,
};
use crate::pages::{greet, page_scroll, playlist_tile, section_header};
use crate::theme;

impl DesktopApp {
    pub fn page_library(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let playlists = self.state.library_view.playlists.clone();
        let liked = self.state.library_view.liked.clone();
        let errors = self.state.library_view.errors.clone();
        let status = self.state.library_view.status;
        let tab = self.state.library_view.tab;
        let filter = self.state.library_view.filter;
        let account = self.account_name();
        let total = playlists.len();
        let liked_total: usize = liked.iter().map(|item| item.tracks.len()).sum();

        let mut page = page_scroll("page-library");
        let _ = liked_total;
        page = page.child(greet("", "音乐库"));

        page = page.child(div().w_full().grid().grid_cols(3).gap(px(16.)).children(
            PlatformId::all().into_iter().map(|platform| {
                account_tile(
                    platform,
                    &playlists,
                    &liked,
                    self.session_status(platform),
                    cx,
                )
            }),
        ));

        page = page.child(
            div()
                .w_full()
                .mt(px(22.))
                .mb(px(4.))
                .flex()
                .items_center()
                .gap(px(8.))
                .children(LibraryTab::all().into_iter().map(|item| {
                    let active = tab == item;
                    div()
                        .h(px(36.))
                        .px(px(15.))
                        .rounded_full()
                        .bg(if active {
                            theme::text()
                        } else {
                            theme::surface()
                        })
                        .text_color(if active { theme::bg() } else { theme::text_2() })
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .cursor_pointer()
                        .hover(move |style| {
                            if active {
                                style.opacity(0.9)
                            } else {
                                style.bg(theme::surface_2()).text_color(theme::text())
                            }
                        })
                        .id(format!("library-tab-{}", item.label()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.library_view.tab = item;
                            cx.notify();
                        }))
                        .child(item.label())
                        .when(item == LibraryTab::Playlists, |button| {
                            button.child(
                                div()
                                    .text_size(px(11.))
                                    .opacity(0.72)
                                    .child(format_count(total)),
                            )
                        })
                })),
        );

        if !errors.is_empty() {
            page = page.child(div().mt(px(12.)).child(error_banner(errors.join("；"))));
        }

        match tab {
            LibraryTab::Playlists => {
                page = self.library_liked_section(page, &liked, status, cx);
                page = self.library_playlists_section(
                    page,
                    &playlists,
                    status,
                    filter,
                    account.as_deref(),
                    cx,
                );
            }
            LibraryTab::Albums => {
                page = page.child(unsupported_library(
                    IconName::Disc3,
                    "专辑",
                    "三个平台当前都只提供专辑曲目，没有“我的专辑收藏”批量列表接口。",
                    "可以从搜索、歌手页或歌曲右键菜单把整张专辑载入播放队列。",
                    cx,
                ));
            }
            LibraryTab::Artists => {
                let artists = self.state.library_view.followed_artists.clone();
                page = self.library_artists_section(page, &artists, cx);
            }
            LibraryTab::Mvs => {
                page = page.child(unsupported_library(
                    IconName::Video,
                    "MV",
                    "MV 现在已支持详情与播放直链，入口来自搜索结果；平台没有返回“我的 MV 收藏”列表。",
                    "到搜索页切换到 MV 分类，打开后可以查看清晰度并交给系统播放器。",
                    cx,
                ));
            }
            LibraryTab::Cloud => {
                let cloud = self.state.library_view.cloud.clone();
                page = self.library_track_collection_section(page, "云盘", "cloud", &cloud, cx);
            }
            LibraryTab::History => {
                let history = self.state.library_view.history.clone();
                page = self.library_track_collection_section(
                    page,
                    "听歌历史",
                    "history",
                    &history,
                    cx,
                );
            }
        }

        page.into_any_element()
    }

    fn library_liked_section(
        &mut self,
        mut page: gpui_kit::Stateful<gpui_kit::Div>,
        liked: &[LikedCollection],
        status: LoadStatus,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let total: usize = liked.iter().map(|item| item.tracks.len()).sum();
        page = page.child(section_header(
            "喜欢的音乐",
            div()
                .text_size(px(13.))
                .text_color(theme::text_3())
                .child(if total > 0 {
                    format!("{} 首 · 三个平台分开读取", format_count(total))
                } else {
                    "红心歌曲会在这里汇总".into()
                }),
        ));

        if matches!(status, LoadStatus::Loading) && total == 0 {
            page = page.child(loading_block("正在读取三个平台的喜欢列表"));
            return page;
        }

        page = page.child(div().w_full().grid().grid_cols(3).gap(px(16.)).children(
            PlatformId::all().into_iter().map(|platform| {
                let collection = liked.iter().find(|item| item.platform == platform);
                liked_card(platform, collection, self.session_status(platform), cx)
            }),
        ));
        page
    }

    fn library_playlists_section(
        &mut self,
        mut page: gpui_kit::Stateful<gpui_kit::Div>,
        playlists: &[Playlist],
        status: LoadStatus,
        filter: PlaylistFilter,
        account: Option<&str>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        page = page.child(
            div()
                .w_full()
                .mt(px(34.))
                .mb(px(14.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(21.))
                        .font_weight(FontWeight::BOLD)
                        .child("我的歌单"),
                )
                .child(div().flex_1())
                .children(PlaylistFilter::all().into_iter().map(|item| {
                    let active = filter == item;
                    div()
                        .h(px(32.))
                        .px(px(13.))
                        .rounded_full()
                        .bg(if active {
                            theme::surface_3()
                        } else {
                            theme::surface()
                        })
                        .text_color(if active {
                            theme::text()
                        } else {
                            theme::text_3()
                        })
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|style| style.bg(theme::surface_2()).text_color(theme::text()))
                        .id(format!("library-filter-{}", item.label()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.library_view.filter = item;
                            cx.notify();
                        }))
                        .child(item.label())
                }))
                .child(
                    div()
                        .ml(px(6.))
                        .h(px(32.))
                        .px(px(14.))
                        .rounded_full()
                        .bg(theme::text())
                        .text_color(theme::bg())
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .cursor_pointer()
                        .hover(|style| style.opacity(0.9))
                        .id("library-create-playlist")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_create_playlist(window, cx);
                        }))
                        .child(Icon::new(IconName::Plus).size(px(13.)))
                        .child("新建歌单"),
                ),
        );

        if matches!(status, LoadStatus::Loading) && playlists.is_empty() {
            page = page.child(loading_block("正在读取三个平台的歌单"));
        }

        for platform in PlatformId::all() {
            let mut items: Vec<Playlist> = playlists
                .iter()
                .filter(|playlist| playlist.source == platform)
                .filter(|playlist| filter.matches(playlist_is_created(playlist, account)))
                .cloned()
                .collect();
            items.sort_by(|left, right| {
                playlist_is_created(right, account)
                    .cmp(&playlist_is_created(left, account))
                    .then_with(|| left.title.cmp(&right.title))
            });
            let expanded = self.state.library_view.expanded.contains(&platform);
            let visible = if expanded {
                items.len()
            } else {
                items.len().min(12)
            };

            page = page.child(section_header(
                platform.display_name(),
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(theme::text_3())
                            .child(format!("{} 个", items.len())),
                    )
                    .when(items.len() > 12, |row| {
                        row.child(
                            div()
                                .h(px(30.))
                                .px(px(11.))
                                .rounded_full()
                                .bg(theme::surface())
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text_2())
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .hover(|style| {
                                    style.bg(theme::surface_2()).text_color(theme::text())
                                })
                                .id(format!("library-expand-{platform}"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.state.library_view.expanded.remove(&platform) {
                                        this.state.library_view.expanded.insert(platform);
                                    }
                                    cx.notify();
                                }))
                                .child(if expanded { "收起" } else { "查看全部" }),
                        )
                    })
                    .child(
                        div()
                            .size(px(9.))
                            .rounded(px(3.))
                            .bg(theme::platform_color(platform)),
                    ),
            ));
            if items.is_empty() {
                page = page.child(
                    div()
                        .w_full()
                        .rounded(px(theme::R_MD))
                        .bg(theme::surface())
                        .px(px(16.))
                        .py(px(18.))
                        .text_size(px(13.))
                        .text_color(theme::text_3())
                        .child(match self.session_status(platform) {
                            Some(status) if status.is_logged_in() => {
                                if filter == PlaylistFilter::All {
                                    "账号可读，但平台没有返回歌单".to_string()
                                } else {
                                    format!("没有「{}」的歌单", filter.label())
                                }
                            }
                            _ => "登录后同步这个平台的歌单".to_string(),
                        }),
                );
            } else {
                page = page.child(
                    div().w_full().grid().grid_cols(6).gap(px(16.)).children(
                        items
                            .iter()
                            .take(visible)
                            .map(|playlist| playlist_tile(playlist, 166., cx)),
                    ),
                );
            }
        }

        if playlists.is_empty() && matches!(status, LoadStatus::Ready) {
            page = page.child(div().mt(px(24.)).child(empty_state(
                IconName::Library,
                "还没有同步到歌单",
                "登录网易云、酷狗或 QQ 音乐后，这里会显示你自己的歌单；也可以先播放本地音乐。",
            )));
        }
        page
    }

    fn library_track_collection_section(
        &mut self,
        mut page: gpui_kit::Stateful<gpui_kit::Div>,
        title: &str,
        kind: &'static str,
        collections: &[LikedCollection],
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let total: usize = collections.iter().map(|item| item.tracks.len()).sum();
        page = page.child(section_header(
            title,
            div()
                .text_size(px(13.))
                .text_color(theme::text_3())
                .child(format!("{} 首 · 来自支持该能力的平台", format_count(total))),
        ));
        if collections.is_empty() {
            page = page.child(unsupported_library(
                if kind == "cloud" {
                    IconName::Cloud
                } else {
                    IconName::Clock
                },
                title,
                "当前登录的平台里没有支持这个列表的统一接口。",
                "酷狗账号登录后会通过真实用户接口读取；网易云与 QQ 目前未接入。",
                cx,
            ));
        } else {
            page = page.child(div().w_full().grid().grid_cols(3).gap(px(16.)).children(
                collections.iter().map(|collection| {
                    track_collection_card(collection.platform, title, kind, collection, cx)
                }),
            ));
        }
        page
    }

    fn library_artists_section(
        &mut self,
        mut page: gpui_kit::Stateful<gpui_kit::Div>,
        collections: &[FollowedArtists],
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let total: usize = collections.iter().map(|item| item.artists.len()).sum();
        page = page.child(section_header(
            "关注的歌手",
            div()
                .text_size(px(13.))
                .text_color(theme::text_3())
                .child(format!("{} 位 · 来自支持该能力的平台", total)),
        ));
        if collections.is_empty() {
            page = page.child(unsupported_library(
                IconName::UserRound,
                "歌手",
                "当前登录的平台里没有支持“关注歌手”统一列表的接口。",
                "酷狗账号登录后会通过真实关注列表读取；网易云与 QQ 目前未接入。",
                cx,
            ));
        } else {
            for collection in collections {
                page = page.child(section_header(
                    collection.platform.display_name(),
                    div()
                        .text_size(px(12.))
                        .text_color(theme::text_3())
                        .child(format!("{} 位", collection.artists.len())),
                ));
                if let Some(error) = &collection.error {
                    page = page.child(error_banner(error.clone()));
                }
                page = page.child(div().w_full().grid().grid_cols(6).gap(px(14.)).children(
                    collection.artists.iter().cloned().map(|artist| {
                        let open = artist.clone();
                        div()
                            .rounded(px(theme::R_LG))
                            .bg(theme::surface())
                            .p(px(10.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.))
                            .cursor_pointer()
                            .hover(|style| style.bg(theme::surface_2()))
                            .id(format!(
                                "library-artist-{}-{}",
                                artist.source, artist.artist_id
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_artist(open.clone(), cx);
                            }))
                            .child(crate::components::cover::round_cover(
                                artist.cover_url.as_deref(),
                                &format!("artist-{}", artist.artist_id),
                                &artist.name,
                                92.,
                            ))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_ellipsis()
                                    .child(artist.name),
                            )
                    }),
                ));
            }
        }
        page
    }

    pub fn refresh_library(&mut self, cx: &mut Context<Self>) {
        self.state.library_view.status = LoadStatus::Loading;
        self.state.library_view.liked_status = LoadStatus::Loading;
        let platforms = std::sync::Arc::clone(&self.platforms);
        let order = self.config.platform_order.clone();
        let handle = self.spawn_network(async move {
            let mut playlists = Vec::new();
            let mut liked = Vec::new();
            let mut liked_ids = Vec::new();
            let mut history = Vec::new();
            let mut cloud = Vec::new();
            let mut followed_artists = Vec::new();
            let mut errors = Vec::new();
            for id in order {
                let Some(platform) = platforms.get(&id) else {
                    continue;
                };
                let capabilities = platform.capabilities();
                let liked_ids_future = async {
                    if capabilities.liked_songs {
                        platform
                            .liked_song_ids()
                            .await
                            .map_err(|error| error.to_string())
                    } else {
                        Err("平台未接入喜欢列表".to_string())
                    }
                };
                let (playlist_result, liked_result, liked_ids_result) = tokio::join!(
                    platform.my_playlists(None, 0),
                    platform.liked_songs(0, 500),
                    liked_ids_future
                );
                match playlist_result {
                    Ok(mut items) => playlists.append(&mut items),
                    Err(error) => errors.push(format!("{} 歌单: {error}", id.display_name())),
                }
                match liked_result {
                    Ok(tracks) => liked.push(LikedCollection {
                        platform: id,
                        tracks: std::sync::Arc::from(tracks),
                        error: None,
                    }),
                    Err(error) => liked.push(LikedCollection {
                        platform: id,
                        tracks: std::sync::Arc::from([]),
                        error: Some(error.to_string()),
                    }),
                }
                if let Ok(ids) = liked_ids_result {
                    liked_ids.push((id, ids));
                }
                if capabilities.listening_history {
                    match platform.listening_history(120).await {
                        Ok(tracks) => history.push(LikedCollection {
                            platform: id,
                            tracks: std::sync::Arc::from(tracks),
                            error: None,
                        }),
                        Err(error) => history.push(LikedCollection {
                            platform: id,
                            tracks: std::sync::Arc::from([]),
                            error: Some(error.to_string()),
                        }),
                    }
                }
                if capabilities.cloud_tracks {
                    match platform.cloud_tracks(120).await {
                        Ok(tracks) => cloud.push(LikedCollection {
                            platform: id,
                            tracks: std::sync::Arc::from(tracks),
                            error: None,
                        }),
                        Err(error) => cloud.push(LikedCollection {
                            platform: id,
                            tracks: std::sync::Arc::from([]),
                            error: Some(error.to_string()),
                        }),
                    }
                }
                if capabilities.followed_artists {
                    match platform.followed_artists(1).await {
                        Ok((artists, _)) => followed_artists.push(FollowedArtists {
                            platform: id,
                            artists: std::sync::Arc::from(artists),
                            error: None,
                        }),
                        Err(error) => followed_artists.push(FollowedArtists {
                            platform: id,
                            artists: std::sync::Arc::from([]),
                            error: Some(error.to_string()),
                        }),
                    }
                }
            }
            liked.sort_by_key(|item| {
                PlatformId::all()
                    .iter()
                    .position(|platform| *platform == item.platform)
                    .unwrap_or(usize::MAX)
            });
            let mut seen = HashSet::new();
            playlists
                .retain(|playlist| seen.insert((playlist.source, playlist.playlist_id.clone())));
            (
                playlists,
                liked,
                liked_ids,
                history,
                cloud,
                followed_artists,
                errors,
            )
        });
        let task = cx.spawn(async move |this, cx| {
            let (playlists, liked, liked_ids, history, cloud, followed_artists, errors) =
                handle.await.unwrap_or_else(|error| {
                    (
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                        vec![error.to_string()],
                    )
                });
            let _ = this.update(cx, |app, cx| {
                app.state.library_view.playlists = std::sync::Arc::from(playlists);
                app.state.library_view.liked = std::sync::Arc::from(liked);
                // 红心状态以平台返回的完整喜欢列表为准，而不是启动时为空的内存集合。
                app.state.liked_keys = std::sync::Arc::new(liked_keys_from(&liked_ids));
                app.state.library_view.history = std::sync::Arc::from(history);
                app.state.library_view.cloud = std::sync::Arc::from(cloud);
                app.state.library_view.followed_artists = std::sync::Arc::from(followed_artists);
                app.state.library_view.errors = errors;
                app.state.library_view.status = LoadStatus::Ready;
                app.state.library_view.liked_status = LoadStatus::Ready;
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    pub fn open_liked_collection(&mut self, platform: PlatformId, cx: &mut Context<Self>) {
        let Some(collection) = self
            .state
            .library_view
            .liked
            .iter()
            .find(|item| item.platform == platform)
        else {
            self.state.notice = Some("喜欢列表尚未加载".into());
            cx.notify();
            return;
        };
        if collection.tracks.is_empty() {
            self.state.notice = Some(
                collection
                    .error
                    .clone()
                    .unwrap_or_else(|| "这个平台没有返回喜欢的歌曲".into()),
            );
            cx.notify();
            return;
        }
        self.open_collection(
            "我喜欢的音乐",
            platform.display_name(),
            collection.tracks.clone(),
            cx,
        );
    }

    pub fn open_create_playlist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let platform = self
            .config
            .platform_order
            .iter()
            .copied()
            .find(|platform| {
                self.platforms
                    .get(platform)
                    .is_some_and(|adapter| adapter.capabilities().playlist_write)
                    && self
                        .session_status(*platform)
                        .is_some_and(PlatformStatus::is_logged_in)
            })
            .or_else(|| {
                self.config.platform_order.iter().copied().find(|platform| {
                    self.platforms
                        .get(platform)
                        .is_some_and(|adapter| adapter.capabilities().playlist_write)
                })
            })
            .unwrap_or(PlatformId::Netease);
        self.state.playlist_editor = Some(PlaylistEditor {
            mode: PlaylistEditorMode::Create,
            platform,
            playlist_id: None,
            playlist_title: String::new(),
            private: true,
            subscribed: false,
            busy: false,
            error: None,
        });
        let name = self.playlist_name_input.clone();
        let tags = self.playlist_tags_input.clone();
        let desc = self.playlist_desc_input.clone();
        name.update(cx, |state, cx| state.set_value("", window, cx));
        tags.update(cx, |state, cx| state.set_value("", window, cx));
        desc.update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }

    pub(crate) fn session_status(&self, platform: PlatformId) -> Option<&PlatformStatus> {
        self.state
            .sessions
            .iter()
            .find(|session| session.platform == platform)
            .and_then(|session| session.status.as_ref().ok())
    }
}

impl LibraryTab {
    fn all() -> [Self; 6] {
        [
            Self::Playlists,
            Self::Albums,
            Self::Artists,
            Self::Mvs,
            Self::Cloud,
            Self::History,
        ]
    }
}

impl PlaylistFilter {
    fn all() -> [Self; 3] {
        [Self::All, Self::Created, Self::Subscribed]
    }
}

fn playlist_is_created(playlist: &Playlist, account: Option<&str>) -> bool {
    let Some(creator) = playlist
        .creator
        .as_deref()
        .map(str::trim)
        .filter(|creator| !creator.is_empty())
    else {
        return false;
    };
    creator == "我"
        || account.is_some_and(|account| {
            creator == account.trim() || creator.eq_ignore_ascii_case(account.trim())
        })
}

fn account_tile(
    platform: PlatformId,
    playlists: &[Playlist],
    liked: &[LikedCollection],
    status: Option<&PlatformStatus>,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    let count = playlists
        .iter()
        .filter(|playlist| playlist.source == platform)
        .count();
    let liked_count = liked
        .iter()
        .find(|item| item.platform == platform)
        .map_or(0, |item| item.tracks.len());
    let state = match status {
        Some(PlatformStatus::LoggedIn { account, vip }) => {
            if *vip {
                format!("{account} · VIP")
            } else {
                account.clone()
            }
        }
        Some(PlatformStatus::Expired) => "登录态已过期".into(),
        Some(PlatformStatus::LoggedOut) => "未登录".into(),
        None => "正在检查".into(),
    };
    div()
        .h(px(92.))
        .rounded(px(theme::R_LG))
        .bg(theme::surface())
        .p(px(16.))
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .size(px(38.))
                .flex_none()
                .rounded(px(10.))
                .bg(theme::platform_color(platform))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(14.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::bg())
                .child(theme::platform_short(platform)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(platform.display_name()),
                )
                .child(
                    div()
                        .mt(px(2.))
                        .text_size(px(12.))
                        .text_color(theme::text_3())
                        .text_ellipsis()
                        .child(state),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::BOLD)
                        .child(count.to_string()),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme::text_3())
                        .child(format!("歌单 · {liked_count} 喜欢")),
                ),
        )
        .child(
            div()
                .size(px(30.))
                .flex_none()
                .rounded_full()
                .bg(theme::surface_2())
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(theme::surface_3()))
                .id(format!("library-login-{platform}"))
                .on_click(cx.listener(|this, _, _, cx| this.go(Page::Login, cx)))
                .child(Icon::new(IconName::ChevronRight).size(px(14.))),
        )
        .into_any_element()
}

fn liked_card(
    platform: PlatformId,
    collection: Option<&LikedCollection>,
    status: Option<&PlatformStatus>,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    let tracks: std::sync::Arc<[music_core::Track]> = collection.map_or_else(
        || std::sync::Arc::from([]),
        |item| std::sync::Arc::clone(&item.tracks),
    );
    let error = collection.and_then(|item| item.error.clone());
    let count = tracks.len();
    let first = tracks.first().cloned();
    let queue = std::sync::Arc::clone(&tracks);
    let logged_in = status.is_some_and(PlatformStatus::is_logged_in);
    let cover_seed = format!("liked-{platform}");
    let cover_url = first.as_ref().and_then(|track| track.cover_url.as_deref());
    let message = if let Some(error) = error {
        error
    } else if count > 0 {
        format!("{} 首 · 真实红心列表", format_count(count))
    } else if logged_in {
        "当前账号还没有喜欢的歌曲".into()
    } else {
        "登录后读取你的红心歌曲".into()
    };
    let play_first = first.clone();
    let play_queue = std::sync::Arc::clone(&queue);
    let open_platform = platform;

    div()
        .h(px(168.))
        .w_full()
        .rounded(px(theme::R_LG))
        .bg(theme::surface())
        .p(px(14.))
        .flex()
        .gap(px(14.))
        .child(crate::components::cover::cover(
            cover_url,
            &cover_seed,
            "我喜欢的音乐",
            140.,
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
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .child(
                            div()
                                .size(px(8.))
                                .rounded(px(3.))
                                .bg(theme::platform_color(platform)),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme::text_3())
                                .child(platform.display_name()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(19.))
                        .font_weight(FontWeight::BOLD)
                        .child("我喜欢的音乐"),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .line_height(px(17.))
                        .text_color(theme::text_3())
                        .text_ellipsis()
                        .child(message),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .child(
                            div()
                                .h(px(30.))
                                .px(px(12.))
                                .rounded_full()
                                .bg(theme::text())
                                .text_color(theme::bg())
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .cursor_pointer()
                                .hover(|style| style.opacity(0.9))
                                .id(format!("liked-play-{platform}"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(track) = play_first.clone() {
                                        this.play_from_list(track, play_queue.to_vec(), cx);
                                    }
                                }))
                                .child(Icon::new(IconName::Play).size(px(12.)))
                                .child("播放"),
                        )
                        .child(
                            div()
                                .h(px(30.))
                                .px(px(12.))
                                .rounded_full()
                                .bg(theme::surface_2())
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text_2())
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .hover(|style| {
                                    style.bg(theme::surface_3()).text_color(theme::text())
                                })
                                .id(format!("liked-open-{platform}"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_liked_collection(open_platform, cx);
                                }))
                                .child("查看全部"),
                        ),
                ),
        )
        .into_any_element()
}

/// 把各平台返回的喜欢歌曲 id 拼成 `Track::key()` 形式的集合。
fn liked_keys_from(liked_ids: &[(PlatformId, Vec<String>)]) -> HashSet<String> {
    let mut keys = HashSet::new();
    for (platform, ids) in liked_ids {
        for id in ids {
            let id = id.trim();
            if !id.is_empty() {
                keys.insert(format!("{platform}:{id}"));
            }
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::liked_keys_from;
    use music_core::PlatformId;
    use std::collections::HashSet;

    #[test]
    fn liked_keys_use_platform_prefixed_track_keys() {
        let keys = liked_keys_from(&[
            (
                PlatformId::Netease,
                vec!["186016".into(), " 32987322 ".into()],
            ),
            (PlatformId::QQ, vec!["004Z8Ihr0JIu5s".into(), String::new()]),
        ]);
        assert_eq!(
            keys,
            HashSet::from([
                "netease:186016".to_string(),
                "netease:32987322".to_string(),
                "qq:004Z8Ihr0JIu5s".to_string(),
            ])
        );
    }
}

fn track_collection_card(
    platform: PlatformId,
    title: &str,
    kind: &'static str,
    collection: &LikedCollection,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    let tracks = std::sync::Arc::clone(&collection.tracks);
    let count = tracks.len();
    let first = tracks.first().cloned();
    let queue = std::sync::Arc::clone(&tracks);
    let open_tracks = std::sync::Arc::clone(&tracks);
    let cover_seed = format!("{kind}-{platform}");
    let cover_url = first.as_ref().and_then(|track| track.cover_url.clone());
    let message = collection
        .error
        .clone()
        .unwrap_or_else(|| format!("{} 首 · 真实账号数据", format_count(count)));
    let open_title = title.to_string();

    div()
        .h(px(154.))
        .w_full()
        .rounded(px(theme::R_LG))
        .bg(theme::surface())
        .p(px(14.))
        .flex()
        .gap(px(14.))
        .child(crate::components::cover::cover(
            cover_url.as_deref(),
            &cover_seed,
            title,
            126.,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::text_3())
                        .child(platform.display_name()),
                )
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::BOLD)
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .line_height(px(17.))
                        .text_color(theme::text_3())
                        .text_ellipsis()
                        .child(message),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .child(
                            div()
                                .h(px(29.))
                                .px(px(11.))
                                .rounded_full()
                                .bg(theme::text())
                                .text_color(theme::bg())
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .cursor_pointer()
                                .hover(|style| style.opacity(0.9))
                                .id(format!("{kind}-play-{platform}"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(track) = first.clone() {
                                        this.play_from_list(track, queue.to_vec(), cx);
                                    }
                                }))
                                .child(Icon::new(IconName::Play).size(px(11.)))
                                .child("播放"),
                        )
                        .child(
                            div()
                                .h(px(29.))
                                .px(px(11.))
                                .rounded_full()
                                .bg(theme::surface_2())
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text_2())
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .hover(|style| {
                                    style.bg(theme::surface_3()).text_color(theme::text())
                                })
                                .id(format!("{kind}-open-{platform}"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_collection(
                                        open_title.clone(),
                                        platform.display_name(),
                                        open_tracks.clone(),
                                        cx,
                                    );
                                }))
                                .child("查看全部"),
                        ),
                ),
        )
        .into_any_element()
}

fn unsupported_library(
    icon: IconName,
    title: &str,
    reason: &str,
    hint: &str,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    div()
        .w_full()
        .mt(px(28.))
        .rounded(px(theme::R_CARD))
        .bg(theme::surface())
        .p(px(24.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .size(px(48.))
                .rounded_full()
                .bg(theme::surface_2())
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::text_2())
                .child(Icon::new(icon).size(px(20.))),
        )
        .child(
            div()
                .text_size(px(18.))
                .font_weight(FontWeight::BOLD)
                .child(title.to_string()),
        )
        .child(
            div()
                .max_w(px(620.))
                .text_center()
                .text_size(px(13.))
                .line_height(px(21.))
                .text_color(theme::text_3())
                .child(reason.to_string()),
        )
        .child(
            div()
                .max_w(px(620.))
                .text_center()
                .text_size(px(12.))
                .line_height(px(19.))
                .text_color(theme::text_2())
                .child(hint.to_string()),
        )
        .child(
            div()
                .mt(px(4.))
                .h(px(32.))
                .px(px(14.))
                .rounded_full()
                .bg(theme::surface_2())
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text_2())
                .flex()
                .items_center()
                .cursor_pointer()
                .hover(|style| style.bg(theme::surface_3()).text_color(theme::text()))
                .id("library-unsupported-search")
                .on_click(cx.listener(|this, _, _, cx| this.go(Page::Search, cx)))
                .child("去搜索"),
        )
        .into_any_element()
}
