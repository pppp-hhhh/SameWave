//! 设计稿中各个页面。

pub mod artist;
pub mod collection;
pub mod discover;
pub mod home;
pub mod library;
pub mod local;
pub mod login;
pub mod mv;
pub mod nowplaying;
pub mod playlist;
pub mod playlist_editor;
pub mod search;
pub mod settings;

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenu};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, Window, div, px,
};
use music_core::{PlatformId, Playlist, Track};
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use crate::actions::{TrackAction, TrackCommand};
use crate::app::DesktopApp;
use crate::components::{platform_dots, wave_indicator};
use crate::theme;

/// 渲染歌曲行时一次性快照的菜单状态。
///
/// 渲染期间不能反读正在更新的 `DesktopApp`，因此菜单需要的喜欢状态、
/// 当前曲目与同平台歌单都在页面入口处提前取好。
#[derive(Clone, Default)]
pub struct TrackMenuEnv {
    pub liked_keys: Arc<HashSet<String>>,
    pub current_key: Option<String>,
    pub playlists: Arc<[Playlist]>,
    pub liked_write: HashSet<PlatformId>,
    pub playlist_write: HashSet<PlatformId>,
}

pub fn track_menu_env(app: &DesktopApp) -> TrackMenuEnv {
    let mut liked_write = HashSet::new();
    let mut playlist_write = HashSet::new();
    for platform_id in PlatformId::all() {
        let Some(platform) = app.platforms.get(&platform_id) else {
            continue;
        };
        let capabilities = platform.capabilities();
        if capabilities.liked_write {
            liked_write.insert(platform_id);
        }
        if capabilities.playlist_write {
            playlist_write.insert(platform_id);
        }
    }
    TrackMenuEnv {
        liked_keys: Arc::clone(&app.state.liked_keys),
        current_key: app.queue.current().map(Track::key),
        playlists: Arc::clone(&app.state.library_view.playlists),
        liked_write,
        playlist_write,
    }
}

pub fn back_button(cx: &mut Context<DesktopApp>) -> AnyElement {
    div()
        .h(px(32.))
        .px(px(12.))
        .rounded_full()
        .bg(theme::surface())
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::text_2())
        .cursor_pointer()
        .hover(|style| style.bg(theme::surface_2()).text_color(theme::text()))
        .id("page-back")
        .on_click(cx.listener(|this, _, _, cx| this.go_back(cx)))
        .child(Icon::new(IconName::ArrowLeft).size(px(14.)))
        .child("返回")
        .into_any_element()
}

pub fn page_scroll(id: &'static str) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .size_full()
        .overflow_y_scroll()
        .px(px(32.))
        .pb(px(104.))
}

pub fn greet(kicker: impl Into<String>, title: impl Into<String>) -> AnyElement {
    let kicker = kicker.into();
    div()
        .w_full()
        .pt(px(26.))
        .pb(px(20.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .when(!kicker.trim().is_empty(), |block| {
            block.child(
                div()
                    .text_size(px(13.))
                    .text_color(theme::text_3())
                    .child(kicker),
            )
        })
        .child(
            div()
                .text_size(px(44.))
                .line_height(px(48.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::text())
                .child(title.into()),
        )
        .into_any_element()
}

pub fn section_header(title: impl Into<String>, trailing: impl IntoElement) -> AnyElement {
    div()
        .w_full()
        .mt(px(28.))
        .mb(px(14.))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(21.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::text())
                .child(title.into()),
        )
        .child(trailing)
        .into_any_element()
}

pub fn playlist_tile(playlist: &Playlist, size: f32, cx: &mut Context<DesktopApp>) -> AnyElement {
    let playlist = playlist.clone();
    let tile_id = format!("playlist-tile-{}:{}", playlist.source, playlist.playlist_id);
    let cover_seed = format!("{}:{}", playlist.source, playlist.playlist_id);
    let meta = match playlist.track_count {
        Some(count) => format!("{} · {} 首", playlist.source.display_name(), count),
        None => playlist.source.display_name().to_string(),
    };
    let open = playlist.clone();
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(10.))
        .cursor_pointer()
        .id(tile_id)
        .on_click(cx.listener(move |this, _, _, cx| {
            // 点击歌单只打开详情；播放动作放在详情页里，避免误触直接换掉队列。
            this.open_playlist(open.clone(), cx);
        }))
        .child(
            div()
                .relative()
                .size(px(size))
                .flex_none()
                .hover(|style| style.opacity(0.88))
                .child(crate::components::cover::cover(
                    playlist.cover_url.as_deref(),
                    &cover_seed,
                    &playlist.title,
                    size,
                ))
                .child(
                    div()
                        .absolute()
                        .right(px(10.))
                        .bottom(px(10.))
                        .size(px(7.))
                        .rounded_full()
                        .bg(theme::platform_color(playlist.source)),
                ),
        )
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_ellipsis()
                .child(playlist.title.clone()),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme::text_3())
                .text_ellipsis()
                .child(meta),
        )
        .into_any_element()
}

