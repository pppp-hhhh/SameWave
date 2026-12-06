//! 本地曲库、每日推荐与“我喜欢的音乐”。

use super::*;

impl App {
    pub(super) fn open_local_browser(&mut self) {
        self.track_list_seq = self.track_list_seq.wrapping_add(1);
        self.playlist_list_seq = self.playlist_list_seq.wrapping_add(1);
        self.playlist_detail_seq = self.playlist_detail_seq.wrapping_add(1);
        self.catalog_seq = self.catalog_seq.wrapping_add(1);
        self.catalog_detail_seq = self.catalog_detail_seq.wrapping_add(1);
        self.track_browser = TrackBrowser::Hidden;
        self.playlist_browser = PlaylistBrowser::Hidden;
        self.catalog_browser = CatalogBrowser::Hidden;
        self.track_list_loading = false;
        self.playlist_loading = false;
        self.playlist_detail_loading = false;
        self.catalog_loading = false;
        self.catalog_detail_loading = false;
        self.local_browser = LocalBrowser::Browse;
        self.mode = Mode::Normal;
        self.focus = Focus::Results;
        self.local_query.clear();
        self.local_input.clear();
        self.reload_local_library();
    }

    pub(super) fn reload_local_library(&mut self) {
        let path = match self.local_index_path.clone() {
            Some(path) => path,
            None => {
                let message = "无法确定本地库索引路径（HOME/USERPROFILE 未设置）".to_string();
                self.local_library = None;
                self.local_tracks.clear();
                self.local_index = 0;
                self.error = Some(message.clone());
                self.log(message);
                return;
            }
        };

        match music_local::LocalLibrary::load(&path) {
            Ok(library) => {
                let total = library.len();
                self.local_tracks = library
                    .search(&self.local_query, 0)
                    .into_iter()
                    .cloned()
                    .collect();
                let shown = self.local_tracks.len();
                self.local_library = Some(library);
                self.local_index = 0;
                self.error = None;
                if total == 0 {
                    self.log(format!(
                        "本地库为空：先运行 music local scan <目录>（索引 {}）",
                        path.display()
                    ));
                } else if self.local_query.trim().is_empty() {
                    self.log(format!("本地库：{total} 首"));
                } else {
                    self.log(format!("本地搜索「{}」：{shown} 首", self.local_query));
                }
            }
            Err(error) => {
                self.local_library = None;
                self.local_tracks.clear();
                self.local_index = 0;
                let message = format!("读取本地库失败: {error:#}");
                self.error = Some(message.clone());
                self.log(message);
            }
        }
    }

    pub(super) fn apply_local_query(&mut self) {
        let Some(library) = self.local_library.as_ref() else {
            self.local_tracks.clear();
            self.local_index = 0;
            return;
        };
        self.local_tracks = library
            .search(&self.local_query, 0)
            .into_iter()
            .cloned()
            .collect();
        self.local_index = 0;
        if self.local_query.trim().is_empty() {
            self.log(format!("本地库：{} 首", library.len()));
        } else {
            self.log(format!(
                "本地搜索「{}」：{} 首",
                self.local_query,
                self.local_tracks.len()
            ));
        }
    }

    pub(super) fn move_local_selection(&mut self, delta: isize) {
        if self.local_tracks.is_empty() {
            return;
        }
        self.local_index = (self.local_index as isize + delta)
            .clamp(0, self.local_tracks.len() as isize - 1) as usize;
    }

    pub(super) fn play_selected_local(&mut self, tx: &UnboundedSender<AppEvent>) {
        let Some(local) = self.local_tracks.get(self.local_index).cloned() else {
            return;
        };
        self.play_track(local.track, tx);
    }

    pub(super) fn add_selected_local(&mut self) {
        let Some(local) = self.local_tracks.get(self.local_index).cloned() else {
            return;
        };
        let index = self.queue.push(local.track.clone());
        self.queue_index = index;
        self.log(format!(
            "已加入队列：{} - {}",
            local.track.title,
            local.track.artist_names()
        ));
    }

    pub(super) fn close_local_browser(&mut self) {
        self.local_browser = LocalBrowser::Hidden;
        self.mode = Mode::Normal;
        self.local_query.clear();
        self.local_input.clear();
        self.error = None;
    }

