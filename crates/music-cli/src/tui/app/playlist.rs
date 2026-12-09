//! 歌单浏览、搜索与写操作。

use super::*;

impl App {
    pub(super) fn prepare_playlist_list(&mut self, view: PlaylistBrowser) -> u64 {
        self.playlist_list_seq = self.playlist_list_seq.wrapping_add(1);
        let seq = self.playlist_list_seq;
        self.playlist_detail_seq = self.playlist_detail_seq.wrapping_add(1);
        self.playlist_browser = view;
        self.playlist_loading = true;
        self.playlist_detail_loading = false;
        self.error = None;
        self.playlist_results.clear();
        self.playlist_index = 0;
        self.selected_playlist = None;
        self.playlist_tracks.clear();
        self.playlist_track_index = 0;
        self.mode = Mode::Normal;
        seq
    }

    pub(super) fn start_playlist_search(
        &mut self,
        keyword: String,
        tx: &UnboundedSender<AppEvent>,
    ) {
        let keyword = keyword.trim().to_string();
        if keyword.is_empty() {
            self.prepare_playlist_list(PlaylistBrowser::Search);
            self.playlist_loading = false;
            self.playlist_query.clear();
            return;
        }
        let seq = self.prepare_playlist_list(PlaylistBrowser::Search);
        self.playlist_query = keyword.clone();
        let platform_label = self.playlist_platform.display_name().to_string();
        let platform_id = self.playlist_platform;
        self.log(format!("搜索{platform_label}歌单: {keyword}"));

        let platforms = Arc::clone(&self.platforms);
        let tx = tx.clone();
        tokio::spawn(async move {
            let result = match platforms.get(&platform_id) {
                Some(platform) => platform
                    .search_playlists(&keyword, 30, 0)
                    .await
                    .map_err(|error| format!("{platform_label}歌单搜索失败: {error}")),
                None => Err(format!("{platform_label}未注册适配器")),
            };
            let _ = tx.send(AppEvent::PlaylistListDone {
                seq,
                view: PlaylistBrowser::Search,
                keyword: Some(keyword),
                result,
            });
        });
    }

    pub(super) fn load_playlist_view(
        &mut self,
        view: PlaylistBrowser,
        tx: &UnboundedSender<AppEvent>,
    ) {
        if !self.ensure_playlist_view_supported(view) {
            return;
        }
        self.local_browser = LocalBrowser::Hidden;
        self.focus = Focus::Results;
        match view {
            PlaylistBrowser::Search => {
                if self.playlist_query.trim().is_empty() {
                    self.prepare_playlist_list(PlaylistBrowser::Search);
                    self.playlist_loading = false;
                } else {
                    let keyword = self.playlist_query.clone();
                    self.start_playlist_search(keyword, tx);
                }
            }
            PlaylistBrowser::Mine | PlaylistBrowser::Square | PlaylistBrowser::Toplist => {
                let seq = self.prepare_playlist_list(view);
                self.log(format!(
                    "加载{} · {}…",
                    playlist_view_label(view),
                    self.playlist_platform.display_name()
                ));
                let platforms = Arc::clone(&self.platforms);
                let platform_id = self.playlist_platform;
                let platform_label = self.playlist_platform.display_name().to_string();
                let tx = tx.clone();
                tokio::spawn(async move {
                    let result = match platforms.get(&platform_id) {
                        Some(platform) => match view {
                            PlaylistBrowser::Mine => platform.my_playlists(None, 0).await,
                            PlaylistBrowser::Square => {
                                platform.playlist_square("全部", "hot", 50, 0).await
                            }
                            PlaylistBrowser::Toplist => platform.toplist().await,
                            _ => Ok(Vec::new()),
                        }
                        .map_err(|error| {
                            format!("{platform_label}{}失败: {error}", playlist_view_label(view))
                        }),
                        None => Err(format!("{platform_label}未注册适配器")),
                    };
                    let _ = tx.send(AppEvent::PlaylistListDone {
                        seq,
                        view,
                        keyword: None,
                        result,
                    });
                });
            }
            PlaylistBrowser::Detail | PlaylistBrowser::Hidden => {}
        }
    }

