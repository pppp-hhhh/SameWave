//! 本地音乐扫描与播放。

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, px};
use music_local::LocalTrack;

use crate::app::DesktopApp;
use crate::components::{empty_state, error_banner, format_clock, loading_block};
use crate::model::LoadStatus;
use crate::pages::{TrackMenuEnv, greet, track_menu, track_menu_env};
use crate::theme;

impl DesktopApp {
    pub fn page_local(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let keyword = self.state.local_view.keyword.trim().to_lowercase();
        let status = self.state.local_view.status;
        let message = self.state.local_view.message.clone();
        let current_key = self.current_track().map(|track| track.key());
        let all: Vec<LocalTrack> = self
            .local
            .tracks()
            .iter()
            .filter(|track| {
                if keyword.is_empty() {
                    return true;
                }
                track.title().to_lowercase().contains(&keyword)
                    || track.artist_names().to_lowercase().contains(&keyword)
                    || track
                        .album()
                        .map(|album| album.to_lowercase().contains(&keyword))
                        .unwrap_or(false)
                    || track
                        .path
                        .to_string_lossy()
                        .to_lowercase()
                        .contains(&keyword)
            })
            .cloned()
            .collect();
        let all: Arc<[LocalTrack]> = all.into();
        let total = self.local.len();
        let filtered = all.len();
        let roots = self.local.roots();
        let menu_env = track_menu_env(self);

        // 曲目列表自己滚动（虚拟列表）：外层不再套滚动容器，避免嵌套滚动。
        let mut page = div()
            .id("page-local")
            .size_full()
            .px(px(32.))
            .pb(px(104.))
            .flex()
            .flex_col();
        page = page.child(greet("", "本地音乐"));

        let scan_label = if matches!(status, LoadStatus::Loading) {
            "扫描中…"
        } else {
            "扫描 ~/Music"
        };
        page = page.child(
            div()
                .w_full()
                .rounded(px(theme::R_LG))
                .bg(theme::surface())
                .p(px(18.))
                .flex()
                .items_center()
                .gap(px(14.))
                .child(
                    div()
                        .size(px(44.))
                        .flex_none()
                        .rounded_full()
                        .bg(theme::surface_2())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(Icon::new(IconName::Disc3).size(px(19.))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(message.clone().unwrap_or_else(|| {
                                    if total == 0 {
                                        "还没有扫描本地音乐".into()
                                    } else {
                                        format!("已索引 {total} 首本地曲目")
                                    }
                                })),
                        )
                        .child(
                            div()
                                .mt(px(3.))
                                .text_size(px(12.))
                                .text_color(theme::text_3())
                                .child(if roots.is_empty() {
                                    "首次扫描默认使用 ~/Music；索引只保存元数据与文件路径。"
                                        .to_string()
                                } else {
                                    format!(
                                        "扫描目录: {}",
                                        roots
                                            .iter()
                                            .map(|path| path.display().to_string())
                                            .collect::<Vec<_>>()
                                            .join("、")
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .h(px(36.))
                        .px(px(16.))
                        .rounded_full()
                        .bg(theme::text())
                        .text_color(theme::bg())
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .cursor_pointer()
                        .hover(|style| style.opacity(0.9))
                        .id("local-scan")
                        .on_click(cx.listener(|this, _, _, cx| this.scan_local(cx)))
                        .child(
                            Icon::new(if matches!(status, LoadStatus::Loading) {
                                IconName::LoaderCircle
                            } else {
                                IconName::FolderSearch
                            })
                            .size(px(14.)),
                        )
                        .child(scan_label),
                ),
        );

        page = page.child(
            div()
                .mt(px(16.))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .h(px(40.))
                        .flex_1()
                        .max_w(px(340.))
                        .rounded_full()
                        .bg(theme::surface())
                        .px(px(16.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            Icon::new(IconName::Search)
                                .size(px(15.))
                                .text_color(theme::text_3()),
                        )
                        .child(
                            Input::new(&self.local_input)
                                .appearance(false)
                                .bordered(false)
                                .focus_bordered(false)
                                .cleanable(true)
                                .text_size(px(13.))
                                .flex_1(),
                        ),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme::text_3())
                        .child(format!("{filtered} / {total} 首")),
                ),
        );

        if matches!(status, LoadStatus::Failed) {
            if let Some(message) = message {
                page = page.child(div().mt(px(12.)).child(error_banner(message)));
            }
        }

        if all.is_empty() && !matches!(status, LoadStatus::Loading) {
            page = page.child(empty_state(
                IconName::Disc3,
                "本地库还是空的",
                "点「扫描 ~/Music」开始索引；支持 MP3、FLAC、M4A、AAC、OGG、WAV 等格式。",
            ));
        } else if matches!(status, LoadStatus::Loading) && all.is_empty() {
            page = page.child(div().mt(px(18.)).child(loading_block("正在解析音频标签")));
        } else {
            let track_queue: Vec<music_core::Track> =
                all.iter().map(|track| track.track.clone()).collect();
            let track_queue = Arc::<[music_core::Track]>::from(track_queue);
            let header = div()
                .h(px(34.))
                .px(px(10.))
                .border_b_1()
                .border_color(theme::line())
                .flex()
                .items_center()
                .gap(px(12.))
                .text_size(px(12.))
                .text_color(theme::text_3())
                .child(div().flex_1().child("曲目 / 歌手"))
                .child(div().w(px(110.)).flex_none().child("格式"))
                .child(div().w(px(280.)).flex_none().child("文件"))
                .child(div().w(px(60.)).flex_none().text_right().child("时长"));
            // 本地库可能有上千首：只给可见行建元素，避免每次重绘都重建整份列表。
            let item_sizes = Rc::new(vec![gpui_kit::size(px(0.), px(56.)); all.len()]);
            let rows = Arc::clone(&all);
            let queue = Arc::clone(&track_queue);
            let menu_env = Arc::new(menu_env);
            let view = cx.entity();
            let list = gpui_kit::base::v_virtual_list(
                view,
                "local-track-list",
                item_sizes,
                move |_, range, _, cx| {
                    range
                        .map(|index| {
                            local_row(
                                index,
                                rows[index].clone(),
                                Arc::clone(&rows),
                                Arc::clone(&queue),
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
                    .entry("local-track-list")
                    .or_insert_with(gpui_kit::base::VirtualListScrollHandle::new),
            );
            page = page.child(
                div()
                    .mt(px(16.))
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(header)
                    .child(div().flex_1().min_h_0().w_full().child(list)),
            );
        }

        let _ = format_clock;
        page.into_any_element()
    }
}

fn local_row(
    index: usize,
    local_track: LocalTrack,
    all: Arc<[LocalTrack]>,
    track_queue: Arc<[music_core::Track]>,
    current_key: Option<String>,
    menu_env: &TrackMenuEnv,
    cx: &mut Context<DesktopApp>,
) -> AnyElement {
    let playing = current_key
        .as_deref()
        .map(|key| key == local_track.key())
        .unwrap_or(false);
    let click = local_track.clone();
    let menu = track_menu(
        local_track.track.clone(),
        Arc::clone(&track_queue),
        None,
        None,
        menu_env,
    );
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
        .id(format!("local-track-{index}-{}", local_track.key()))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.play_local_track(click.clone(), Arc::clone(&all), cx);
        }))
        .context_menu(menu)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(crate::components::row::song_identity(
                    &local_track.track,
                    36.,
                )),
        )
        .child(
            div()
                .w(px(110.))
                .flex_none()
                .child(format_badge(&local_track.path)),
        )
        .child(
            div()
                .w(px(280.))
                .flex_none()
                .text_size(px(13.))
                .text_color(theme::text_3())
                .text_ellipsis()
                .child(
                    local_track
                        .path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "—".into()),
                ),
        )
        .child(
            div()
                .w(px(60.))
                .flex_none()
                .text_right()
                .text_size(px(13.))
                .text_color(theme::text_3())
                .child(crate::components::format_duration(
                    local_track.duration_secs(),
                )),
        )
        .into_any_element()
}

fn format_badge(path: &Path) -> AnyElement {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_uppercase())
        .unwrap_or_else(|| "音频".into());
    div()
        .rounded(px(6.))
        .bg(theme::surface_2())
        .px(px(7.))
        .py(px(3.))
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::text_2())
        .child(ext)
        .into_any_element()
}
