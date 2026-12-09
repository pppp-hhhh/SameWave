use std::sync::Arc;

use gpui_kit::{Context, px};
use music_core::{Album, ArtistItem, MvItem, Playlist, Track};

use crate::app::DesktopApp;
use crate::model::{ArtistView, CollectionView, LoadStatus, MvView, NowTab, Page, PlaylistView};

impl DesktopApp {
    /// 记录返回栈并切换页面；连续切到同一页不会重复压栈。
    pub(super) fn navigate(&mut self, page: Page) {
        if self.state.page == page {
            return;
        }
        self.state.write_comment_open = false;
        self.state.playlist_editor = None;
        self.state.volume_popup_open = false;
        if self.state.back_stack.len() >= 32 {
            self.state.back_stack.remove(0);
        }
        self.state.back_stack.push(self.state.page);
        self.state.page = page;
    }

    fn reset_list_scroll(&self, id: &'static str) {
        if let Some(scroll) = self.list_scrolls.get(id) {
            scroll.set_offset(gpui_kit::Point {
                x: px(0.),
                y: px(0.),
            });
        }
    }

    pub fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.navigate(page);
        cx.notify();
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        self.state.write_comment_open = false;
        self.state.playlist_editor = None;
        self.state.volume_popup_open = false;
        let current = self.state.page;
        while let Some(previous) = self.state.back_stack.pop() {
            if previous != current {
                self.state.page = previous;
                cx.notify();
                return;
            }
        }
        if current != Page::Home {
            self.state.page = Page::Home;
        }
        cx.notify();
    }

    pub fn open_now_playing(&mut self, tab: crate::model::NowTab, cx: &mut Context<Self>) {
        self.close_playbar_popups(cx);
        self.navigate(Page::NowPlaying);
        self.state.now_tab = tab;
        self.ensure_current_tab(cx);
        cx.notify();
    }

    pub fn set_now_tab(&mut self, tab: crate::model::NowTab, cx: &mut Context<Self>) {
        self.state.now_tab = tab;
        self.ensure_current_tab(cx);
        cx.notify();
    }

    /// 打开歌单详情页并加载曲目；不会开始播放。
    pub fn open_playlist(&mut self, playlist: Playlist, cx: &mut Context<Self>) {
        self.navigate(Page::Playlist);
        self.reset_list_scroll("playlist-track-list");
        self.load_playlist(playlist, cx);
    }

    /// 载入或刷新歌单详情；只更新 `playlist_view`，不改动播放队列。
    pub(super) fn load_playlist(&mut self, playlist: Playlist, cx: &mut Context<Self>) {
        self.collection_seq = self.collection_seq.wrapping_add(1);
        let seq = self.collection_seq;
        let summary = playlist.clone();
        self.state.playlist_view.status = LoadStatus::Loading;
        self.state.playlist_view.summary = Some(summary.clone());
        self.state.playlist_view.error = None;
        cx.notify();

        if self.platforms.get(&playlist.source).is_none() {
            self.state.playlist_view.status = LoadStatus::Failed;
            self.state.playlist_view.error = Some("歌单所属平台适配器缺失".into());
            cx.notify();
            return;
        }
        let platforms = Arc::clone(&self.platforms);
        let handle = self.spawn_network(async move {
            let Some(platform) = platforms.get(&playlist.source) else {
                return Err("歌单所属平台适配器缺失".to_string());
            };
            platform
                .playlist_detail_with_tracks(&playlist.playlist_id)
                .await
                .map_err(|error| error.to_string())
        });

        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("歌单任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                if app.collection_seq != seq {
                    return;
                }
                match result {
                    Ok((mut detail, tracks)) => {
                        // 曲目只保留一份，虚拟列表与播放上下文共享 `Arc`。
                        detail.tracks = Vec::new();
                        app.state.playlist_view = PlaylistView {
                            status: LoadStatus::Ready,
                            summary: Some(summary),
                            detail: Some(detail),
                            tracks: Arc::from(tracks),
                            error: None,
                        };
                    }
                    Err(error) => {
                        app.state.playlist_view.status = LoadStatus::Failed;
                        app.state.playlist_view.error = Some(error);
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    /// 收藏 / 取消收藏当前歌单，成功后重新读取详情。
    pub fn toggle_playlist_subscribed(&mut self, cx: &mut Context<Self>) {
        let Some(summary) = self.state.playlist_view.summary.clone() else {
            return;
        };
        let subscribed = self
            .state
            .playlist_view
            .detail
            .as_ref()
            .is_some_and(|detail| detail.subscribed);
        let Some(platform) = self.platforms.get(&summary.source) else {
            self.state.notice = Some("歌单所属平台适配器缺失".into());
            cx.notify();
            return;
        };
        if !platform.capabilities().playlist_write {
            self.state.notice = Some(format!(
                "{} 当前没有歌单写入能力",
                summary.source.display_name()
            ));
            cx.notify();
            return;
        }
        let next = !subscribed;
        let platforms = Arc::clone(&self.platforms);
        let source = summary.source;
        let playlist_id = summary.playlist_id.clone();
        let title = summary.title.clone();
        let handle = self.spawn_network(async move {
            let Some(platform) = platforms.get(&source) else {
                return Err("歌单所属平台适配器缺失".to_string());
            };
            platform
                .set_playlist_subscribed(&playlist_id, next)
                .await
                .map_err(|error| error.to_string())
        });
        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("收藏任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(()) => {
                        app.state.notice = Some(format!(
                            "{}歌单「{title}」",
                            if next { "已收藏" } else { "已取消收藏" }
                        ));
                        app.load_playlist(summary, cx);
                    }
                    Err(error) => {
                        app.state.notice = Some(format!("收藏歌单失败: {error}"));
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    /// 把整张专辑载入队列，成功后直接进入正在播放页的队列 tab。
    pub fn play_album(&mut self, album: Album, cx: &mut Context<Self>) {
        self.collection_seq = self.collection_seq.wrapping_add(1);
        let seq = self.collection_seq;
        self.state.notice = Some(format!("正在载入专辑「{}」", album.title));
        cx.notify();

        let platforms = Arc::clone(&self.platforms);
        let handle = self.spawn_network(async move {
            let Some(platform) = platforms.get(&album.source) else {
                return Err("专辑所属平台适配器缺失".to_string());
            };
            platform
                .album_detail(&album.album_id)
                .await
                .map_err(|error| error.to_string())
        });
        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("专辑任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                if app.collection_seq != seq {
                    return;
                }
                match result {
                    Ok(mut detail) => {
                        let tracks = std::mem::take(&mut detail.tracks);
                        let Some(first) = tracks.first().cloned() else {
                            app.state.notice = Some("专辑里没有可播放的曲目".into());
                            cx.notify();
                            return;
                        };
                        app.state.notice = None;
                        app.play_from_list(first, tracks, cx);
                        app.open_now_playing(NowTab::Queue, cx);
                    }
                    Err(error) => {
                        app.state.notice = Some(format!("载入专辑失败: {error}"));
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    pub fn open_artist(&mut self, artist: ArtistItem, cx: &mut Context<Self>) {
        self.navigate(Page::Artist);
        self.state.artist_view = ArtistView {
            status: LoadStatus::Loading,
            summary: Some(artist.clone()),
            detail: None,
            hot_songs: Arc::from([]),
            error: None,
        };
        cx.notify();

        let platforms = Arc::clone(&self.platforms);
        let handle = self.spawn_network(async move {
            let Some(platform) = platforms.get(&artist.source) else {
                return Err("歌手所属平台适配器缺失".to_string());
            };
            platform
                .artist_detail(&artist.artist_id)
                .await
                .map_err(|error| error.to_string())
        });
        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("歌手任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(mut detail) => {
                        app.state.artist_view.status = LoadStatus::Ready;
                        app.state.artist_view.hot_songs =
                            Arc::from(std::mem::take(&mut detail.hot_songs));
                        app.state.artist_view.detail = Some(detail);
                    }
                    Err(error) => {
                        app.state.artist_view.status = LoadStatus::Failed;
                        app.state.artist_view.error = Some(error);
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    pub fn open_collection(
        &mut self,
        title: impl Into<String>,
        kicker: impl Into<String>,
        tracks: impl Into<Arc<[Track]>>,
        cx: &mut Context<Self>,
    ) {
        self.navigate(Page::Collection);
        self.reset_list_scroll("collection-track-list");
        self.state.collection_view = CollectionView {
            title: title.into(),
            kicker: kicker.into(),
            tracks: tracks.into(),
        };
        cx.notify();
    }

    pub fn open_mv(&mut self, mv: MvItem, cx: &mut Context<Self>) {
        self.navigate(Page::Mv);
        let quality = 720;
        self.state.mv_view = MvView {
            status: LoadStatus::Loading,
            item: Some(mv.clone()),
            detail: None,
            play_url: None,
            quality,
            url_status: LoadStatus::Loading,
            error: None,
        };
        cx.notify();

        let platforms = Arc::clone(&self.platforms);
        let handle = self.spawn_network(async move {
            let Some(platform) = platforms.get(&mv.source) else {
                return (
                    Err("MV 所属平台适配器缺失".to_string()),
                    Err("MV 所属平台适配器缺失".to_string()),
                );
            };
            tokio::join!(
                async {
                    platform
                        .mv_detail(&mv.mv_id)
                        .await
                        .map_err(|error| error.to_string())
                },
                async {
                    platform
                        .mv_play_url(&mv.mv_id, quality)
                        .await
                        .map_err(|error| error.to_string())
                }
            )
        });
        let task = cx.spawn(async move |this, cx| {
            let (detail, play_url) = handle.await.unwrap_or_else(|error| {
                let message = format!("MV 任务异常: {error}");
                (Err(message.clone()), Err(message))
            });
            let _ = this.update(cx, |app, cx| {
                match detail {
                    Ok(detail) => {
                        app.state.mv_view.status = LoadStatus::Ready;
                        app.state.mv_view.detail = Some(detail);
                    }
                    Err(error) => {
                        app.state.mv_view.status = LoadStatus::Failed;
                        app.state.mv_view.error = Some(error);
                    }
                }
                match play_url {
                    Ok(url) => {
                        app.state.mv_view.url_status = LoadStatus::Ready;
                        app.state.mv_view.play_url = Some(url);
                    }
                    Err(error) => {
                        app.state.mv_view.url_status = LoadStatus::Failed;
                        if app.state.mv_view.error.is_none() {
                            app.state.mv_view.error = Some(error);
                        }
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    pub fn load_mv_quality(&mut self, quality: u32, cx: &mut Context<Self>) {
        let Some(mv) = self.state.mv_view.item.clone() else {
            return;
        };
        self.state.mv_view.quality = quality;
        self.state.mv_view.url_status = LoadStatus::Loading;
        self.state.mv_view.play_url = None;
        cx.notify();

        let platforms = Arc::clone(&self.platforms);
        let handle = self.spawn_network(async move {
            let Some(platform) = platforms.get(&mv.source) else {
                return Err("MV 所属平台适配器缺失".to_string());
            };
            platform
                .mv_play_url(&mv.mv_id, quality)
                .await
                .map_err(|error| error.to_string())
        });
        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("MV 直链任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(url) => {
                        app.state.mv_view.url_status = LoadStatus::Ready;
                        app.state.mv_view.play_url = Some(url);
                    }
                    Err(error) => {
                        app.state.mv_view.url_status = LoadStatus::Failed;
                        app.state.mv_view.error = Some(error);
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    pub fn close_now_playing(&mut self, cx: &mut Context<Self>) {
        self.go_back(cx);
    }
}