    pub(super) fn on_playlist_list_done(
        &mut self,
        seq: u64,
        view: PlaylistBrowser,
        keyword: Option<String>,
        result: Result<Vec<Playlist>, String>,
    ) {
        if seq != self.playlist_list_seq {
            return;
        }
        self.playlist_loading = false;
        self.playlist_browser = view;
        if let Some(keyword) = keyword {
            self.playlist_query = keyword;
        }
        match result {
            Ok(playlists) => {
                if playlists.is_empty() {
                    self.error = Some(format!("{}为空", playlist_view_label(view)));
                    self.log(format!("{}没有结果", playlist_view_label(view)));
                } else {
                    self.log(format!(
                        "{}：{} 个",
                        playlist_view_label(view),
                        playlists.len()
                    ));
                }
                self.playlist_results = playlists;
                self.playlist_index = 0;
            }
            Err(error) => {
                self.error = Some(error.clone());
                self.log(error);
                self.playlist_results.clear();
                self.playlist_index = 0;
            }
        }
    }

    pub(super) fn open_selected_playlist(&mut self, tx: &UnboundedSender<AppEvent>) {
        self.open_selected_playlist_with_intent(tx, PlaylistDetailIntent::View);
    }

    pub(super) fn open_selected_playlist_with_intent(
        &mut self,
        tx: &UnboundedSender<AppEvent>,
        intent: PlaylistDetailIntent,
    ) {
        let Some(playlist) = self.playlist_results.get(self.playlist_index).cloned() else {
            if matches!(
                intent,
                PlaylistDetailIntent::QueueAll | PlaylistDetailIntent::ReplaceQueue
            ) {
                self.log("当前没有可加入队列的歌单");
            }
            return;
        };
        if self.playlist_browser != PlaylistBrowser::Detail {
            self.playlist_origin = self.playlist_browser;
        }
        self.playlist_browser = PlaylistBrowser::Detail;
        let action = match intent {
            PlaylistDetailIntent::QueueAll => "加载歌单并加入队列",
            PlaylistDetailIntent::ReplaceQueue => "加载歌单并替换播放队列",
            PlaylistDetailIntent::View => "加载歌单",
        };
        self.log(format!(
            "{action}: {} ({})",
            playlist.title, playlist.playlist_id
        ));
        self.load_playlist_detail(playlist.playlist_id, tx, intent);
    }

    pub(super) fn load_playlist_detail(
        &mut self,
        playlist_id: String,
        tx: &UnboundedSender<AppEvent>,
        intent: PlaylistDetailIntent,
    ) {
        self.playlist_detail_seq += 1;
        let seq = self.playlist_detail_seq;
        self.playlist_detail_loading = true;
        self.selected_playlist = None;
        self.playlist_tracks.clear();
        self.playlist_track_index = 0;
        self.error = None;
        // 曲目列表要显示红心状态，顺手把该平台的红心 id 拉一次（已加载则跳过）。
        self.ensure_liked_ids(tx);

        let platforms = Arc::clone(&self.platforms);
        let platform_id = self.playlist_platform;
        let platform_label = self.playlist_platform.display_name().to_string();
        let tx = tx.clone();
        tokio::spawn(async move {
            let result = match platforms.get(&platform_id) {
                Some(platform) => platform
                    .playlist_detail_with_tracks(&playlist_id)
                    .await
                    .map_err(|error| format!("{platform_label}歌单详情失败: {error}")),
                None => Err(format!("{platform_label}未注册适配器")),
            };
            let _ = tx.send(AppEvent::PlaylistDetailDone {
                seq,
                intent,
                result,
            });
        });
    }

