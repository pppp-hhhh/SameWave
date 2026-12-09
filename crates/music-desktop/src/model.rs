//! 桌面端界面状态。
//!
//! 这里只保存视图需要的数据；网络请求与平台适配器放在 `app.rs` 的异步任务中。

use gpui_kit::SharedString;
use music_core::{
    ArtistDetail, ArtistItem, Availability, Comment, CommentSort, Lyric, LyricLine, MvDetail,
    MvItem, MvPlayUrl, PlatformId, Playlist, PlaylistDetail, SearchCategory, SearchHit, Track,
};
use music_player::lyric_sync::LyricCursor;
use music_player::play::PlaybackSnapshot;
use music_service::session::PlatformSession;
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Discover,
    Library,
    Search,
    Local,
    Artist,
    Mv,
    Collection,
    Playlist,
    NowPlaying,
    Login,
    Settings,
}

impl Page {
    /// 持久化用的稳定名字；改名前保存的旧值会退回首页。
    pub fn as_str(self) -> &'static str {
        match self {
            Page::Home => "home",
            Page::Discover => "discover",
            Page::Library => "library",
            Page::Search => "search",
            Page::Local => "local",
            Page::Artist => "artist",
            Page::Mv => "mv",
            Page::Collection => "collection",
            Page::Playlist => "playlist",
            Page::NowPlaying => "now-playing",
            Page::Login => "login",
            Page::Settings => "settings",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "home" => Page::Home,
            "discover" => Page::Discover,
            "library" => Page::Library,
            "search" => Page::Search,
            "local" => Page::Local,
            "artist" => Page::Artist,
            "mv" => Page::Mv,
            "collection" => Page::Collection,
            "playlist" => Page::Playlist,
            "now-playing" => Page::NowPlaying,
            "login" => Page::Login,
            "settings" => Page::Settings,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod page_tests {
    use super::Page;

    #[test]
    fn every_page_round_trips_through_its_name() {
        for page in [
            Page::Home,
            Page::Discover,
            Page::Library,
            Page::Search,
            Page::Local,
            Page::Artist,
            Page::Mv,
            Page::Collection,
            Page::Playlist,
            Page::NowPlaying,
            Page::Login,
            Page::Settings,
        ] {
            assert_eq!(Page::parse(page.as_str()), Some(page));
        }
        assert_eq!(Page::parse("unknown"), None);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LibraryTab {
    #[default]
    Playlists,
    Albums,
    Artists,
    Mvs,
    Cloud,
    History,
}

impl LibraryTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::Playlists => "歌单",
            Self::Albums => "专辑",
            Self::Artists => "歌手",
            Self::Mvs => "MV",
            Self::Cloud => "云盘",
            Self::History => "听歌历史",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlaylistFilter {
    #[default]
    All,
    Created,
    Subscribed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaylistEditorMode {
    Create,
    Edit,
    Delete,
}

#[derive(Clone)]
pub struct PlaylistEditor {
    pub mode: PlaylistEditorMode,
    pub platform: PlatformId,
    pub playlist_id: Option<String>,
    pub playlist_title: String,
    pub private: bool,
    pub subscribed: bool,
    pub busy: bool,
    pub error: Option<String>,
}

impl Default for PlaylistEditor {
    fn default() -> Self {
        Self {
            mode: PlaylistEditorMode::Create,
            platform: PlatformId::Netease,
            playlist_id: None,
            playlist_title: String::new(),
            private: true,
            subscribed: false,
            busy: false,
            error: None,
        }
    }
}

impl PlaylistFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Created => "我创建的",
            Self::Subscribed => "我收藏的",
        }
    }

    pub fn matches(self, created: bool) -> bool {
        match self {
            Self::All => true,
            Self::Created => created,
            Self::Subscribed => !created,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NowTab {
    Now,
    Comments,
    Queue,
    Similar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsTab {
    #[default]
    Playback,
    Appearance,
    Platforms,
    Storage,
    About,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoadStatus {
    #[default]
    Idle,
    Loading,
    Ready,
    Failed,
}

#[derive(Default)]
pub struct SearchView {
    pub status: LoadStatus,
    pub hits: Vec<SearchHit>,
    pub errors: Vec<String>,
    pub elapsed_ms: u64,
    pub query: String,
    /// 当前请求的每平台上限；加载更多时递增。
    pub limit: usize,
    pub exhausted: bool,
    pub suggestions: Vec<String>,
    pub suggestions_for: String,
    /// 结果是否按全部类型请求：综合页一次请求全部类型后再分页展示。
    pub multi_category: bool,
    /// 各类型页是否已单独请求过；滚动到底时按需补请求。
    pub category_loaded: HashSet<SearchCategory>,
}

#[derive(Default)]
pub struct HomeView {
    pub status: LoadStatus,
    pub recommended: Vec<Playlist>,
    pub daily: Vec<DailyRecommendation>,
    pub fm_tracks: Vec<Track>,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct DailyRecommendation {
    pub platform: PlatformId,
    pub tracks: Vec<Track>,
    pub error: Option<String>,
}

impl HomeView {
    pub fn daily_for(&self, platform: PlatformId) -> Option<&DailyRecommendation> {
        self.daily.iter().find(|daily| daily.platform == platform)
    }

    pub fn daily_tracks(&self) -> Vec<Track> {
        self.daily
            .iter()
            .flat_map(|daily| daily.tracks.iter().cloned())
            .collect()
    }
}

#[derive(Default)]
pub struct LibraryView {
    pub status: LoadStatus,
    pub liked_status: LoadStatus,
    pub playlists: Arc<[Playlist]>,
    pub liked: Arc<[LikedCollection]>,
    pub history: Arc<[LikedCollection]>,
    pub cloud: Arc<[LikedCollection]>,
    pub followed_artists: Arc<[FollowedArtists]>,
    pub tab: LibraryTab,
    pub filter: PlaylistFilter,
    pub expanded: HashSet<PlatformId>,
    pub errors: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct LikedCollection {
    pub platform: PlatformId,
    pub tracks: Arc<[Track]>,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct FollowedArtists {
    pub platform: PlatformId,
    pub artists: Arc<[ArtistItem]>,
    pub error: Option<String>,
}

/// 最近一次载入的歌单上下文。
///
/// 歌单详情页与队列页共用这份数据：摘要用于标题，详情用于编辑与收藏状态，
/// 曲目用 `Arc` 共享给虚拟列表与播放队列，避免重复深拷贝。
pub struct PlaylistView {
    pub status: LoadStatus,
    pub summary: Option<Playlist>,
    pub detail: Option<PlaylistDetail>,
    pub tracks: Arc<[Track]>,
    pub error: Option<String>,
}

impl Default for PlaylistView {
    fn default() -> Self {
        Self {
            status: LoadStatus::Idle,
            summary: None,
            detail: None,
            tracks: Arc::from([]),
            error: None,
        }
    }
}

pub struct ArtistView {
    pub status: LoadStatus,
    pub summary: Option<ArtistItem>,
    pub detail: Option<ArtistDetail>,
    pub hot_songs: Arc<[Track]>,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct CollectionView {
    pub title: String,
    pub kicker: String,
    pub tracks: Arc<[Track]>,
}

impl Default for CollectionView {
    fn default() -> Self {
        Self {
            title: "曲目".into(),
            kicker: "合集".into(),
            tracks: Arc::from([]),
        }
    }
}

pub struct MvView {
    pub status: LoadStatus,
    pub item: Option<MvItem>,
    pub detail: Option<MvDetail>,
    pub play_url: Option<MvPlayUrl>,
    pub quality: u32,
    pub url_status: LoadStatus,
    pub error: Option<String>,
}

impl Default for MvView {
    fn default() -> Self {
        Self {
            status: LoadStatus::Idle,
            item: None,
            detail: None,
            play_url: None,
            quality: 720,
            url_status: LoadStatus::Idle,
            error: None,
        }
    }
}

impl Default for ArtistView {
    fn default() -> Self {
        Self {
            status: LoadStatus::Idle,
            summary: None,
            detail: None,
            hot_songs: Arc::from([]),
            error: None,
        }
    }
}

pub struct CommentsView {
    pub status: LoadStatus,
    pub track_key: String,
    pub sort: CommentSort,
    pub items: Vec<Comment>,
    pub error: Option<String>,
}

impl Default for CommentsView {
    fn default() -> Self {
        Self {
            status: LoadStatus::Idle,
            track_key: String::new(),
            sort: CommentSort::Hot,
            items: Vec::new(),
            error: None,
        }
    }
}

pub struct SimilarView {
    pub status: LoadStatus,
    pub track_key: String,
    pub tracks: Arc<[Track]>,
    pub error: Option<String>,
}

impl Default for SimilarView {
    fn default() -> Self {
        Self {
            status: LoadStatus::Idle,
            track_key: String::new(),
            tracks: Arc::from([]),
            error: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PlaybackView {
    pub status: LoadStatus,
    pub target: Option<Track>,
    pub resolved: Option<Track>,
    pub availability: Option<Availability>,
    pub note: Option<String>,
    pub error: Option<String>,
}

impl Default for PlaybackView {
    fn default() -> Self {
        Self {
            status: LoadStatus::Idle,
            target: None,
            resolved: None,
            availability: None,
            note: None,
            error: None,
        }
    }
}

/// 正在播放页的大幅真实封面。
///
/// 图片与主色都来自平台返回的 `cover_url`；加载中或失败时保留 `None`，
/// 页面继续显示渐变占位，而不是伪造一张“已加载”的封面。
pub struct NowArtwork {
    pub status: LoadStatus,
    pub image: Option<Arc<gpui_kit::RenderImage>>,
    /// 右侧黑胶唱片 SVG：内嵌同一张封面，绕中心旋转。
    pub vinyl: Option<Arc<[u8]>>,
    pub color: Option<u32>,
    pub error: Option<String>,
}

impl Default for NowArtwork {
    fn default() -> Self {
        Self {
            status: LoadStatus::Idle,
            image: None,
            vinyl: None,
            color: None,
            error: None,
        }
    }
}

#[derive(Default, Clone)]
pub struct LocalView {
    pub status: LoadStatus,
    pub keyword: String,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct LoginView {
    pub busy: Option<PlatformId>,
    pub qr_url: Option<String>,
    pub status: String,
    pub error: Option<String>,
}

/// 歌词面板共享数据。
///
/// 歌词只在取回时解析一次：每行文本、时间戳在这里预先转成 `SharedString`，
/// 之后歌词面板每一帧只克隆 `Arc`，不再为每行重新分配字符串与格式化时间。
/// 面板的滚动动画每秒要重绘几十次，这一步省下的分配直接决定滚动是否顺滑。
pub struct LyricData {
    pub cursor: LyricCursor,
    /// 主歌词行文本。
    pub lines: Vec<SharedString>,
    /// 翻译行；缺失或空行为 `None`。
    pub translated: Vec<Option<SharedString>>,
    /// 罗马音行；缺失或空行为 `None`。
    pub romanized: Vec<Option<SharedString>>,
    /// 预格式化的 `mm:ss` 时间戳。
    pub times: Vec<SharedString>,
}

impl LyricData {
    pub fn new(lyric: Lyric) -> Self {
        let lines = lyric
            .lines
            .iter()
            .map(|line| SharedString::from(line.text.as_str()))
            .collect();
        let times = lyric
            .lines
            .iter()
            .map(|line| SharedString::from(format_lyric_time(line.time_ms)))
            .collect();
        let translated = aligned_lines(&lyric.lines, &lyric.translated);
        let romanized = aligned_lines(&lyric.lines, &lyric.romanized);
        Self {
            cursor: LyricCursor::new(lyric),
            lines,
            translated,
            romanized,
            times,
        }
    }

    /// 歌词行数。
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// 把副轨（翻译 / 罗马音）按主歌词行数对齐，空行补 `None`。
fn aligned_lines(main: &[LyricLine], track: &[LyricLine]) -> Vec<Option<SharedString>> {
    main.iter()
        .enumerate()
        .map(|(index, _)| {
            track
                .get(index)
                .map(|line| line.text.trim())
                .filter(|text| !text.is_empty())
                .map(SharedString::from)
        })
        .collect()
}

/// 毫秒时间戳格式化为 `mm:ss`。
pub fn format_lyric_time(time_ms: u64) -> String {
    let seconds = time_ms / 1000;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub struct DesktopState {
    pub page: Page,
    /// 页面返回栈；只记录页面类型，各页视图状态仍保存在下方字段里。
    pub back_stack: Vec<Page>,
    pub now_tab: NowTab,
    pub settings_tab: SettingsTab,
    pub search_view: SearchView,
    pub home_view: HomeView,
    pub library_view: LibraryView,
    pub playlist_view: PlaylistView,
    pub artist_view: ArtistView,
    pub mv_view: MvView,
    pub collection_view: CollectionView,
    /// 非空时显示歌单新建/编辑/删除浮层。
    pub playlist_editor: Option<PlaylistEditor>,
    pub comments_view: CommentsView,
    pub similar_view: SimilarView,
    pub playback_view: PlaybackView,
    pub now_artwork: NowArtwork,
    pub local_view: LocalView,
    pub login_view: LoginView,
    pub sessions: Vec<PlatformSession>,
    /// 最近一次会话巡检的实际耗时（毫秒）。
    pub sessions_elapsed_ms: u64,
    pub lyric: Option<Arc<LyricData>>,
    pub lyric_error: Option<String>,
    /// 当前实际生效的主题；`System` 偏好下会随窗口外观变化。
    pub effective_light: bool,
    pub snapshot: PlaybackSnapshot,
    pub liked_keys: Arc<HashSet<String>>,
    pub search_keyword: String,
    pub search_category: SearchCategory,
    /// 搜索页是否停在「综合」导航：综合 = 混合展示全部类型。
    pub search_nav_all: bool,
    /// 音量条是否因鼠标悬停而展开。
    pub volume_popup_open: bool,
    pub volume_before_mute: f32,
    pub write_comment_open: bool,
    pub comment_draft: String,
    /// 队列「清空」按钮的二次确认状态；第一次点击进入待确认，再次点击才清空。
    pub queue_clear_armed: bool,
    pub notice: Option<String>,
}

impl Default for DesktopState {
    fn default() -> Self {
        Self {
            page: Page::Home,
            back_stack: Vec::new(),
            now_tab: NowTab::Now,
            settings_tab: SettingsTab::Playback,
            search_view: SearchView::default(),
            home_view: HomeView::default(),
            library_view: LibraryView::default(),
            playlist_view: PlaylistView::default(),
            artist_view: ArtistView::default(),
            mv_view: MvView::default(),
            collection_view: CollectionView::default(),
            playlist_editor: None,
            comments_view: CommentsView::default(),
            similar_view: SimilarView::default(),
            playback_view: PlaybackView::default(),
            now_artwork: NowArtwork::default(),
            local_view: LocalView::default(),
            login_view: LoginView::default(),
            sessions: Vec::new(),
            sessions_elapsed_ms: 0,
            lyric: None,
            lyric_error: None,
            effective_light: false,
            snapshot: PlaybackSnapshot::default(),
            liked_keys: Arc::new(HashSet::new()),
            search_keyword: String::new(),
            search_category: SearchCategory::Song,
            search_nav_all: true,
            volume_popup_open: false,
            volume_before_mute: 0.7,
            write_comment_open: false,
            comment_draft: String::new(),
            queue_clear_armed: false,
            notice: None,
        }
    }
}

impl DesktopState {
    pub fn set_lyric(&mut self, lyric: Lyric) {
        if lyric.is_empty() {
            self.lyric = None;
            self.lyric_error = Some("该曲目暂无可用歌词".into());
        } else {
            self.lyric = Some(Arc::new(LyricData::new(lyric)));
            self.lyric_error = None;
        }
    }
}
