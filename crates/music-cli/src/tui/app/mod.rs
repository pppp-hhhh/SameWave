//! TUI 状态与键盘交互；网络任务集中在 `service`。

use super::TuiOptions;
use crate::app::Platforms;
use crate::qr;
use anyhow::{anyhow, Result};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use music_core::{
    AlbumDetail, ArtistDetail, Availability, LoginMethod, MvDetail, Platform, PlatformError,
    PlatformId, PlatformStatus, Playlist, PlaylistDetail, Quality, SearchCategory, SearchHit,
    SearchQuery, Track,
};
use music_player::lyric_sync::LyricCursor;
use music_player::play::{AudioPlayer, PlaybackSnapshot, PlaybackState};
use music_player::queue::{PlayQueue, RepeatMode};
use music_store::persist::{
    self as session_store, PlaybackSession as StoredSession, RepeatMode as StoredRepeatMode,
};
use service::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;

const LOGIN_START_WATCHDOG: Duration = Duration::from_secs(25);
/// 帮助页 PageUp / PageDown 与空格翻页的步长（行）。
const HELP_PAGE_STEP: usize = 12;

mod catalog;
mod input;
mod library;
mod login;
mod playback;
mod playlist;
mod search;
mod service;
mod state;
mod system;

pub(crate) use input::{char_width, text_width, TextInput};
pub(crate) use state::*;

pub(crate) struct App {
    pub platforms: Arc<Platforms>,
    pub player: AudioPlayer,

    pub quality: Quality,
    pub order: Vec<PlatformId>,
    pub kugou_live: bool,

    pub statuses: HashMap<PlatformId, PlatformStatus>,
    pub status_errors: HashMap<PlatformId, String>,
    pub status_loading: bool,

    pub mode: Mode,
    pub focus: Focus,
    pub query: String,
    pub input: TextInput,
    /// 本次统一搜索的全部结果；按 `source` 拆分到三列展示。
    pub search_items: Vec<SearchItem>,
    /// 全局平台作用域；`None` 表示全部平台。
    pub platform_scope: Option<PlatformId>,
    /// `--only` 锁定的作用域，不允许在 TUI 内切换。
    pub scope_locked: bool,
    /// 当前选中的搜索结果列。
    pub result_platform: Option<PlatformId>,
    /// 每个平台列各自记住的选择位置。
    pub result_indices: HashMap<PlatformId, usize>,
    pub queue: PlayQueue,
    pub queue_index: usize,

    pub catalog_browser: CatalogBrowser,
    pub catalog_origin: CatalogBrowser,
    pub catalog_query: String,
    pub catalog_input: TextInput,
    pub catalog_results: Vec<CatalogItem>,
    pub catalog_index: usize,
    pub selected_album: Option<AlbumDetail>,
    pub selected_artist: Option<ArtistDetail>,
    pub selected_mv: Option<MvDetail>,
    pub catalog_tracks: Vec<Track>,
    pub catalog_track_index: usize,
    pub mv_quality_index: usize,
    pub catalog_section: CatalogSection,
    pub catalog_album_index: usize,
    pub catalog_loading: bool,
    pub catalog_detail_loading: bool,

    pub playlist_browser: PlaylistBrowser,
    pub playlist_origin: PlaylistBrowser,
    pub playlist_platform: PlatformId,
    pub playlist_query: String,
    pub playlist_input: TextInput,
    pub playlist_results: Vec<Playlist>,
    pub playlist_index: usize,
    pub selected_playlist: Option<PlaylistDetail>,
    pub playlist_tracks: Vec<Track>,
    pub playlist_track_index: usize,
    pub playlist_loading: bool,
    pub playlist_detail_loading: bool,
    pub playlist_action_running: bool,
    pub playlist_prompt: Option<PlaylistPromptKind>,
    pub playlist_prompt_input: TextInput,