    pub(super) fn on_playlist_detail_done(
        &mut self,
        seq: u64,
        intent: PlaylistDetailIntent,
        result: Result<(PlaylistDetail, Vec<Track>), String>,
    ) {
        if seq != self.playlist_detail_seq {
            return;
        }
        self.playlist_detail_loading = false;
        match result {
            Ok((detail, tracks)) => {
                let expected = detail
                    .playlist
                    .track_count
                    .map(|count| count as usize)
                    .unwrap_or(tracks.len());
                if expected > tracks.len() {
                    self.log(format!(
                        "歌单「{}」详情标注 {} 首，已加载 {} 首；{} 首未加载（可能下架、无音源或上游分页未返回）",
                        detail.playlist.title,
                        expected,
                        tracks.len(),
                        expected - tracks.len()
                    ));
                } else {
                    self.log(format!(
                        "歌单「{}」共 {} 首",
                        detail.playlist.title,
                        tracks.len()
                    ));
                }
                if let Some(item) = self
                    .playlist_results
                    .iter_mut()
                    .find(|item| item.playlist_id == detail.playlist.playlist_id)
                {
                    *item = detail.playlist.clone();
                }
                self.selected_playlist = Some(detail);
                self.playlist_tracks = tracks;
                self.playlist_track_index = 0;
                self.playlist_browser = PlaylistBrowser::Detail;
                match intent {
                    PlaylistDetailIntent::QueueAll => self.add_all_playlist_tracks(),
                    PlaylistDetailIntent::ReplaceQueue => self.replace_all_playlist_tracks(),
                    PlaylistDetailIntent::View => {}
                }
            }
            Err(error) => {
                self.error = Some(error.clone());
                self.log(error);
                self.playlist_tracks.clear();
                self.playlist_track_index = 0;
            }
        }
    }

    pub(super) fn open_playlist_prompt(&mut self, kind: PlaylistPromptKind, initial: String) {
        if !self.ensure_playlist_write_supported() {
            return;
        }
        self.playlist_prompt = Some(kind);
        self.playlist_prompt_input.set(initial);
        self.mode = Mode::PlaylistManageInput;
    }

    pub(super) fn submit_playlist_prompt(&mut self, tx: &UnboundedSender<AppEvent>) {
        let Some(kind) = self.playlist_prompt.take() else {
            self.mode = Mode::Normal;
            return;
        };
        self.mode = Mode::Normal;
        let value = self.playlist_prompt_input.take();
        let value = value.trim().to_string();
        match kind {
            PlaylistPromptKind::Create { private } => {
                if value.is_empty() {
                    self.error = Some("歌单名称不能为空".into());
                    return;
                }
                self.spawn_playlist_action(
                    PlaylistMutation::Created,
                    "歌单已创建",
                    tx,
                    PlaylistAction::Create {
                        name: value,
                        private,
                    },
                );
            }
            PlaylistPromptKind::Rename { id } => {
                if value.is_empty() {
                    self.error = Some("歌单名称不能为空".into());
                    return;
                }
                self.spawn_playlist_action(
                    PlaylistMutation::Changed {
                        playlist_id: id.clone(),
                    },
                    "歌单已重命名",
                    tx,
                    PlaylistAction::Rename { id, name: value },
                );
            }
            PlaylistPromptKind::Description { id } => {
                self.spawn_playlist_action(
                    PlaylistMutation::Changed {
                        playlist_id: id.clone(),
                    },
                    "歌单描述已更新",
                    tx,
                    PlaylistAction::Desc { id, text: value },
                );
            }
            PlaylistPromptKind::Tags { id } => {
                let tags = split_playlist_tags(&value);
                self.spawn_playlist_action(
                    PlaylistMutation::Changed {
                        playlist_id: id.clone(),
                    },
                    "歌单标签已更新",
                    tx,
                    PlaylistAction::Tags { id, tags },
                );
            }
            PlaylistPromptKind::AddTracks { id } => {
                let track_ids = split_track_ids(&value);
                if track_ids.is_empty() {
                    self.error = Some("至少输入一个歌曲 id".into());
                    return;
                }
                self.spawn_playlist_action(
                    PlaylistMutation::Changed {
                        playlist_id: id.clone(),
                    },
                    format!("已添加 {} 首歌", track_ids.len()),
                    tx,
                    PlaylistAction::Add { id, track_ids },
                );
            }
            PlaylistPromptKind::Delete { id, .. } => {
                if !value.eq_ignore_ascii_case("yes") {
                    self.log("已取消删除歌单");
                    return;
                }
                self.spawn_playlist_action(
                    PlaylistMutation::Deleted {
                        playlist_id: id.clone(),
                    },
                    "歌单已删除",
                    tx,
                    PlaylistAction::Delete { id },
                );
            }
            PlaylistPromptKind::RemoveTrack { id, track_id, name } => {
                if !value.eq_ignore_ascii_case("yes") {
                    self.log("已取消移除曲目");
                    return;
                }
                self.spawn_playlist_action(
                    PlaylistMutation::Changed {
                        playlist_id: id.clone(),
                    },
                    format!("已从歌单移除：{name}"),
                    tx,
                    PlaylistAction::RemoveTrack { id, track_id },
                );
            }
        }
    }