    pub(super) fn handle_local_search_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => {
                let keyword = self.local_input.clone();
                self.mode = Mode::Normal;
                self.local_query = keyword;
                self.apply_local_query();
            }
            KeyCode::Esc => {
                self.mode = Mode::Normal;
                self.local_input = self.local_query.clone();
            }
            _ => {
                Self::edit_text(&mut self.local_input, &key);
            }
        }
    }

    pub(super) fn handle_local_key(
        &mut self,
        key: KeyEvent,
        tx: &UnboundedSender<AppEvent>,
    ) -> bool {
        if self.local_browser == LocalBrowser::Hidden || self.focus == Focus::Queue {
            return false;
        }
        match key.code {
            KeyCode::Esc => {
                self.close_local_browser();
                true
            }
            KeyCode::Char('F') | KeyCode::Char('u') => {
                self.reload_local_library();
                true
            }
            KeyCode::Char('/') => {
                self.mode = Mode::LocalSearchInput;
                self.local_input = self.local_query.clone();
                true
            }
            KeyCode::Char('y') => {
                self.local_browser = LocalBrowser::Hidden;
                self.load_track_view(TrackBrowser::Daily, tx);
                true
            }
            KeyCode::Char('H') => {
                self.local_browser = LocalBrowser::Hidden;
                self.load_track_view(TrackBrowser::Liked, tx);
                true
            }
            KeyCode::Char('p') => {
                self.local_browser = LocalBrowser::Hidden;
                self.open_playlist_search_input();
                true
            }
            KeyCode::Char('m') => {
                self.local_browser = LocalBrowser::Hidden;
                self.load_playlist_view(PlaylistBrowser::Mine, tx);
                true
            }
            KeyCode::Char('f') => {
                self.local_browser = LocalBrowser::Hidden;
                self.load_playlist_view(PlaylistBrowser::Square, tx);
                true
            }
            KeyCode::Char('t') => {
                self.local_browser = LocalBrowser::Hidden;
                self.load_playlist_view(PlaylistBrowser::Toplist, tx);
                true
            }
            KeyCode::Char('V') => {
                self.local_browser = LocalBrowser::Hidden;
                self.open_catalog_search_input(SearchCategory::Mv);
                true
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.move_local_selection(-1);
                true
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.move_local_selection(1);
                true
            }
            KeyCode::Home | KeyCode::Char('g') => {
                self.local_index = 0;
                true
            }
            KeyCode::End | KeyCode::Char('G') => {
                self.local_index = self.local_tracks.len().saturating_sub(1);
                true
            }
            KeyCode::Enter => {
                self.play_selected_local(tx);
                true
            }
            KeyCode::Char('a') => {
                self.add_selected_local();
                true
            }
            _ => false,
        }
    }

    pub(super) fn track_view_supported(&mut self, view: TrackBrowser) -> bool {
        let capabilities = self.capabilities_for(self.playlist_platform);
        let supported = match view {
            TrackBrowser::Daily => capabilities.daily_recommendations,
            TrackBrowser::Liked => capabilities.liked_songs,
            TrackBrowser::Hidden => true,
        };
        if supported {
            return true;
        }
        let feature = match view {
            TrackBrowser::Daily => "每日推荐",
            TrackBrowser::Liked => "喜欢列表",
            TrackBrowser::Hidden => return true,
        };
        let message = format!(
            "{}{}尚未接入",
            self.playlist_platform.display_name(),
            feature
        );
        self.error = Some(message.clone());
        self.log(message);
        false
    }

    pub(super) fn load_track_view(&mut self, view: TrackBrowser, tx: &UnboundedSender<AppEvent>) {
        if !self.track_view_supported(view) {
            return;
        }

        self.local_browser = LocalBrowser::Hidden;
        self.playlist_list_seq = self.playlist_list_seq.wrapping_add(1);
        self.playlist_detail_seq = self.playlist_detail_seq.wrapping_add(1);
        self.catalog_seq = self.catalog_seq.wrapping_add(1);
        self.catalog_detail_seq = self.catalog_detail_seq.wrapping_add(1);
        self.playlist_browser = PlaylistBrowser::Hidden;
        self.catalog_browser = CatalogBrowser::Hidden;
        self.playlist_loading = false;
        self.playlist_detail_loading = false;
        self.catalog_loading = false;
        self.catalog_detail_loading = false;
        self.mode = Mode::Normal;
        self.focus = Focus::Results;

        self.track_list_seq = self.track_list_seq.wrapping_add(1);
        let seq = self.track_list_seq;
        self.track_browser = view;
        self.track_list_loading = true;
        self.track_list.clear();
        self.track_index = 0;
        self.error = None;
        self.log(format!(
            "加载{} · {}…",
            track_view_label(view),
            self.playlist_platform.display_name()
        ));

        let platforms = Arc::clone(&self.platforms);
        let platform_id = self.playlist_platform;
        let platform_label = self.playlist_platform.display_name().to_string();
        let tx = tx.clone();
        tokio::spawn(async move {
            let Some(platform) = platforms.get(&platform_id) else {
                let _ = tx.send(AppEvent::TrackListDone {
                    seq,
                    view,
                    result: Err(format!("{platform_label}未注册适配器")),
                });
                return;
            };
            let result = match view {
                TrackBrowser::Daily => {
                    let (daily, liked) = tokio::join!(
                        platform.daily_recommendations(30),
                        platform.liked_song_ids(),
                    );
                    daily
                        .map(|tracks| (tracks, liked.unwrap_or_default()))
                        .map_err(|error| format!("{platform_label}每日推荐失败: {error}"))
                }
                TrackBrowser::Liked => platform
                    .liked_songs(0, 1000)
                    .await
                    .map(|tracks| {
                        let ids = tracks.iter().map(|track| track.source_id.clone()).collect();
                        (tracks, ids)
                    })
                    .map_err(|error| format!("{platform_label}喜欢列表失败: {error}")),
                TrackBrowser::Hidden => Ok((Vec::new(), Vec::new())),
            };
            let _ = tx.send(AppEvent::TrackListDone { seq, view, result });
        });
    }

    pub(super) fn on_track_list_done(
        &mut self,
        seq: u64,
        view: TrackBrowser,
        result: Result<(Vec<Track>, Vec<String>), String>,
    ) {
        if seq != self.track_list_seq {
            return;
        }
        self.track_list_loading = false;
        self.track_browser = view;
        match result {
            Ok((tracks, liked_ids)) => {
                self.track_liked_ids = liked_ids.into_iter().collect();
                self.track_index = 0;
                if tracks.is_empty() {
                    self.error = Some(format!("{}为空", track_view_label(view)));
                    self.log(format!("{}没有曲目", track_view_label(view)));
                } else {
                    self.log(format!("{}：{} 首", track_view_label(view), tracks.len()));
                }
                self.track_list = tracks;
            }
            Err(error) => {
                self.track_list.clear();
                self.track_index = 0;
                self.error = Some(error.clone());
                self.log(error);
            }
        }
    }

    pub(super) fn reload_track_view(&mut self, tx: &UnboundedSender<AppEvent>) {
        match self.track_browser {
            TrackBrowser::Daily => self.load_track_view(TrackBrowser::Daily, tx),
            TrackBrowser::Liked => self.load_track_view(TrackBrowser::Liked, tx),
            TrackBrowser::Hidden => {}
        }
    }

    pub(super) fn move_track_selection(&mut self, delta: isize) {
        if self.track_list.is_empty() {
            return;
        }
        self.track_index = (self.track_index as isize + delta)
            .clamp(0, self.track_list.len() as isize - 1) as usize;
    }

    pub(super) fn play_selected_track(&mut self, tx: &UnboundedSender<AppEvent>) {
        let Some(track) = self.track_list.get(self.track_index).cloned() else {
            return;
        };
        self.play_track(track, tx);
    }

    pub(super) fn add_selected_track(&mut self) {
        let Some(track) = self.track_list.get(self.track_index).cloned() else {
            return;
        };
        let index = self.queue.push(track.clone());
        self.queue_index = index;
        self.log(format!(
            "已加入队列：{} - {}",
            track.title,
            track.artist_names()
        ));
    }

    pub(super) fn toggle_selected_like(&mut self, tx: &UnboundedSender<AppEvent>) {
        if !self.capabilities_for(self.playlist_platform).liked_write {
            let message = format!("{}未接入红心写操作", self.playlist_platform.display_name());
            self.error = Some(message.clone());
            self.log(message);
            return;
        }
        if self.track_like_running {
            return;
        }
        let Some(track) = self.track_list.get(self.track_index).cloned() else {
            return;
        };
        self.track_like_running = true;
        self.track_like_seq = self.track_like_seq.wrapping_add(1);
        let seq = self.track_like_seq;
        let track_id = track.source_id.clone();
        let platforms = Arc::clone(&self.platforms);
        let platform_id = self.playlist_platform;
        let platform_label = self.playlist_platform.display_name().to_string();
        let tx = tx.clone();
        tokio::spawn(async move {
            let result = async {
                let platform = platforms
                    .get(&platform_id)
                    .ok_or_else(|| format!("{platform_label}未注册适配器"))?;
                let ids = platform
                    .liked_song_ids()
                    .await
                    .map_err(|error| format!("{platform_label}读取红心状态失败: {error}"))?;
                let liked = !ids.iter().any(|id| id == &track_id);
                platform
                    .set_track_liked(&track_id, liked)
                    .await
                    .map_err(|error| format!("{platform_label}红心操作失败: {error}"))?;
                Ok(liked)
            }
            .await;
            let (liked, result) = match result {
                Ok(liked) => (liked, Ok(())),
                Err(error) => (false, Err(error)),
            };
            let _ = tx.send(AppEvent::TrackLikeDone {
                seq,
                track_id,
                liked,
                result,
            });
        });
    }

    pub(super) fn on_track_like_done(
        &mut self,
        seq: u64,
        track_id: String,
        liked: bool,
        result: Result<(), String>,
    ) {
        if seq != self.track_like_seq {
            return;
        }
        self.track_like_running = false;
        match result {
            Ok(()) => {
                if liked {
                    self.track_liked_ids.insert(track_id.clone());
                    self.log(format!("已为歌曲 {track_id} 点红心"));
                } else {
                    self.track_liked_ids.remove(&track_id);
                    self.log(format!("已取消歌曲 {track_id} 的红心"));
                    if self.track_browser == TrackBrowser::Liked {
                        self.track_list.retain(|track| track.source_id != track_id);
                        self.track_index = self
                            .track_index
                            .min(self.track_list.len().saturating_sub(1));
                    }
                }
            }
            Err(error) => {
                self.error = Some(error.clone());
                self.log(error);
            }
        }
    }

    pub(super) fn handle_track_key(
        &mut self,
        key: KeyEvent,
        tx: &UnboundedSender<AppEvent>,
    ) -> bool {
        if self.focus == Focus::Queue || self.track_browser == TrackBrowser::Hidden {
            return false;
        }
        if matches!(key.code, KeyCode::Char('y')) {
            self.load_track_view(TrackBrowser::Daily, tx);
            return true;
        }
        if matches!(key.code, KeyCode::Char('H')) {
            self.load_track_view(TrackBrowser::Liked, tx);
            return true;
        }
        match key.code {
            KeyCode::Esc => {
                self.track_list_seq = self.track_list_seq.wrapping_add(1);
                self.track_list_loading = false;
                self.track_browser = TrackBrowser::Hidden;
                self.error = None;
                true
            }
            KeyCode::Char('u') => {
                self.reload_track_view(tx);
                true
            }
            KeyCode::Char('L') => {
                self.toggle_selected_like(tx);
                true
            }
            KeyCode::Char('p') => {
                self.track_browser = TrackBrowser::Hidden;
                self.open_playlist_search_input();
                true
            }
            KeyCode::Char('m') => {
                self.track_browser = TrackBrowser::Hidden;
                self.load_playlist_view(PlaylistBrowser::Mine, tx);
                true
            }
            KeyCode::Char('f') => {
                self.track_browser = TrackBrowser::Hidden;
                self.load_playlist_view(PlaylistBrowser::Square, tx);
                true
            }
            KeyCode::Char('t') => {
                self.track_browser = TrackBrowser::Hidden;
                self.load_playlist_view(PlaylistBrowser::Toplist, tx);
                true
            }
            KeyCode::Char('V') => {
                self.track_browser = TrackBrowser::Hidden;
                self.open_catalog_search_input(SearchCategory::Mv);
                true
            }
            KeyCode::Char('/') => {
                self.track_browser = TrackBrowser::Hidden;
                self.mode = Mode::SearchInput;
                self.input = self.query.clone();
                self.focus = Focus::Results;
                true
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.move_track_selection(-1);
                true
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.move_track_selection(1);
                true
            }
            KeyCode::Home | KeyCode::Char('g') => {
                self.track_index = 0;
                true
            }
            KeyCode::End | KeyCode::Char('G') => {
                self.track_index = self.track_list.len().saturating_sub(1);
                true
            }
            KeyCode::Enter => {
                self.play_selected_track(tx);
                true
            }
            KeyCode::Char('a') => {
                self.add_selected_track();
                true
            }
            KeyCode::Char('d') => {
                self.log("d 只用于从播放队列移除；账号曲目列表不支持移除");
                true
            }
            KeyCode::Tab => {
                self.toggle_focus();
                true
            }
            _ => false,
        }
    }
}