    pub track_browser: TrackBrowser,
    pub track_list: Vec<Track>,
    pub track_index: usize,
    pub track_list_loading: bool,
    pub track_like_running: bool,
    pub track_liked_ids: HashSet<String>,
    /// `track_liked_ids` 对应的平台；为空表示尚未加载，界面不应据此标记红心。
    pub track_liked_platform: Option<PlatformId>,

    pub local_browser: LocalBrowser,
    pub local_library: Option<music_local::LocalLibrary>,
    pub local_tracks: Vec<music_local::LocalTrack>,
    pub local_index: usize,
    pub local_query: String,
    pub local_input: TextInput,
    pub local_index_path: Option<PathBuf>,
    pub local_directory: Option<LocalDirectoryPicker>,
    pub local_scanning: bool,
    pub local_scan_root: Option<PathBuf>,
    pub local_last_scan: Option<LocalScanSummary>,

    pub now_playing: Option<NowPlaying>,
    pub preparing: bool,
    pub lyrics: LyricsState,
    pub snapshot: PlaybackSnapshot,
    pub login: LoginState,
    pub login_flow: LoginFlow,
    login_started_at: Option<std::time::Instant>,

    pub logs: Vec<String>,
    pub error: Option<String>,
    pub search_loading: bool,
    pub show_help: bool,
    /// 帮助页顶部行偏移；帮助内容可能超过终端高度，需要滚动才能看全。
    pub help_scroll: usize,
    pub tick_count: u64,
    pub dirty: bool,
    /// 上次播放位置已恢复但尚未重新取流时为 `Some`。
    restored_position: Option<Duration>,
    pending_seek: Option<Duration>,
    session_path: Option<PathBuf>,
    last_session_save_at: Instant,
    /// 测试可替换为 no-op，避免真的调起系统播放器。
    pub open_media: Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>,

    search_seq: u64,
    catalog_seq: u64,
    catalog_detail_seq: u64,
    catalog_artist_return: Option<ArtistDetail>,
    playlist_list_seq: u64,
    playlist_detail_seq: u64,
    playlist_action_seq: u64,
    track_list_seq: u64,
    track_like_seq: u64,
    local_scan_seq: u64,
    play_seq: u64,
    mv_play_seq: u64,
    pub(crate) mv_playing: bool,
    pending_key: Option<String>,
    finished_handled: bool,
    initial_query: Option<String>,
    should_quit: bool,
    login_seq: u64,
    login_task: Option<JoinHandle<()>>,
}