    pub(super) fn spawn_playlist_action(
        &mut self,
        mutation: PlaylistMutation,
        message: impl Into<String>,
        tx: &UnboundedSender<AppEvent>,
        action: PlaylistAction,
    ) {
        // 写操作会真正改动线上歌单：上一次还没落地时不让再发一个，否则前一个回包
        // 因 seq 失效被丢弃，界面状态就会和平台侧不一致。
        if self.playlist_action_running {
            self.log("上一个歌单操作还在提交，请稍候再试");
            return;
        }
        self.playlist_action_seq = self.playlist_action_seq.wrapping_add(1);
        let seq = self.playlist_action_seq;
        self.playlist_action_running = true;
        self.error = None;
        self.log("正在提交歌单操作…");

        let message = message.into();
        let platforms = Arc::clone(&self.platforms);
        let platform_id = self.playlist_platform;
        let platform_label = self.playlist_platform.display_name().to_string();
        let tx = tx.clone();
        tokio::spawn(async move {
            let result = match platforms.get(&platform_id) {
                Some(platform) => run_playlist_action(platform.as_ref(), action)
                    .await
                    .map_err(|error| error.to_string()),
                None => Err(format!("{platform_label}未注册适配器")),
            };
            let _ = tx.send(AppEvent::PlaylistActionDone {
                seq,
                mutation,
                message,
                result,
            });
        });
    }

    pub(super) fn on_playlist_action_done(
        &mut self,
        seq: u64,
        mutation: PlaylistMutation,
        message: String,
        result: Result<(), String>,
        tx: &UnboundedSender<AppEvent>,
    ) {
        if seq != self.playlist_action_seq {
            return;
        }
        self.playlist_action_running = false;
        match result {
            Ok(()) => {
                self.log(message);
                match mutation {
                    PlaylistMutation::Created => {
                        self.load_playlist_view(PlaylistBrowser::Mine, tx);
                    }
                    PlaylistMutation::Changed { playlist_id } => {
                        if self.playlist_browser == PlaylistBrowser::Detail {
                            self.load_playlist_detail(playlist_id, tx, PlaylistDetailIntent::View);
                        } else {
                            let view = self.playlist_browser;
                            self.load_playlist_view(view, tx);
                        }
                    }
                    PlaylistMutation::Deleted { playlist_id } => {
                        self.playlist_results
                            .retain(|item| item.playlist_id != playlist_id);
                        self.selected_playlist = None;
                        self.playlist_tracks.clear();
                        self.playlist_track_index = 0;
                        let view = match self.playlist_origin {
                            PlaylistBrowser::Search
                            | PlaylistBrowser::Mine
                            | PlaylistBrowser::Square
                            | PlaylistBrowser::Toplist => self.playlist_origin,
                            _ => PlaylistBrowser::Mine,
                        };
                        self.load_playlist_view(view, tx);
                    }
                }
            }
            Err(error) => {
                self.error = Some(error.clone());
                self.log(error);
            }
        }
    }

    pub(super) fn prompt_rename_playlist(&mut self) {
        let Some(detail) = self.selected_playlist.as_ref() else {
            let hint = self.playlist_detail_missing_hint();
            self.log(hint);
            return;
        };
        self.open_playlist_prompt(
            PlaylistPromptKind::Rename {
                id: detail.playlist.playlist_id.clone(),
            },
            detail.playlist.title.clone(),
        );
    }