pub fn track_row(
    track: &Track,
    index: usize,
    queue: &Arc<[Track]>,
    playing: bool,
    menu_env: &TrackMenuEnv,
    playlist: Option<(String, String)>,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    let track = track.clone();
    let queue = Arc::clone(queue);
    build_track_row(track, index, queue, playing, menu_env, playlist, cx)
}

pub fn build_track_row(
    track: Track,
    index: usize,
    queue: Arc<[Track]>,
    playing: bool,
    menu_env: &TrackMenuEnv,
    playlist: Option<(String, String)>,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    let click_track = track.clone();
    let click_queue = Arc::clone(&queue);
    // 歌单详情里的行带着歌单上下文：播放时保留它，右键菜单才能继续
    // 提供「从歌单移除」；其他来源的行播放时清掉旧歌单上下文。
    let from_playlist = playlist.is_some();
    let row_id = format!("track-row-{index}-{}", track.key());
    let menu = track_menu(track.clone(), Arc::clone(&queue), None, playlist, menu_env);
    let found = [
        track.source == PlatformId::Netease,
        track.source == PlatformId::Kugou,
        track.source == PlatformId::QQ,
    ];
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
        .id(row_id)
        .on_click(cx.listener(move |this, _, _, cx| {
            if from_playlist {
                this.play_from_playlist(click_track.clone(), click_queue.to_vec(), cx);
            } else {
                this.play_from_list(click_track.clone(), click_queue.to_vec(), cx);
            }
        }))
        .context_menu(menu)
        .child(
            div()
                .w(px(28.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(if playing {
                    wave_indicator().into_any_element()
                } else {
                    div()
                        .text_size(px(12.))
                        .text_color(theme::text_3())
                        .child(format!("{}", index + 1))
                        .into_any_element()
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(crate::components::row::song_identity(&track, 36.)),
        )
        .child(
            div()
                .w(px(220.))
                .flex_none()
                .child(crate::components::row::album_cell(&track)),
        )
        .child(div().w(px(110.)).flex_none().child(platform_dots(found)))
        .child(
            div()
                .w(px(60.))
                .flex_none()
                .child(crate::components::row::duration_cell(track.duration_secs)),
        )
        .into_any_element()
}

/// 生成曲目右键菜单。
///
/// 菜单项把完整曲目与队列上下文塞进 `TrackAction`，由根视图统一处理；
/// 因此菜单可以在任意页面复用，不需要额外的「当前右键行」状态。
pub fn track_menu(
    track: Track,
    queue: Arc<[Track]>,
    queue_index: Option<usize>,
    playlist: Option<(String, String)>,
    env: &TrackMenuEnv,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    let liked = env.liked_keys.contains(&track.key());
    let liked_write = env.liked_write.contains(&track.source);
    let playlist_write = env.playlist_write.contains(&track.source);
    let playlists = Arc::clone(&env.playlists);
    let track_source = track.source;
    let is_current = env.current_key.as_deref() == Some(track.key().as_str());
    let has_album = track
        .album_id
        .as_deref()
        .is_some_and(|id| !id.trim().is_empty());
    let has_artist = track.artists.iter().any(|artist| {
        artist
            .artist_id
            .as_deref()
            .is_some_and(|id| !id.trim().is_empty())
    });
    let queue_len = queue.len();

    move |menu, window, cx| {
        let action = |command: TrackCommand| TrackAction {
            track: track.clone(),
            command,
            queue: Arc::clone(&queue),
            queue_index,
        };
        let mut menu = menu;
        menu = menu.menu("立即播放", Box::new(action(TrackCommand::PlayNow)));
        if !is_current {
            menu = menu
                .menu("下一首播放", Box::new(action(TrackCommand::PlayNext)))
                .menu("加入队列", Box::new(action(TrackCommand::AddToQueue)));
        }
        if liked_write {
            menu = menu.separator().menu(
                if liked { "取消喜欢" } else { "喜欢" },
                Box::new(action(TrackCommand::ToggleLike)),
            );
        }
        if playlist_write
            && playlists
                .iter()
                .any(|playlist| playlist.source == track_source)
        {
            let submenu_track = track.clone();
            let submenu_queue = Arc::clone(&queue);
            let submenu_playlists = Arc::clone(&playlists);
            menu = menu.submenu("添加到歌单", window, cx, move |menu, _, _| {
                let mut menu = menu;
                for playlist in submenu_playlists
                    .iter()
                    .filter(|playlist| playlist.source == submenu_track.source)
                    .cloned()
                {
                    let action = TrackAction {
                        track: submenu_track.clone(),
                        command: TrackCommand::AddToPlaylist {
                            playlist_id: playlist.playlist_id,
                            playlist_name: playlist.title.clone(),
                        },
                        queue: Arc::clone(&submenu_queue),
                        queue_index,
                    };
                    menu = menu.menu(playlist.title, Box::new(action));
                }
                menu
            });
        }
        if has_album || has_artist || playlist.is_some() || queue_index.is_some() {
            menu = menu.separator();
        }
        if has_album {
            menu = menu.menu("播放专辑", Box::new(action(TrackCommand::PlayAlbum)));
        }
        if has_artist {
            menu = menu.menu("打开歌手", Box::new(action(TrackCommand::OpenArtist)));
        }
        menu = menu.menu("复制歌曲信息", Box::new(action(TrackCommand::CopyInfo)));
        if let Some((playlist_id, playlist_name)) = playlist.clone() {
            menu = menu.separator().menu(
                "从歌单移除",
                Box::new(action(TrackCommand::RemoveFromPlaylist {
                    playlist_id,
                    playlist_name,
                })),
            );
        }
        if let Some(index) = queue_index {
            menu = menu.separator();
            if index > 0 {
                menu = menu.menu(
                    "上移",
                    Box::new(action(TrackCommand::MoveInQueue {
                        from: index,
                        to: index - 1,
                    })),
                );
            }
            if index + 1 < queue_len {
                menu = menu.menu(
                    "下移",
                    Box::new(action(TrackCommand::MoveInQueue {
                        from: index,
                        to: index + 1,
                    })),
                );
            }
            menu = menu.menu(
                "从队列移除",
                Box::new(action(TrackCommand::RemoveFromQueue(index))),
            );
        }
        menu
    }
}

pub fn track_matches(a: &Track, b: &Track) -> bool {
    let normalize = |value: &str| {
        value
            .to_lowercase()
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .collect::<String>()
    };
    normalize(&a.title) == normalize(&b.title)
        && normalize(&a.artist_names()) == normalize(&b.artist_names())
        && a.duration_secs.abs_diff(b.duration_secs) <= 4
}

pub fn total_minutes(tracks: &[Track]) -> String {
    let seconds: u32 = tracks.iter().map(|track| track.duration_secs).sum();
    format!("{} 分 {} 秒", seconds / 60, seconds % 60)
}

/// 按视口渲染曲目行。
///
/// 歌单、专辑、队列等列表可能包含数百首曲目；外层只创建可见行，
/// 避免每次播放进度刷新时重建整份列表。
pub fn virtual_track_list(
    id: &'static str,
    tracks: Arc<[Track]>,
    current_key: Option<String>,
    menu_env: Arc<TrackMenuEnv>,
    playlist: Option<(String, String)>,
    scroll: &gpui_kit::base::VirtualListScrollHandle,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    const ROW_HEIGHT: f32 = 58.;
    let item_sizes = Rc::new(vec![gpui_kit::size(px(0.), px(ROW_HEIGHT)); tracks.len()]);
    let view = cx.entity();
    gpui_kit::base::v_virtual_list(view, id, item_sizes, move |_, range, _, cx| {
        range
            .map(|index| {
                let track = &tracks[index];
                let playing = current_key.as_deref() == Some(track.key().as_str());
                div()
                    .h(px(ROW_HEIGHT))
                    .pb(px(2.))
                    .child(track_row(
                        track,
                        index,
                        &tracks,
                        playing,
                        &menu_env,
                        playlist.clone(),
                        cx,
                    ))
                    .into_any_element()
            })
            .collect::<Vec<_>>()
    })
    .track_scroll(scroll)
    .into_any_element()
}