impl App {
    pub fn new(platforms: Arc<Platforms>, player: AudioPlayer, options: TuiOptions) -> Self {
        let preferred_platform = options
            .order
            .first()
            .copied()
            .unwrap_or(PlatformId::Netease);
        let platform_scope = options.only;
        let scope_locked = options.only.is_some();
        let playlist_platform = platform_scope.unwrap_or(preferred_platform);
        let result_platform = Some(platform_scope.unwrap_or(preferred_platform));
        let result_indices = options.order.iter().map(|id| (*id, 0)).collect();
        Self {
            platforms,
            snapshot: player.snapshot(),
            player,
            quality: options.quality,
            order: options.order,
            kugou_live: options.kugou_live,
            statuses: HashMap::new(),
            status_errors: HashMap::new(),
            status_loading: true,
            mode: Mode::Normal,
            focus: Focus::Queue,
            query: options.initial_query.clone().unwrap_or_default(),
            input: TextInput::default(),
            search_items: Vec::new(),
            platform_scope,
            scope_locked,
            result_platform,
            result_indices,
            queue: PlayQueue::new(),
            queue_index: 0,
            catalog_browser: CatalogBrowser::Hidden,
            catalog_origin: CatalogBrowser::AlbumSearch,
            catalog_query: String::new(),
            catalog_input: TextInput::default(),
            catalog_results: Vec::new(),
            catalog_index: 0,
            selected_album: None,
            selected_artist: None,
            selected_mv: None,
            catalog_tracks: Vec::new(),
            catalog_track_index: 0,
            mv_quality_index: 0,
            catalog_section: CatalogSection::Tracks,
            catalog_album_index: 0,
            catalog_loading: false,
            catalog_detail_loading: false,
            playlist_browser: PlaylistBrowser::Hidden,
            playlist_origin: PlaylistBrowser::Search,
            playlist_platform,
            playlist_query: String::new(),
            playlist_input: TextInput::default(),
            playlist_results: Vec::new(),
            playlist_index: 0,
            selected_playlist: None,
            playlist_tracks: Vec::new(),
            playlist_track_index: 0,
            playlist_loading: false,
            playlist_detail_loading: false,
            playlist_action_running: false,
            playlist_prompt: None,
            playlist_prompt_input: TextInput::default(),
            track_browser: TrackBrowser::Hidden,
            track_list: Vec::new(),
            track_index: 0,
            track_list_loading: false,
            track_like_running: false,
            track_liked_ids: HashSet::new(),
            track_liked_platform: None,
            local_browser: LocalBrowser::Hidden,
            local_library: None,
            local_tracks: Vec::new(),
            local_index: 0,
            local_query: String::new(),
            local_input: TextInput::default(),
            local_index_path: music_local::default_index_path(),
            local_directory: None,
            local_scanning: false,
            local_scan_root: None,
            local_last_scan: None,
            now_playing: None,
            preparing: false,
            lyrics: LyricsState::None,
            login: LoginState::Hidden,
            login_flow: LoginFlow::Web,
            login_started_at: None,
            logs: vec![
                "按 / 搜索歌曲 / 专辑 / 歌手，V 搜 MV；Enter 播放或打开详情，a 加入队列".into(),
            ],
            error: None,
            search_loading: false,
            show_help: false,
            help_scroll: 0,
            tick_count: 0,
            dirty: true,
            restored_position: None,
            pending_seek: None,
            session_path: None,
            last_session_save_at: Instant::now(),
            open_media: Arc::new(platform_open_media),
            search_seq: 0,
            catalog_seq: 0,
            catalog_detail_seq: 0,
            catalog_artist_return: None,
            playlist_list_seq: 0,
            playlist_detail_seq: 0,
            playlist_action_seq: 0,
            track_list_seq: 0,
            track_like_seq: 0,
            local_scan_seq: 0,
            play_seq: 0,
            mv_play_seq: 0,
            mv_playing: false,
            pending_key: None,
            finished_handled: false,
            initial_query: options.initial_query,
            should_quit: false,
            login_seq: 0,
            login_task: None,
        }
    }

    /// 设置会话文件；`None` 用于测试或禁用持久化。
    pub fn set_session_path(&mut self, path: Option<PathBuf>) {
        self.session_path = path;
    }