    pub(super) fn prompt_playlist_description(&mut self) {
        let Some(detail) = self.selected_playlist.as_ref() else {
            let hint = self.playlist_detail_missing_hint();
            self.log(hint);
            return;
        };
        self.open_playlist_prompt(
            PlaylistPromptKind::Description {
                id: detail.playlist.playlist_id.clone(),
            },
            detail.description.clone().unwrap_or_default(),
        );
    }

    pub(super) fn prompt_playlist_tags(&mut self) {
        let Some(detail) = self.selected_playlist.as_ref() else {
            let hint = self.playlist_detail_missing_hint();
            self.log(hint);
            return;
        };
        self.open_playlist_prompt(
            PlaylistPromptKind::Tags {
                id: detail.playlist.playlist_id.clone(),
            },
            detail.tags.join(","),
        );
    }

    pub(super) fn prompt_add_playlist_tracks(&mut self) {
        let Some(detail) = self.selected_playlist.as_ref() else {
            let hint = self.playlist_detail_missing_hint();
            self.log(hint);
            return;
        };
        self.open_playlist_prompt(
            PlaylistPromptKind::AddTracks {
                id: detail.playlist.playlist_id.clone(),
            },
            String::new(),
        );
    }

    pub(super) fn prompt_delete_playlist(&mut self) {
        let Some(detail) = self.selected_playlist.as_ref() else {
            let hint = self.playlist_detail_missing_hint();
            self.log(hint);
            return;
        };
        self.open_playlist_prompt(
            PlaylistPromptKind::Delete {
                id: detail.playlist.playlist_id.clone(),
                title: detail.playlist.title.clone(),
            },
            String::new(),
        );
    }

    pub(super) fn toggle_playlist_subscribed(&mut self, tx: &UnboundedSender<AppEvent>) {
        if !self.ensure_playlist_write_supported() {
            return;
        }
        let Some(detail) = self.selected_playlist.as_ref() else {
            let hint = self.playlist_detail_missing_hint();
            self.log(hint);
            return;
        };
        let id = detail.playlist.playlist_id.clone();
        let subscribed = !detail.subscribed;
        let message = if subscribed {
            "已收藏歌单"
        } else {
            "已取消收藏歌单"
        };
        self.spawn_playlist_action(
            PlaylistMutation::Changed {
                playlist_id: id.clone(),
            },
            message,
            tx,
            PlaylistAction::Subscribe { id, subscribed },
        );
    }

    /// 从歌单移除曲目：线上删除不可撤销，先弹确认框而不是按一下就提交。
    pub(super) fn remove_selected_playlist_track(&mut self) {
        if !self.ensure_playlist_write_supported() {
            return;
        }
        let Some(detail) = self.selected_playlist.as_ref() else {
            self.log("当前没有选中的歌单");
            return;
        };
        let Some(track) = self.playlist_tracks.get(self.playlist_track_index) else {
            self.log("当前歌单没有选中的曲目");
            return;
        };
        self.open_playlist_prompt(
            PlaylistPromptKind::RemoveTrack {
                id: detail.playlist.playlist_id.clone(),
                track_id: track.source_id.clone(),
                name: track.title.clone(),
            },
            String::new(),
        );
    }

    pub(super) fn handle_playlist_search_key(
        &mut self,
        key: KeyEvent,
        tx: &UnboundedSender<AppEvent>,
    ) {
        match key.code {
            KeyCode::Enter => {
                let keyword = self.playlist_input.as_str().to_string();
                self.mode = Mode::Normal;
                self.start_playlist_search(keyword, tx);
            }
            KeyCode::Esc => {
                self.mode = Mode::Normal;
                self.playlist_input.set(self.playlist_query.clone());
            }
            _ => {
                self.playlist_input.handle_key(&key);
            }
        }
    }

