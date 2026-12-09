//! 本地曲库、每日推荐与“我喜欢的音乐”。

use super::*;
use std::fs;
use std::path::{Path, PathBuf};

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
        self.local_directory = None;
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
                        "本地库为空：按 o 选择音乐文件夹并扫描（索引 {}）",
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

    fn local_picker_start_path(&self) -> PathBuf {
        if let Some(root) = self
            .local_library
            .as_ref()
            .and_then(|library| library.roots().iter().rev().find(|root| root.is_dir()))
        {
            return root.clone();
        }
        if let Some(home) = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
        {
            let music = home.join("Music");
            if music.is_dir() {
                return music;
            }
            if home.is_dir() {
                return home;
            }
        }
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    }

    pub(super) fn open_local_directory_picker(&mut self) {
        let path = self.local_picker_start_path();
        self.open_local_directory_picker_at(path);
    }

    pub(super) fn open_local_directory_picker_at(&mut self, path: PathBuf) {
        match list_local_subdirectories(&path) {
            Ok((path, entries)) => {
                self.local_directory = Some(LocalDirectoryPicker {
                    path,
                    entries,
                    index: 0,
                });
                self.local_browser = LocalBrowser::DirectoryPicker;
                self.mode = Mode::Normal;
                self.error = None;
            }
            Err(error) => {
                let message = format!("无法打开文件夹 {}: {error}", path.display());
                self.error = Some(message.clone());
                self.log(message);
            }
        }
    }

    fn move_local_directory_selection(&mut self, delta: isize) {
        let Some(picker) = self.local_directory.as_mut() else {
            return;
        };
        if picker.entries.is_empty() {
            return;
        }
        picker.index =
            (picker.index as isize + delta).clamp(0, picker.entries.len() as isize - 1) as usize;
    }

    fn enter_selected_local_directory(&mut self) {
        let Some(path) = self
            .local_directory
            .as_ref()
            .and_then(|picker| picker.entries.get(picker.index))
            .cloned()
        else {
            self.log("当前文件夹没有可进入的子目录；按 s 扫描当前目录");
            return;
        };
        self.open_local_directory_picker_at(path);
    }

    fn open_parent_local_directory(&mut self) {
        let Some(path) = self
            .local_directory
            .as_ref()
            .and_then(|picker| picker.path.parent())
            .map(Path::to_path_buf)
        else {
            self.log("已经位于文件系统根目录");
            return;
        };
        self.open_local_directory_picker_at(path);
    }

    fn reload_local_directory(&mut self) {
        let Some((path, index)) = self
            .local_directory
            .as_ref()
            .map(|picker| (picker.path.clone(), picker.index))
        else {
            return;
        };
        match list_local_subdirectories(&path) {
            Ok((path, entries)) => {
                self.local_directory = Some(LocalDirectoryPicker {
                    path,
                    index: index.min(entries.len().saturating_sub(1)),
                    entries,
                });
                self.error = None;
            }
            Err(error) => {
                let message = format!("重新读取文件夹失败 {}: {error}", path.display());
                self.error = Some(message.clone());
                self.log(message);
            }
        }
    }

    pub(super) fn start_local_scan(&mut self, root: PathBuf, tx: &UnboundedSender<AppEvent>) {
        if self.local_scanning {
            self.log("本地扫描正在进行，请等待当前任务完成");
            return;
        }
        let Some(index_path) = self.local_index_path.clone() else {
            let message = "无法确定本地库索引路径（HOME/USERPROFILE 未设置）".to_string();
            self.error = Some(message.clone());
            self.log(message);
            return;
        };
        let root = match fs::canonicalize(&root) {
            Ok(path) => path,
            Err(error) => {
                let message = format!("扫描路径不可读 {}: {error}", root.display());
                self.error = Some(message.clone());
                self.log(message);
                return;
            }
        };
        match fs::metadata(&root) {
            Ok(metadata) if metadata.is_dir() || metadata.is_file() => {}
            Ok(_) => {
                let message = format!("扫描路径不是文件或目录: {}", root.display());
                self.error = Some(message.clone());
                self.log(message);
                return;
            }
            Err(error) => {
                let message = format!("读取扫描路径失败 {}: {error}", root.display());
                self.error = Some(message.clone());
                self.log(message);
                return;
            }
        }

        self.local_scan_seq = self.local_scan_seq.wrapping_add(1);
        let seq = self.local_scan_seq;
        self.local_scanning = true;
        self.local_scan_root = Some(root.clone());
        self.local_directory = None;
        self.local_browser = LocalBrowser::Browse;
        self.mode = Mode::Normal;
        self.error = None;
        self.log(format!("开始扫描本地文件夹：{}", root.display()));

        let task_root = root.clone();
        let tx = tx.clone();
        let _scan_task = tokio::task::spawn_blocking(move || {
            let result =
                (|| -> anyhow::Result<(music_local::LocalLibrary, music_local::ScanReport)> {
                    let mut library = music_local::LocalLibrary::load(&index_path)?;
                    library.set_index_path(Some(index_path.clone()));
                    let report = library.scan(&[task_root])?;
                    library.save()?;
                    Ok((library, report))
                })()
                .map_err(|error| format!("{error:#}"));
            let _ = tx.send(AppEvent::LocalScanDone { seq, root, result });
        });
    }

    pub(super) fn on_local_scan_done(
        &mut self,
        seq: u64,
        root: PathBuf,
        result: Result<(music_local::LocalLibrary, music_local::ScanReport), String>,
    ) {
        if seq != self.local_scan_seq {
            return;
        }
        self.local_scanning = false;
        self.local_scan_root = None;
        match result {
            Ok((library, report)) => {
                self.local_library = Some(library);
                self.apply_local_query();
                self.local_last_scan = Some(LocalScanSummary {
                    root: root.clone(),
                    report: report.clone(),
                });
                for error in report.errors.iter().take(3) {
                    self.log(format!(
                        "扫描跳过 {}: {}",
                        error.path.display(),
                        error.message
                    ));
                }
                let mut message = format!(
                    "扫描完成：发现 {} 首，新增 {}，更新 {}，未变 {}，移除 {}",
                    report.scanned, report.added, report.updated, report.unchanged, report.removed
                );
                if !report.errors.is_empty() {
                    message.push_str(&format!(
                        "；{} 个文件解析失败，已用文件名兜底",
                        report.errors.len()
                    ));
                }
                self.log(message);
                self.error = None;
            }
            Err(error) => {
                let message = format!("扫描本地文件夹失败 {}: {error}", root.display());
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
        self.local_directory = None;
        self.error = None;
    }

    pub(super) fn handle_local_search_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => {
                let keyword = self.local_input.as_str().to_string();
                self.mode = Mode::Normal;
                self.local_query = keyword;
                self.apply_local_query();
            }
            KeyCode::Esc => {
                self.mode = Mode::Normal;
                self.local_input.set(self.local_query.clone());
            }
            _ => {
                self.local_input.handle_key(&key);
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
        if self.local_browser == LocalBrowser::DirectoryPicker {
            return self.handle_local_directory_key(key, tx);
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
            KeyCode::Char('o') => {
                self.open_local_directory_picker();
                true
            }
            KeyCode::Char('/') => {
                self.mode = Mode::LocalSearchInput;
                self.local_input.set(self.local_query.clone());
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

    pub(super) fn handle_local_directory_key(
        &mut self,
        key: KeyEvent,
        tx: &UnboundedSender<AppEvent>,
    ) -> bool {
        match key.code {
            KeyCode::Esc => {
                self.local_directory = None;
                self.local_browser = LocalBrowser::Browse;
                self.error = None;
            }
            KeyCode::Up | KeyCode::Char('k') => self.move_local_directory_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_local_directory_selection(1),
            KeyCode::Home | KeyCode::Char('g') => {
                if let Some(picker) = self.local_directory.as_mut() {
                    picker.index = 0;
                }
            }
            KeyCode::End | KeyCode::Char('G') => {
                if let Some(picker) = self.local_directory.as_mut() {
                    picker.index = picker.entries.len().saturating_sub(1);
                }
            }
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => {
                self.enter_selected_local_directory();
            }
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Backspace => {
                self.open_parent_local_directory();
            }
            KeyCode::Char('s') => {
                if let Some(path) = self
                    .local_directory
                    .as_ref()
                    .map(|picker| picker.path.clone())
                {
                    self.start_local_scan(path, tx);
                }
            }
            KeyCode::Char(' ') => {
                let path = self
                    .local_directory
                    .as_ref()
                    .and_then(|picker| picker.entries.get(picker.index))
                    .cloned()
                    .or_else(|| {
                        self.local_directory
                            .as_ref()
                            .map(|picker| picker.path.clone())
                    });
                if let Some(path) = path {
                    self.start_local_scan(path, tx);
                }
            }
            KeyCode::Char('r') => self.reload_local_directory(),
            _ => return false,
        }
        true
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
                    // 红心名单取不到时传 None：界面据此显示「未知」，
                    // 而不是把满屏曲目标成未红心。
                    daily
                        .map(|tracks| (tracks, liked.ok()))
                        .map_err(|error| format!("{platform_label}每日推荐失败: {error}"))
                }
                TrackBrowser::Liked => platform
                    .liked_songs(0, 1000)
                    .await
                    .map(|tracks| {
                        let ids = tracks.iter().map(|track| track.source_id.clone()).collect();
                        (tracks, Some(ids))
                    })
                    .map_err(|error| format!("{platform_label}喜欢列表失败: {error}")),
                TrackBrowser::Hidden => Ok((Vec::new(), Some(Vec::new()))),
            };
            let _ = tx.send(AppEvent::TrackListDone { seq, view, result });
        });
    }

    pub(super) fn on_track_list_done(
        &mut self,
        seq: u64,
        view: TrackBrowser,
        result: Result<(Vec<Track>, Option<Vec<String>>), String>,
    ) {
        if seq != self.track_list_seq {
            return;
        }
        self.track_list_loading = false;
        self.track_browser = view;
        match result {
            Ok((tracks, liked_ids)) => {
                match liked_ids {
                    Some(ids) => {
                        self.track_liked_ids = ids.into_iter().collect();
                        self.track_liked_platform = Some(self.playlist_platform);
                    }
                    None => {
                        // 名单未知：清空标记，让界面不显示红心，避免误导。
                        self.track_liked_ids.clear();
                        self.track_liked_platform = None;
                        self.log("红心状态读取失败；本页暂不显示红心标记");
                    }
                }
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

    /// 懒加载当前平台的红心曲目 id：仅首次进入歌单详情时请求，
    /// 数据只用于界面标记，失败不影响歌单浏览。
    pub(super) fn ensure_liked_ids(&mut self, tx: &UnboundedSender<AppEvent>) {
        let platform_id = self.playlist_platform;
        if !self.capabilities_for(platform_id).liked_songs {
            return;
        }
        if self.track_liked_platform == Some(platform_id) {
            return;
        }
        self.track_liked_platform = Some(platform_id);
        self.track_liked_ids.clear();

        let platforms = Arc::clone(&self.platforms);
        let platform_label = platform_id.display_name().to_string();
        let tx = tx.clone();
        tokio::spawn(async move {
            let result = match platforms.get(&platform_id) {
                Some(platform) => platform
                    .liked_song_ids()
                    .await
                    .map_err(|error| format!("{platform_label}读取红心列表失败: {error}")),
                None => Err(format!("{platform_label}未注册适配器")),
            };
            let _ = tx.send(AppEvent::LikedIdsDone {
                platform: platform_id,
                result,
            });
        });
    }

    pub(super) fn on_liked_ids_done(
        &mut self,
        platform: PlatformId,
        result: Result<Vec<String>, String>,
    ) {
        if self.track_liked_platform != Some(platform) {
            return;
        }
        match result {
            Ok(ids) => self.track_liked_ids = ids.into_iter().collect(),
            Err(error) => {
                // 失败时放开标记，下次打开歌单详情可以重试。
                self.track_liked_ids.clear();
                self.track_liked_platform = None;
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
        let Some(track) = self.track_list.get(self.track_index).cloned() else {
            return;
        };
        self.toggle_like_for_track(track, tx);
    }

    pub(super) fn toggle_like_for_track(&mut self, track: Track, tx: &UnboundedSender<AppEvent>) {
        if !self.capabilities_for(track.source).liked_write {
            let message = format!("{}未接入红心写操作", track.source.display_name());
            self.error = Some(message.clone());
            self.log(message);
            return;
        }
        if self.track_like_running {
            return;
        }
        self.track_like_running = true;
        self.track_like_seq = self.track_like_seq.wrapping_add(1);
        let seq = self.track_like_seq;
        let track_id = track.source_id.clone();
        self.log(format!(
            "正在更新红心：{} - {}",
            track.title,
            track.artist_names()
        ));
        let platforms = Arc::clone(&self.platforms);
        let platform_id = track.source;
        let platform_label = track.source.display_name().to_string();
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
                platform: platform_id,
                track_id,
                liked,
                result,
            });
        });
    }

    pub(super) fn on_track_like_done(
        &mut self,
        seq: u64,
        platform: PlatformId,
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
                // 红心 id 只对同一平台的名单有意义。名单属于别的平台时不能往集合里
                // 插/删这个 id，否则会污染集合、把别家同名 id 误判成本曲红心。
                if self.track_liked_platform == Some(platform) {
                    if liked {
                        self.track_liked_ids.insert(track_id.clone());
                    } else {
                        self.track_liked_ids.remove(&track_id);
                    }
                }
                if liked {
                    self.log(format!("已为歌曲 {track_id} 点红心"));
                } else {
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
                self.input.set(self.query.clone());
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

fn list_local_subdirectories(path: &Path) -> Result<(PathBuf, Vec<PathBuf>), String> {
    let path = fs::canonicalize(path).map_err(|error| format!("路径不存在或不可读: {error}"))?;
    let metadata = fs::metadata(&path).map_err(|error| format!("读取目录失败: {error}"))?;
    if !metadata.is_dir() {
        return Err("不是文件夹".to_string());
    }
    let entries = fs::read_dir(&path).map_err(|error| format!("读取目录失败: {error}"))?;
    let mut directories = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let entry_path = entry.path();
        if entry_path.is_dir() {
            directories.push(entry_path);
        }
    }
    directories.sort_by_key(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    Ok((path, directories))
}