    /// 恢复上次播放队列、当前曲目、进度与播放设置。
    pub fn restore_session(&mut self, session: StoredSession, tx: &UnboundedSender<AppEvent>) {
        let original_len = session.queue.len();
        let current = session.current.filter(|index| *index < original_len);
        let selected = current.or_else(|| session.selected.filter(|index| *index < original_len));
        let mut queue = session.queue;
        let mut filtered = 0usize;
        let (current, selected) = if let Some(scope) = self.platform_scope {
            let mut index_map = Vec::with_capacity(queue.len());
            let mut kept = Vec::new();
            for track in queue {
                if track.source == scope {
                    index_map.push(Some(kept.len()));
                    kept.push(track);
                } else {
                    index_map.push(None);
                    filtered += 1;
                }
            }
            queue = kept;
            let remap = |index: Option<usize>| {
                index.and_then(|index| index_map.get(index).copied().flatten())
            };
            let current = remap(current);
            (current, remap(selected).or(current))
        } else {
            (current, selected)
        };
        let queue_len = queue.len();
        let volume = if session.volume.is_finite() {
            session.volume.clamp(0.0, 1.0)
        } else {
            0.7
        };
        self.queue = PlayQueue::restore(
            queue,
            current,
            restore_repeat(session.repeat),
            session.shuffle,
        );
        self.queue_index = selected.unwrap_or(0);
        self.focus = Focus::Queue;
        self.player.set_volume(volume);
        if filtered > 0 {
            self.log(format!(
                "已按 --only 过滤 {filtered} 首非{}曲目",
                self.platform_scope
                    .map(|id| id.display_name())
                    .unwrap_or("当前作用域")
            ));
        }

        let Some(track) = self.queue.current().cloned() else {
            if original_len > 0 && queue_len == 0 {
                self.log(format!(
                    "已恢复播放队列：0 首（原 {original_len} 首均不在 --only 作用域内）"
                ));
            } else if queue_len > 0 {
                self.log(format!("已恢复播放队列：{queue_len} 首"));
            }
            return;
        };
        let duration = Duration::from_secs(track.duration_secs.max(1) as u64);
        let position = Duration::from_secs(session.position_secs).min(duration);
        self.snapshot = PlaybackSnapshot {
            track_key: Some(track.key()),
            state: PlaybackState::Paused,
            position,
            duration,
            volume,
            simulated: false,
            warning: None,
            error: None,
        };
        self.now_playing = Some(NowPlaying {
            track: track.clone(),
            availability: None,
            switched_from: None,
            note: Some("已恢复上次播放位置 · 按 Space 继续".into()),
        });
        self.restored_position = Some(position);
        self.log(format!(
            "已恢复上次播放：{} - {}（{} 首队列）",
            track.title,
            track.artist_names(),
            queue_len
        ));
        if track.source.is_local() {
            self.lyrics = LyricsState::Unsupported;
        } else {
            self.lyrics = LyricsState::Loading;
            self.start_lyrics(track, None, self.play_seq, tx);
        }
        self.last_session_save_at = Instant::now();
    }

    /// 立即保存播放会话；空队列会清除旧快照。
    pub fn persist_session(&mut self) {
        let Some(path) = self.session_path.clone() else {
            return;
        };
        let queue = self.queue.items().to_vec();
        if queue.is_empty() {
            if let Err(error) = session_store::clear(&path) {
                self.log(format!("清除播放会话失败: {error:#}"));
            }
            return;
        }
        let current = self.queue.current_index();
        let selected = (self.queue_index < queue.len()).then_some(self.queue_index);
        let position = self
            .pending_seek
            .or(self.restored_position)
            .unwrap_or(self.snapshot.position);
        let session = StoredSession {
            version: 1,
            queue,
            current,
            selected,
            position_secs: position.as_secs(),
            volume: self.snapshot.volume.clamp(0.0, 1.0),
            repeat: store_repeat(self.queue.repeat()),
            shuffle: self.queue.shuffle(),
        };
        if let Err(error) = session_store::save_to(&path, &session) {
            self.log(format!("保存播放会话失败: {error:#}"));
        }
    }

    pub(crate) fn is_restored(&self) -> bool {
        self.restored_position.is_some()
    }

    pub fn bootstrap(&mut self, tx: &UnboundedSender<AppEvent>) {
        self.spawn_status(tx);
        let capabilities = self.capabilities_for(self.playlist_platform);
        if !capabilities.playlist_write {
            let mut features = vec!["p 搜索"];
            if capabilities.my_playlists {
                features.push("m 我的");
            }
            if capabilities.playlist_square {
                features.push("f 广场");
            }
            if capabilities.toplist {
                features.push("t 榜单");
            }
            self.log(format!(
                "{}歌单为只读：{}；写操作未接入",
                self.playlist_platform.display_name(),
                features.join(" / ")
            ));
        }
        if let Some(query) = self.initial_query.take().filter(|q| !q.trim().is_empty()) {
            self.input.set(query.clone());
            self.start_search(query, tx);
        }
    }

    pub fn should_quit(&self) -> bool {
        self.should_quit
    }