    pub(super) fn handle_playlist_manage_key(
        &mut self,
        key: KeyEvent,
        tx: &UnboundedSender<AppEvent>,
    ) {
        match key.code {
            KeyCode::Enter => self.submit_playlist_prompt(tx),
            KeyCode::Esc => {
                self.mode = Mode::Normal;
                self.playlist_prompt = None;
                self.playlist_prompt_input.clear();
                self.log("已取消歌单操作");
            }
            _ => {
                self.playlist_prompt_input.handle_key(&key);
            }
        }
    }

    pub(super) fn handle_playlist_key(
        &mut self,
        key: KeyEvent,
        tx: &UnboundedSender<AppEvent>,
    ) -> bool {
        if self.focus == Focus::Queue {
            return false;
        }
        match self.playlist_browser {
            PlaylistBrowser::Hidden => false,
            PlaylistBrowser::Search
            | PlaylistBrowser::Mine
            | PlaylistBrowser::Square
            | PlaylistBrowser::Toplist => match key.code {
                KeyCode::Esc => {
                    self.playlist_list_seq = self.playlist_list_seq.wrapping_add(1);
                    self.playlist_loading = false;
                    self.playlist_browser = PlaylistBrowser::Hidden;
                    self.error = None;
                    true
                }
                KeyCode::Char('p') => {
                    self.open_playlist_search_input();
                    true
                }
                KeyCode::Char('m') => {
                    self.load_playlist_view(PlaylistBrowser::Mine, tx);
                    true
                }
                KeyCode::Char('f') => {
                    self.load_playlist_view(PlaylistBrowser::Square, tx);
                    true
                }
                KeyCode::Char('t') => {
                    self.load_playlist_view(PlaylistBrowser::Toplist, tx);
                    true
                }
                KeyCode::Char('u') => {
                    let view = self.playlist_browser;
                    self.load_playlist_view(view, tx);
                    true
                }
                KeyCode::Char('N') => {
                    self.open_playlist_prompt(
                        PlaylistPromptKind::Create { private: false },
                        String::new(),
                    );
                    true
                }
                KeyCode::Char('P') => {
                    self.open_playlist_prompt(
                        PlaylistPromptKind::Create { private: true },
                        String::new(),
                    );
                    true
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.move_playlist_selection(-1);
                    true
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.move_playlist_selection(1);
                    true
                }
                KeyCode::Home | KeyCode::Char('g') => {
                    self.playlist_index = 0;
                    true
                }
                KeyCode::End | KeyCode::Char('G') => {
                    self.playlist_index = self.playlist_results.len().saturating_sub(1);
                    true
                }
                KeyCode::Enter => {
                    self.open_selected_playlist(tx);
                    true
                }
                KeyCode::Char('a') => {
                    self.open_selected_playlist_with_intent(tx, PlaylistDetailIntent::QueueAll);
                    true
                }
                KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.open_selected_playlist_with_intent(tx, PlaylistDetailIntent::ReplaceQueue);
                    true
                }
                KeyCode::Char('d') => {
                    self.log("d 只用于从播放队列移除；歌单列表不支持移除");
                    true
                }
                KeyCode::Tab => {
                    self.toggle_focus();
                    true
                }
                _ => false,
            },
            PlaylistBrowser::Detail => match key.code {
                KeyCode::Esc => {
                    self.playlist_detail_seq = self.playlist_detail_seq.wrapping_add(1);
                    self.playlist_detail_loading = false;
                    self.playlist_browser = self.playlist_origin;
                    self.error = None;
                    true
                }
                KeyCode::Char('p') => {
                    self.open_playlist_search_input();
                    true
                }
                KeyCode::Char('m') => {
                    self.load_playlist_view(PlaylistBrowser::Mine, tx);
                    true
                }
                KeyCode::Char('f') => {
                    self.load_playlist_view(PlaylistBrowser::Square, tx);
                    true
                }
                KeyCode::Char('t') => {
                    self.load_playlist_view(PlaylistBrowser::Toplist, tx);
                    true
                }
                KeyCode::Char('u') => {
                    if let Some(id) = self
                        .selected_playlist
                        .as_ref()
                        .map(|detail| detail.playlist.playlist_id.clone())
                    {
                        self.load_playlist_detail(id, tx, PlaylistDetailIntent::View);
                    }
                    true
                }
                KeyCode::Char('N') => {
                    self.open_playlist_prompt(
                        PlaylistPromptKind::Create { private: false },
                        String::new(),
                    );
                    true
                }
                KeyCode::Char('P') => {
                    self.open_playlist_prompt(
                        PlaylistPromptKind::Create { private: true },
                        String::new(),
                    );
                    true
                }
                KeyCode::Char('e') => {
                    if self.can_manage_current_playlist() {
                        self.prompt_rename_playlist();
                    } else {
                        self.reject_playlist_edit();
                    }
                    true
                }
                KeyCode::Char('i') => {
                    if self.can_manage_current_playlist() {
                        self.prompt_playlist_description();
                    } else {
                        self.reject_playlist_edit();
                    }
                    true
                }
                KeyCode::Char('T') => {
                    if self.can_manage_current_playlist() {
                        self.prompt_playlist_tags();
                    } else {
                        self.reject_playlist_edit();
                    }
                    true
                }
                KeyCode::Char('A') => {
                    if self.can_manage_current_playlist() {
                        self.prompt_add_playlist_tracks();
                    } else {
                        self.reject_playlist_edit();
                    }
                    true
                }
                KeyCode::Char('x') => {
                    if self.can_manage_current_playlist() {
                        self.remove_selected_playlist_track();
                    } else {
                        self.reject_playlist_edit();
                    }
                    true
                }
                KeyCode::Char('D') => {
                    if self.can_manage_current_playlist() {
                        self.prompt_delete_playlist();
                    } else {
                        self.reject_playlist_edit();
                    }
                    true
                }
                KeyCode::Char('S') => {
                    self.toggle_playlist_subscribed(tx);
                    true
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.move_playlist_selection(-1);
                    true
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.move_playlist_selection(1);
                    true
                }
                KeyCode::Home | KeyCode::Char('g') => {
                    self.playlist_track_index = 0;
                    true
                }
                KeyCode::End | KeyCode::Char('G') => {
                    self.playlist_track_index = self.playlist_tracks.len().saturating_sub(1);
                    true
                }
                KeyCode::Enter => {
                    self.play_selected_playlist_track(tx);
                    true
                }
                KeyCode::Char('L') => {
                    if let Some(track) =
                        self.playlist_tracks.get(self.playlist_track_index).cloned()
                    {
                        self.toggle_like_for_track(track, tx);
                    } else {
                        self.log("当前歌单没有可切换红心的曲目");
                    }
                    true
                }
                KeyCode::Char('a') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.add_all_playlist_tracks();
                    true
                }
                KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.replace_all_playlist_tracks();
                    true
                }
                KeyCode::Char('a') => {
                    self.add_selected_playlist_track();
                    true
                }
                KeyCode::Char('d') => {
                    self.log("歌单曲目请用 x 从歌单移除；d 只用于播放队列");
                    true
                }
                KeyCode::Tab => {
                    self.toggle_focus();
                    true
                }
                _ => false,
            },
        }
    }

    pub(super) fn open_playlist_search_input(&mut self) {
        self.local_browser = LocalBrowser::Hidden;
        self.mode = Mode::PlaylistSearchInput;
        self.focus = Focus::Results;
        self.playlist_input.set(self.playlist_query.clone());
    }

    pub(super) fn ensure_playlist_view_supported(&mut self, view: PlaylistBrowser) -> bool {
        let capabilities = self.capabilities_for(self.playlist_platform);
        let supported = match view {
            PlaylistBrowser::Search => capabilities.playlist_search,
            PlaylistBrowser::Mine => capabilities.my_playlists,
            PlaylistBrowser::Square => capabilities.playlist_square,
            PlaylistBrowser::Toplist => capabilities.toplist,
            PlaylistBrowser::Detail | PlaylistBrowser::Hidden => true,
        };
        if supported {
            return true;
        }
        let feature = match view {
            PlaylistBrowser::Search => "歌单搜索",
            PlaylistBrowser::Mine => "我的歌单",
            PlaylistBrowser::Square => "歌单广场",
            PlaylistBrowser::Toplist => "官方榜单",
            _ => return true,
        };
        let message = format!(
            "{}{}尚未接入；请用 p 搜索或 m 我的歌单",
            self.playlist_platform.display_name(),
            feature
        );
        self.error = Some(message.clone());
        self.log(message);
        false
    }

    /// 详情还没就绪时给一句提示，避免按键按下去毫无反应。
    fn playlist_detail_missing_hint(&self) -> &'static str {
        if self.playlist_detail_loading {
            "歌单详情还在加载，请稍候"
        } else {
            "当前没有选中的歌单"
        }
    }

    pub(super) fn ensure_playlist_write_supported(&mut self) -> bool {
        if self.capabilities_for(self.playlist_platform).playlist_write {
            return true;
        }
        let message = format!(
            "{}歌单写操作尚未接入；仅支持只读浏览",
            self.playlist_platform.display_name()
        );
        self.error = Some(message.clone());
        self.log(message);
        false
    }

    /// 只有从“我的歌单”进入的详情才展示编辑入口。
    ///
    /// 平台状态目前只暴露昵称，不能可靠地把 `creator_id` 与当前账号匹配，
    /// 因此用入口来源做保守判断，避免在他人歌单上展示会必然失败的写操作。
    pub(crate) fn can_manage_current_playlist(&self) -> bool {
        self.playlist_browser == PlaylistBrowser::Detail
            && self.playlist_origin == PlaylistBrowser::Mine
    }

    fn reject_playlist_edit(&mut self) {
        self.log("这是他人的歌单；只支持播放、整单入队与收藏");
    }

    pub(super) fn move_playlist_selection(&mut self, delta: isize) {
        let (index, len) = if self.playlist_browser == PlaylistBrowser::Detail {
            (&mut self.playlist_track_index, self.playlist_tracks.len())
        } else {
            (&mut self.playlist_index, self.playlist_results.len())
        };
        if len == 0 {
            return;
        }
        *index = (*index as isize + delta).clamp(0, len as isize - 1) as usize;
    }

    pub(super) fn play_selected_playlist_track(&mut self, tx: &UnboundedSender<AppEvent>) {
        let Some(track) = self.playlist_tracks.get(self.playlist_track_index).cloned() else {
            self.log("当前歌单没有选中的曲目");
            return;
        };
        self.play_track(track, tx);
    }

    pub(super) fn add_selected_playlist_track(&mut self) {
        let Some(track) = self.playlist_tracks.get(self.playlist_track_index).cloned() else {
            self.log("当前歌单没有选中的曲目");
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

    pub(super) fn add_all_playlist_tracks(&mut self) {
        if self.playlist_tracks.is_empty() {
            self.log("当前歌单没有可加入队列的曲目");
            return;
        }
        let title = self
            .selected_playlist
            .as_ref()
            .map(|detail| detail.playlist.title.clone())
            .unwrap_or_else(|| "当前歌单".into());
        let count = self.playlist_tracks.len();
        let first = self.queue.len();
        for track in &self.playlist_tracks {
            self.queue.push(track.clone());
        }
        self.queue_index = first;
        self.log(format!("已把歌单「{title}」的 {count} 首加入播放队列"));
    }

    pub(super) fn replace_all_playlist_tracks(&mut self) {
        if self.playlist_tracks.is_empty() {
            self.log("当前歌单没有可替换播放队列的曲目");
            return;
        }
        let title = self
            .selected_playlist
            .as_ref()
            .map(|detail| detail.playlist.title.clone())
            .unwrap_or_else(|| "当前歌单".into());
        let count = self.playlist_tracks.len();
        let had_playback = self.now_playing.is_some();
        self.queue.replace_all(self.playlist_tracks.clone());
        self.queue_index = 0;
        if had_playback {
            self.clear_stopped_playback();
        }
        self.dirty = true;
        self.log(format!(
            "已用歌单「{title}」的 {count} 首替换播放队列；按 Space 播放第一首"
        ));
    }
}