    pub fn handle_event(&mut self, event: AppEvent, tx: &UnboundedSender<AppEvent>) {
        self.dirty = true;
        match event {
            AppEvent::Key(key) => self.handle_key(key, tx),
            AppEvent::Resize => {}
            AppEvent::SearchDone {
                seq,
                keyword,
                results,
            } => self.on_search_done(seq, keyword, results),
            AppEvent::CatalogSearchDone {
                seq,
                kind,
                keyword,
                results,
            } => self.on_catalog_search_done(seq, kind, keyword, results),
            AppEvent::CatalogDetailDone { seq, kind, result } => {
                self.on_catalog_detail_done(seq, kind, result)
            }
            AppEvent::MvPlayDone { seq, title, result } => self.on_mv_play_done(seq, title, result),
            AppEvent::PlaylistListDone {
                seq,
                view,
                keyword,
                result,
            } => self.on_playlist_list_done(seq, view, keyword, result),
            AppEvent::PlaylistDetailDone {
                seq,
                intent,
                result,
            } => self.on_playlist_detail_done(seq, intent, result),
            AppEvent::PlaylistActionDone {
                seq,
                mutation,
                message,
                result,
            } => self.on_playlist_action_done(seq, mutation, message, result, tx),
            AppEvent::TrackListDone { seq, view, result } => {
                self.on_track_list_done(seq, view, result)
            }
            AppEvent::TrackLikeDone {
                seq,
                platform,
                track_id,
                liked,
                result,
            } => self.on_track_like_done(seq, platform, track_id, liked, result),
            AppEvent::LikedIdsDone { platform, result } => self.on_liked_ids_done(platform, result),
            AppEvent::StatusDone(statuses) => {
                self.status_loading = false;
                for (id, result) in statuses {
                    match result {
                        Ok(status) => {
                            self.statuses.insert(id, status);
                        }
                        Err(error) => {
                            self.status_errors.insert(id, error.clone());
                            self.log(format!("{} 状态查询失败: {error}", id.display_name()));
                        }
                    }
                }
            }
            AppEvent::Prepared { seq, result } => self.on_prepared(seq, result, tx),
            AppEvent::LyricsDone { seq, result } => self.on_lyrics_done(seq, result),
            AppEvent::LoginQr { seq, url } => self.on_login_qr(seq, url),
            AppEvent::LoginImage { seq, path } => self.on_login_image(seq, path),
            AppEvent::LoginStatus { seq, status } => self.on_login_status(seq, status),
            AppEvent::LoginCaptchaDone { seq, result } => self.on_login_captcha_done(seq, result),
            AppEvent::LoginDone { seq, result } => self.on_login_done(seq, result, tx),
            AppEvent::SessionActionDone { seq, result } => {
                self.on_session_action_done(seq, result, tx)
            }
            AppEvent::LocalScanDone { seq, root, result } => {
                self.on_local_scan_done(seq, root, result)
            }
        }
    }

    pub fn tick(&mut self, tx: &UnboundedSender<AppEvent>) {
        self.tick_count = self.tick_count.wrapping_add(1);
        if matches!(
            self.login,
            LoginState::Starting { .. } | LoginState::AccountAction { .. }
        ) && self
            .login_started_at
            .is_some_and(|started| started.elapsed() >= LOGIN_START_WATCHDOG)
        {
            let message = if matches!(self.login, LoginState::AccountAction { .. }) {
                "账号操作超时，请检查网络后重试"
            } else {
                "登录请求超时，请检查网络后重试"
            };
            self.abort_login();
            self.login = LoginState::Failed(message.into());
            self.log(format!("{message}（超过 25 秒）"));
            self.dirty = true;
        }
        let previous_state = self.snapshot.state;
        let player_snapshot = self.player.snapshot();
        let keep_restored =
            self.restored_position.is_some() && player_snapshot.state == PlaybackState::Idle;
        if keep_restored {
            self.snapshot.volume = player_snapshot.volume;
        } else {
            self.restored_position = None;
            self.snapshot = player_snapshot;
        }
        if self.snapshot.state != previous_state {
            self.dirty = true;
        }

        if self.snapshot.state == PlaybackState::Finished && !self.preparing {
            if !self.finished_handled {
                self.finished_handled = true;
                self.dirty = true;
                self.on_finished(tx);
            }
        } else if matches!(
            self.snapshot.state,
            PlaybackState::Playing | PlaybackState::Paused | PlaybackState::Loading
        ) {
            self.finished_handled = false;
        }
        if self.last_session_save_at.elapsed() >= Duration::from_secs(5) {
            self.persist_session();
            self.last_session_save_at = Instant::now();
        }
    }

    /// 只在内容会变化或出现动画时重绘。
    pub fn needs_redraw(&self) -> bool {
        self.dirty
            || self.status_loading
            || self.search_loading
            || self.playlist_loading
            || self.playlist_detail_loading
            || self.playlist_action_running
            || self.track_list_loading
            || self.track_like_running
            || self.local_scanning
            || self.catalog_loading
            || self.catalog_detail_loading
            || self.mv_playing
            || self.preparing
            || matches!(self.login, LoginState::Starting { .. })
            || matches!(
                self.snapshot.state,
                PlaybackState::Playing | PlaybackState::Loading
            )
    }

    pub fn mark_drawn(&mut self) {
        self.dirty = false;
    }

    fn handle_key(&mut self, key: KeyEvent, tx: &UnboundedSender<AppEvent>) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c')) {
            self.should_quit = true;
            return;
        }
        if self.login.is_visible() {
            self.handle_login_key(key, tx);
            return;
        }
        if self.show_help {
            match key.code {
                KeyCode::Esc | KeyCode::Char('?') => self.show_help = false,
                KeyCode::Char('j') | KeyCode::Down => {
                    self.help_scroll = self.help_scroll.saturating_add(1);
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    self.help_scroll = self.help_scroll.saturating_sub(1);
                }
                KeyCode::PageDown | KeyCode::Char(' ') | KeyCode::Char('f') => {
                    self.help_scroll = self.help_scroll.saturating_add(HELP_PAGE_STEP);
                }
                KeyCode::PageUp | KeyCode::Char('b') => {
                    self.help_scroll = self.help_scroll.saturating_sub(HELP_PAGE_STEP);
                }
                KeyCode::Home | KeyCode::Char('g') => self.help_scroll = 0,
                // 末端在绘制时按实际视口高度夹紧，这里给一个足够大的值即可。
                KeyCode::End | KeyCode::Char('G') => self.help_scroll = usize::MAX / 2,
                _ => {}
            }
            return;
        }
        // 目录选择器是模态弹窗：只接受自身按键，避免 q 直接退出、Tab 切走焦点后
        // 弹窗仍然显示却完全失灵。
        if self.local_browser == LocalBrowser::DirectoryPicker {
            self.handle_local_directory_key(key, tx);
            return;
        }
        match self.mode {
            Mode::SearchInput => self.handle_search_key(key, tx),
            Mode::CatalogSearchInput => self.handle_catalog_search_key(key, tx),
            Mode::PlaylistSearchInput => self.handle_playlist_search_key(key, tx),
            Mode::PlaylistManageInput => self.handle_playlist_manage_key(key, tx),
            Mode::LocalSearchInput => self.handle_local_search_key(key),
            Mode::Normal => self.handle_normal_key(key, tx),
        }
    }

    fn handle_normal_key(&mut self, key: KeyEvent, tx: &UnboundedSender<AppEvent>) {
        if matches!(key.code, KeyCode::Char('c')) {
            self.cycle_platform_scope(tx);
            return;
        }
        if self.focus == Focus::Queue && matches!(key.code, KeyCode::Esc) {
            self.focus = Focus::Results;
        }
        if self.focus == Focus::Queue
            && matches!(
                key.code,
                KeyCode::Char('d' | 'D') | KeyCode::Delete | KeyCode::Backspace
            )
        {
            self.remove_selected_from_queue(tx);
            return;
        }
        if self.local_browser != LocalBrowser::Hidden && self.handle_local_key(key, tx) {
            return;
        }
        if matches!(key.code, KeyCode::Char('y')) {
            self.load_track_view(TrackBrowser::Daily, tx);
            return;
        }
        if matches!(key.code, KeyCode::Char('H')) {
            self.load_track_view(TrackBrowser::Liked, tx);
            return;
        }
        if self.track_browser != TrackBrowser::Hidden && self.handle_track_key(key, tx) {
            return;
        }
        if self.playlist_browser != PlaylistBrowser::Hidden && self.handle_playlist_key(key, tx) {
            return;
        }
        if self.catalog_browser != CatalogBrowser::Hidden && self.handle_catalog_key(key, tx) {
            return;
        }
        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('?') => {
                self.show_help = !self.show_help;
                self.help_scroll = 0;
            }
            KeyCode::Esc => {
                self.show_help = false;
                self.error = None;
            }
            KeyCode::Char('/') => {
                self.local_browser = LocalBrowser::Hidden;
                self.mode = Mode::SearchInput;
                self.input.set(self.query.clone());
                self.focus = Focus::Results;
            }
            KeyCode::Char('F') => self.open_local_browser(),
            KeyCode::Char('p') => self.open_playlist_search_input(),
            KeyCode::Char('m') => self.load_playlist_view(PlaylistBrowser::Mine, tx),
            KeyCode::Char('f') => self.load_playlist_view(PlaylistBrowser::Square, tx),
            KeyCode::Char('t') => self.load_playlist_view(PlaylistBrowser::Toplist, tx),
            KeyCode::Char('V') if self.playlist_browser == PlaylistBrowser::Hidden => {
                self.open_catalog_search_input(SearchCategory::Mv);
            }
            KeyCode::Tab => self.toggle_focus(),
            KeyCode::Char('1') => self.focus = Focus::Results,
            KeyCode::Char('2') => {
                self.focus = Focus::Queue;
                self.queue_index = self.queue.current_index().unwrap_or(0);
            }
            KeyCode::Char('[') => self.move_result_column(-1),
            KeyCode::Char(']') => self.move_result_column(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Home | KeyCode::Char('g') => self.select_edge(false),
            KeyCode::End | KeyCode::Char('G') => self.select_edge(true),
            KeyCode::Enter => self.play_selected(tx),
            KeyCode::Char('a') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.add_selected_to_queue()
            }
            KeyCode::Char('d') => self.remove_selected_from_queue(tx),
            KeyCode::Char(' ') => self.toggle_playback(tx),
            KeyCode::Char('n') => self.next_track(tx),
            KeyCode::Char('b') => self.prev_track(tx),
            KeyCode::Left => self.seek_by(-5),
            KeyCode::Right => self.seek_by(5),
            KeyCode::Char('+') | KeyCode::Char('=') => self.adjust_volume(0.05),
            KeyCode::Char('-') => self.adjust_volume(-0.05),
            KeyCode::Char('r') => self.replay_current(tx),
            KeyCode::Char('l') => self.open_login_picker(tx),
            KeyCode::Char('L') => self.toggle_like_selected_or_playing(tx),
            KeyCode::Char('s') => {
                let shuffle = self.queue.toggle_shuffle();
                self.log(if shuffle {
                    "随机播放：开"
                } else {
                    "随机播放：关"
                });
            }
            KeyCode::Char('R') => {
                let mode = self.queue.cycle_repeat();
                self.log(format!("循环模式：{}", mode.label()));
            }
            KeyCode::Char(',') => self.nudge_lyrics(-500),
            KeyCode::Char('.') => self.nudge_lyrics(500),
            _ => {}
        }
    }

    pub(crate) fn log(&mut self, message: impl Into<String>) {
        self.logs.push(message.into());
        if self.logs.len() > 50 {
            self.logs.remove(0);
        }
    }
}

#[cfg(test)]
mod tests;
