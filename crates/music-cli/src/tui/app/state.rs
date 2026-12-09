//! TUI 状态模型、登录表单与后台事件定义。

use super::TextInput;
use crate::browser_cookie::BrowserCookieSource;
use anyhow::Result;
use crossterm::event::KeyEvent;
use music_core::{
    Album, AlbumDetail, ArtistDetail, ArtistItem, Availability, LoginMethod, LoginMethodKind,
    Lyric, MvDetail, MvItem, PlatformId, PlatformStatus, PlayUrl, Playlist, PlaylistDetail,
    SearchCategory, SearchHit, Track,
};
use music_player::lyric_sync::LyricCursor;
use std::path::PathBuf;

pub(super) fn format_duration_secs(seconds: u32) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub(crate) fn playlist_view_label(view: PlaylistBrowser) -> &'static str {
    match view {
        PlaylistBrowser::Search => "歌单搜索",
        PlaylistBrowser::Mine => "我的歌单",
        PlaylistBrowser::Square => "歌单广场",
        PlaylistBrowser::Toplist => "官方榜单",
        PlaylistBrowser::Detail => "歌单详情",
        PlaylistBrowser::Hidden => "歌单",
    }
}

pub(crate) fn track_view_label(view: TrackBrowser) -> &'static str {
    match view {
        TrackBrowser::Daily => "每日推荐",
        TrackBrowser::Liked => "我喜欢的音乐",
        TrackBrowser::Hidden => "账号曲目",
    }
}

pub(crate) fn format_bytes(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / MB)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// 后台任务回传的事件。
pub(crate) enum AppEvent {
    Key(KeyEvent),
    Resize,
    SearchDone {
        seq: u64,
        keyword: String,
        results: Vec<(PlatformId, SearchCategory, Result<Vec<SearchHit>>)>,
    },
    CatalogSearchDone {
        seq: u64,
        kind: SearchCategory,
        keyword: String,
        results: Vec<(PlatformId, Result<Vec<SearchHit>>)>,
    },
    CatalogDetailDone {
        seq: u64,
        kind: SearchCategory,
        result: Result<CatalogDetail, String>,
    },
    MvPlayDone {
        seq: u64,
        title: String,
        result: Result<MvPlaybackInfo, String>,
    },
    PlaylistListDone {
        seq: u64,
        view: PlaylistBrowser,
        keyword: Option<String>,
        result: Result<Vec<Playlist>, String>,
    },
    PlaylistDetailDone {
        seq: u64,
        intent: PlaylistDetailIntent,
        result: Result<(PlaylistDetail, Vec<Track>), String>,
    },
    PlaylistActionDone {
        seq: u64,
        mutation: PlaylistMutation,
        message: String,
        result: Result<(), String>,
    },
    TrackListDone {
        seq: u64,
        view: TrackBrowser,
        /// 曲目，以及红心 id 名单；`None` 表示名单没能取到，界面应显示为「未知」
        /// 而不是「全部未红心」。
        result: Result<(Vec<Track>, Option<Vec<String>>), String>,
    },
    TrackLikeDone {
        seq: u64,
        /// 曲目所属平台；红心 id 只对该平台的名单有意义。
        platform: PlatformId,
        track_id: String,
        liked: bool,
        result: Result<(), String>,
    },
    /// 指定平台的红心曲目 id 全量加载完成。
    LikedIdsDone {
        platform: PlatformId,
        result: Result<Vec<String>, String>,
    },
    StatusDone(Vec<(PlatformId, Result<PlatformStatus, String>)>),
    Prepared {
        seq: u64,
        result: Result<ResolvedPlayback, String>,
    },
    LyricsDone {
        seq: u64,
        result: LyricResult,
    },
    LoginQr {
        seq: u64,
        url: String,
    },
    LoginImage {
        seq: u64,
        path: String,
    },
    LoginStatus {
        seq: u64,
        status: String,
    },
    LoginCaptchaDone {
        seq: u64,
        result: Result<(), String>,
    },
    LoginDone {
        seq: u64,
        result: Result<(), LoginFailure>,
    },
    SessionActionDone {
        seq: u64,
        result: Result<String, String>,
    },
    LocalScanDone {
        seq: u64,
        root: PathBuf,
        result: Result<(music_local::LocalLibrary, music_local::ScanReport), String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Normal,
    SearchInput,
    CatalogSearchInput,
    PlaylistSearchInput,
    PlaylistManageInput,
    LocalSearchInput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Focus {
    Results,
    Queue,
}

/// 网易云歌单浏览层。与单曲搜索、播放队列互不覆盖。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaylistBrowser {
    Hidden,
    Search,
    Mine,
    Square,
    Toplist,
    Detail,
}

/// 打开歌单详情后的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaylistDetailIntent {
    /// 只浏览详情，由用户逐首操作。
    View,
    /// 详情加载完成后把整张歌单加入播放队列。
    QueueAll,
    /// 详情加载完成后用整张歌单替换播放队列。
    ReplaceQueue,
}

/// 账号级曲目浏览层：每日推荐与“我喜欢的音乐”。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrackBrowser {
    Hidden,
    Daily,
    Liked,
}

/// 本地音乐浏览层。与在线搜索、歌单、账号曲目互不覆盖。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalBrowser {
    Hidden,
    Browse,
    DirectoryPicker,
}

/// 本地目录选择器：只列出当前目录下可进入的子目录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocalDirectoryPicker {
    pub path: PathBuf,
    pub entries: Vec<PathBuf>,
    pub index: usize,
}

/// 最近一次本地扫描的摘要，用于在本地库头部持续展示结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocalScanSummary {
    pub root: PathBuf,
    pub report: music_local::ScanReport,
}

/// 专辑 / 歌手浏览层。与单曲搜索、歌单浏览、播放队列互不覆盖。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CatalogBrowser {
    Hidden,
    AlbumSearch,
    ArtistSearch,
    MvSearch,
    AlbumDetail,
    ArtistDetail,
    MvDetail,
}

impl CatalogBrowser {
    pub(crate) fn kind(self) -> Option<SearchCategory> {
        match self {
            Self::AlbumSearch | Self::AlbumDetail => Some(SearchCategory::Album),
            Self::ArtistSearch | Self::ArtistDetail => Some(SearchCategory::Artist),
            Self::MvSearch | Self::MvDetail => Some(SearchCategory::Mv),
            Self::Hidden => None,
        }
    }

    pub(crate) fn is_detail(self) -> bool {
        matches!(
            self,
            Self::AlbumDetail | Self::ArtistDetail | Self::MvDetail
        )
    }

    pub(super) fn search_view(kind: SearchCategory) -> Self {
        match kind {
            SearchCategory::Artist => Self::ArtistSearch,
            SearchCategory::Mv => Self::MvSearch,
            _ => Self::AlbumSearch,
        }
    }

    pub(super) fn detail_view(kind: SearchCategory) -> Self {
        match kind {
            SearchCategory::Artist => Self::ArtistDetail,
            SearchCategory::Mv => Self::MvDetail,
            _ => Self::AlbumDetail,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum CatalogItem {
    Album(Album),
    Artist(ArtistItem),
    Mv(MvItem),
}

/// 统一搜索条目：歌曲、专辑、歌手共用一个结果列表。
#[derive(Debug, Clone)]
pub(crate) enum SearchItem {
    Track(Track),
    Album(Album),
    Artist(ArtistItem),
}

impl SearchItem {
    pub(super) fn from_hit(hit: SearchHit) -> Option<Self> {
        match hit {
            SearchHit::Track(track) => Some(Self::Track(track)),
            SearchHit::Album(album) => Some(Self::Album(album)),
            SearchHit::Artist(artist) => Some(Self::Artist(artist)),
            _ => None,
        }
    }

    pub(crate) fn source(&self) -> PlatformId {
        match self {
            Self::Track(track) => track.source,
            Self::Album(album) => album.source,
            Self::Artist(artist) => artist.source,
        }
    }

    pub(super) fn category_rank(&self) -> u8 {
        match self {
            Self::Track(_) => 0,
            Self::Album(_) => 1,
            Self::Artist(_) => 2,
        }
    }

    pub(super) fn dedupe_key(&self) -> String {
        match self {
            Self::Track(track) => format!("song:{}", track.key()),
            Self::Album(album) => format!("album:{}:{}", album.source, album.album_id),
            Self::Artist(artist) => format!("artist:{}:{}", artist.source, artist.artist_id),
        }
    }

    pub(crate) fn category_label(&self) -> &'static str {
        match self {
            Self::Track(_) => "曲",
            Self::Album(_) => "辑",
            Self::Artist(_) => "人",
        }
    }

    pub(crate) fn title(&self) -> &str {
        match self {
            Self::Track(track) => &track.title,
            Self::Album(album) => &album.title,
            Self::Artist(artist) => &artist.name,
        }
    }

    pub(crate) fn subtitle(&self) -> String {
        match self {
            Self::Track(track) => track.artist_names(),
            Self::Album(album) => {
                let artists = album
                    .artists
                    .iter()
                    .map(|artist| artist.name.as_str())
                    .collect::<Vec<_>>()
                    .join("/");
                let count = album
                    .song_count
                    .map(|count| format!(" · {count} 首"))
                    .unwrap_or_default();
                format!("{artists}{count}")
            }
            Self::Artist(_) => "歌手".to_string(),
        }
    }

    pub(crate) fn duration_secs(&self) -> Option<u32> {
        match self {
            Self::Track(track) => Some(track.duration_secs),
            _ => None,
        }
    }

    pub(crate) fn as_track(&self) -> Option<&Track> {
        match self {
            Self::Track(track) => Some(track),
            _ => None,
        }
    }
}

impl CatalogItem {
    pub(crate) fn key(&self) -> String {
        match self {
            Self::Album(album) => format!("{}:{}", album.source, album.album_id),
            Self::Artist(artist) => format!("{}:{}", artist.source, artist.artist_id),
            Self::Mv(mv) => format!("{}:{}", mv.source, mv.mv_id),
        }
    }

    pub(crate) fn source(&self) -> PlatformId {
        match self {
            Self::Album(album) => album.source,
            Self::Artist(artist) => artist.source,
            Self::Mv(mv) => mv.source,
        }
    }

    pub(crate) fn id(&self) -> &str {
        match self {
            Self::Album(album) => &album.album_id,
            Self::Artist(artist) => &artist.artist_id,
            Self::Mv(mv) => &mv.mv_id,
        }
    }

    pub(crate) fn title(&self) -> &str {
        match self {
            Self::Album(album) => &album.title,
            Self::Artist(artist) => &artist.name,
            Self::Mv(mv) => &mv.title,
        }
    }

    pub(crate) fn subtitle(&self) -> String {
        match self {
            Self::Album(album) => {
                let artists = album
                    .artists
                    .iter()
                    .map(|artist| artist.name.as_str())
                    .collect::<Vec<_>>()
                    .join("/");
                let count = album
                    .song_count
                    .map(|count| format!(" · {count} 首"))
                    .unwrap_or_default();
                format!(
                    "{}{count}",
                    if artists.is_empty() {
                        "未知"
                    } else {
                        &artists
                    }
                )
            }
            Self::Artist(_) => "歌手".into(),
            Self::Mv(mv) => {
                let artists = mv
                    .artists
                    .iter()
                    .map(|artist| artist.name.as_str())
                    .collect::<Vec<_>>()
                    .join("/");
                format!(
                    "{} · MV · {}",
                    if artists.is_empty() {
                        "未知"
                    } else {
                        &artists
                    },
                    format_duration_secs(mv.duration_secs)
                )
            }
        }
    }
}

pub(crate) enum CatalogDetail {
    Album(Box<AlbumDetail>),
    Artist(Box<ArtistDetail>),
    Mv(Box<MvDetail>),
}

/// MV 直链获取成功后的展示信息。
pub(crate) struct MvPlaybackInfo {
    pub br: u32,
    pub size: Option<u64>,
    pub expires_in: Option<u64>,
    pub launch_error: Option<String>,
}

/// 歌手详情下方列表当前展示的内容。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CatalogSection {
    Tracks,
    Albums,
}

/// 歌单写操作完成后需要刷新哪一块状态。
#[derive(Debug, Clone)]
pub(crate) enum PlaylistMutation {
    Created,
    Changed { playlist_id: String },
    Deleted { playlist_id: String },
}

#[derive(Debug)]
pub(crate) enum PlaylistAction {
    Create { name: String, private: bool },
    Rename { id: String, name: String },
    Desc { id: String, text: String },
    Tags { id: String, tags: Vec<String> },
    Add { id: String, track_ids: Vec<String> },
    Subscribe { id: String, subscribed: bool },
    RemoveTrack { id: String, track_id: String },
    Delete { id: String },
}

/// 歌单管理弹窗的输入类型。
#[derive(Debug, Clone)]
pub(crate) enum PlaylistPromptKind {
    Create {
        private: bool,
    },
    Rename {
        id: String,
    },
    Description {
        id: String,
    },
    Tags {
        id: String,
    },
    AddTracks {
        id: String,
    },
    Delete {
        id: String,
        title: String,
    },
    /// 从歌单移除单曲：线上删除不可撤销，与删除整张歌单一样要求确认。
    RemoveTrack {
        id: String,
        track_id: String,
        name: String,
    },
}

impl PlaylistPromptKind {
    pub(crate) fn title(&self) -> String {
        match self {
            Self::Create { private: false } => "新建公开歌单".into(),
            Self::Create { private: true } => "新建私密歌单".into(),
            Self::Rename { .. } => "重命名歌单".into(),
            Self::Description { .. } => "修改歌单描述".into(),
            Self::Tags { .. } => "修改歌单标签".into(),
            Self::AddTracks { .. } => "添加歌曲到歌单".into(),
            Self::Delete { title, .. } => format!("删除歌单「{title}」"),
            Self::RemoveTrack { name, .. } => format!("从歌单移除「{name}」"),
        }
    }

    pub(crate) fn hint(&self) -> &'static str {
        match self {
            Self::Create { .. } => "输入歌单名称",
            Self::Rename { .. } => "输入新名称",
            Self::Description { .. } => "输入新描述，留空表示清空",
            Self::Tags { .. } => "输入标签，用逗号分隔，留空表示清空",
            Self::AddTracks { .. } => "输入歌曲 id，用逗号或空格分隔",
            Self::Delete { .. } => "输入 yes 确认删除，其他内容取消",
            Self::RemoveTrack { .. } => "输入 yes 确认移除，其他内容取消",
        }
    }
}

pub(crate) enum LyricsState {
    None,
    Loading,
    Ready(LyricCursor),
    Empty,
    Unsupported,
    Failed(String),
}

pub(crate) enum LyricResult {
    Ready(Lyric),
    Empty,
    Unsupported,
    Failed(String),
}

/// 扫码登录使用的认证方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoginFlow {
    Web,
    Kugou,
    KugouWechat,
    Qq,
    QqWechat,
}

impl LoginFlow {
    pub(crate) const ALL: [Self; 3] = [Self::Web, Self::Kugou, Self::Qq];

    pub(crate) fn choice_at(index: usize) -> Self {
        Self::ALL[index.min(Self::ALL.len() - 1)]
    }

    pub(crate) fn index(self) -> usize {
        match self {
            Self::Web => 0,
            Self::Kugou | Self::KugouWechat => 1,
            Self::Qq | Self::QqWechat => 2,
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Web => "网易云网页版",
            Self::Kugou => "酷狗音乐",
            Self::KugouWechat => "酷狗音乐 · 微信",
            Self::Qq => "QQ 音乐",
            Self::QqWechat => "QQ 音乐 · 微信",
        }
    }

    pub(crate) fn hint(self) -> &'static str {
        match self {
            Self::Web => "用网易云音乐 App 扫码，登录后保存网页 Cookie",
            Self::Kugou => "用酷狗音乐 App 扫码，登录后保存会话 token",
            Self::KugouWechat => "用微信扫码授权，登录后保存酷狗会话 token",
            Self::Qq => "用手机 QQ 扫码；这是 QQ 互联网页授权，不是 QQ 客户端登录",
            Self::QqWechat => "用微信扫码授权，登录后保存 QQ 音乐票据与续期材料",
        }
    }

    pub(crate) fn platform(self) -> PlatformId {
        match self {
            Self::Web => PlatformId::Netease,
            Self::Kugou | Self::KugouWechat => PlatformId::Kugou,
            Self::Qq | Self::QqWechat => PlatformId::QQ,
        }
    }

    pub(crate) fn for_platform(platform: PlatformId) -> Self {
        match platform {
            PlatformId::Netease => Self::Web,
            PlatformId::Kugou => Self::Kugou,
            PlatformId::QQ => Self::Qq,
            PlatformId::Local => Self::Web,
        }
    }
}

/// 登录方式列表末尾的账号操作。登录态检测自动执行，不占用登录方式编号。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AccountAction {
    Logout,
}

impl AccountAction {
    pub(crate) const ALL: [Self; 1] = [Self::Logout];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Logout => "退出登录",
        }
    }

    pub(crate) fn note(self) -> &'static str {
        match self {
            Self::Logout => "删除本地会话文件",
        }
    }
}

pub(crate) const LOGIN_ACTION_ROWS: usize = AccountAction::ALL.len();

pub(super) fn login_flow_for_method(platform: PlatformId, method_id: &str) -> Option<LoginFlow> {
    if platform == PlatformId::Netease
        && method_id == music_adapter::netease::auth::LOGIN_METHOD_WEB_QR
    {
        return Some(LoginFlow::Web);
    }
    if platform == PlatformId::Kugou && method_id == music_adapter::kugou::auth::LOGIN_METHOD_APP_QR
    {
        return Some(LoginFlow::Kugou);
    }
    if platform == PlatformId::Kugou
        && method_id == music_adapter::kugou::auth::LOGIN_METHOD_WECHAT_QR
    {
        return Some(LoginFlow::KugouWechat);
    }
    if platform == PlatformId::QQ && method_id == music_adapter::qq::auth::LOGIN_METHOD_QQ_QR {
        return Some(LoginFlow::Qq);
    }
    if platform == PlatformId::QQ && method_id == music_adapter::qq::auth::LOGIN_METHOD_WECHAT_QR {
        return Some(LoginFlow::QqWechat);
    }
    None
}

/// 统一登录选择器的两级步骤：先选平台，再选登录方式。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LoginPickerStage {
    Platform {
        index: usize,
    },
    Method {
        platform: PlatformId,
        index: usize,
        notice: Option<String>,
    },
}

/// 扫码登录失败。`expired` 单独标出，方便界面提示重新获取二维码。
pub(crate) struct LoginFailure {
    pub message: String,
    pub expired: bool,
}

impl LoginFailure {
    pub(crate) fn failed(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            expired: false,
        }
    }

    pub(crate) fn expired() -> Self {
        Self {
            message: "二维码已过期或授权被取消，请重新获取".into(),
            expired: true,
        }
    }
}

/// 扫码登录弹窗状态。
pub(crate) enum LoginState {
    Hidden,
    /// 统一登录入口：先选平台，再查看该平台的全部登录方式。
    Picker {
        stage: LoginPickerStage,
    },
    /// 手机号 / 邮箱登录表单。密码只保存在进程内存中。
    Form {
        form: LoginForm,
    },
    /// 从本机浏览器导入网易云 / QQ Cookie。
    BrowserPicker {
        platform: PlatformId,
        method_id: &'static str,
        sources: Vec<BrowserCookieSource>,
        index: usize,
        notice: Option<String>,
    },
    /// 删除本地登录会话。
    AccountAction {
        platform: PlatformId,
        action: AccountAction,
        status: String,
    },
    Starting {
        status: String,
    },
    Waiting {
        qr: Vec<String>,
        url: String,
        status: String,
    },
    /// QQ 登录 PNG 解码失败时的兜底：打开系统图片查看器。
    WaitingImage {
        path: String,
        status: String,
    },
    Success(String),
    Expired(String),
    Failed(String),
}

impl LoginState {
    pub fn is_visible(&self) -> bool {
        !matches!(self, LoginState::Hidden)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoginFieldKind {
    Phone,
    CountryCode,
    Email,
    Password,
    Captcha,
    Path,
}

#[derive(Clone)]
pub(crate) struct LoginField {
    pub label: &'static str,
    pub value: TextInput,
    pub kind: LoginFieldKind,
    pub secret: bool,
}

impl LoginField {
    fn new(label: &'static str, value: impl Into<String>, kind: LoginFieldKind) -> Self {
        Self {
            label,
            value: TextInput::new(value),
            kind,
            secret: kind == LoginFieldKind::Password,
        }
    }
}

/// 网易云手机号 / 邮箱登录表单。
#[derive(Clone)]
pub(crate) struct LoginForm {
    pub platform: PlatformId,
    pub method_id: &'static str,
    pub title: &'static str,
    pub fields: Vec<LoginField>,
    pub focus: usize,
    pub status: Option<String>,
    pub sms_sent: bool,
}

impl LoginForm {
    pub(super) fn for_method(platform: PlatformId, method: LoginMethod) -> Option<Self> {
        if method.kind == LoginMethodKind::ImportedCookie {
            if platform != PlatformId::Kugou {
                return None;
            }
            let title = match platform {
                PlatformId::Netease => "导入网易云 Cookie",
                PlatformId::Kugou => "导入酷狗登录会话",
                PlatformId::QQ => "导入 QQ 音乐 Cookie",
                PlatformId::Local => "导入本地曲目",
            };
            return Some(Self {
                platform,
                method_id: method.id,
                title,
                fields: vec![LoginField::new("文件路径", "", LoginFieldKind::Path)],
                focus: 0,
                status: None,
                sms_sent: false,
            });
        }
        let (title, fields) = match (platform, method.id) {
            (PlatformId::Kugou, music_adapter::kugou::auth::LOGIN_METHOD_MOBILE_CAPTCHA) => (
                "酷狗手机验证码登录",
                vec![
                    LoginField::new("手机号", "", LoginFieldKind::Phone),
                    LoginField::new("验证码", "", LoginFieldKind::Captcha),
                ],
            ),
            (PlatformId::Netease, music_adapter::netease::auth::LOGIN_METHOD_MOBILE_PASSWORD) => (
                "网易云手机号密码登录",
                vec![
                    LoginField::new("手机号", "", LoginFieldKind::Phone),
                    LoginField::new("国家码", "86", LoginFieldKind::CountryCode),
                    LoginField::new("密码", "", LoginFieldKind::Password),
                ],
            ),
            (PlatformId::Netease, music_adapter::netease::auth::LOGIN_METHOD_MOBILE_CAPTCHA) => (
                "网易云短信验证码登录",
                vec![
                    LoginField::new("手机号", "", LoginFieldKind::Phone),
                    LoginField::new("国家码", "86", LoginFieldKind::CountryCode),
                    LoginField::new("验证码", "", LoginFieldKind::Captcha),
                ],
            ),
            (PlatformId::Netease, music_adapter::netease::auth::LOGIN_METHOD_EMAIL_PASSWORD) => (
                "网易云邮箱密码登录",
                vec![
                    LoginField::new("网易邮箱", "", LoginFieldKind::Email),
                    LoginField::new("密码", "", LoginFieldKind::Password),
                ],
            ),
            _ => return None,
        };
        Some(Self {
            platform,
            method_id: method.id,
            title,
            fields,
            focus: 0,
            status: None,
            sms_sent: false,
        })
    }

    pub(super) fn value(&self, kind: LoginFieldKind) -> &str {
        self.fields
            .iter()
            .find(|field| field.kind == kind)
            .map(|field| field.value.as_str())
            .unwrap_or_default()
    }

    pub(super) fn phone(&self) -> Result<(&str, &str), String> {
        let phone = self.value(LoginFieldKind::Phone).trim();
        let country = self.value(LoginFieldKind::CountryCode).trim();
        if phone.is_empty() || !phone.chars().all(|ch| ch.is_ascii_digit()) {
            return Err("手机号只能包含数字".into());
        }
        if country.is_empty() || !country.chars().all(|ch| ch.is_ascii_digit()) {
            return Err("国家码只能包含数字".into());
        }
        Ok((phone, country))
    }

    pub(super) fn into_request(mut self) -> Result<LoginRequest, String> {
        if self.method_id == imported_cookie_method(self.platform) {
            let path = self.take_trimmed(LoginFieldKind::Path);
            if path.is_empty() {
                return Err("请填写会话文件路径".into());
            }
            return Ok(LoginRequest::ImportSession {
                platform: self.platform,
                path,
            });
        }
        if self.platform == PlatformId::Kugou {
            return match self.method_id {
                music_adapter::kugou::auth::LOGIN_METHOD_MOBILE_CAPTCHA => {
                    let phone = self.take_trimmed(LoginFieldKind::Phone);
                    let captcha = self.take_trimmed(LoginFieldKind::Captcha);
                    if phone.is_empty() || !phone.chars().all(|ch| ch.is_ascii_digit()) {
                        return Err("手机号只能包含数字".into());
                    }
                    if captcha.is_empty() {
                        return Err("短信验证码不能为空".into());
                    }
                    Ok(LoginRequest::KugouCellphoneCaptcha { phone, captcha })
                }
                _ => Err("不支持的登录方式".into()),
            };
        }
        match self.method_id {
            music_adapter::netease::auth::LOGIN_METHOD_MOBILE_PASSWORD => {
                let phone = self.take_trimmed(LoginFieldKind::Phone);
                let country_code = self.take_country_code();
                let password = self.take_value(LoginFieldKind::Password);
                validate_phone(&phone, &country_code)?;
                if password.is_empty() {
                    return Err("密码不能为空".into());
                }
                Ok(LoginRequest::CellphonePassword {
                    phone,
                    country_code,
                    password,
                })
            }
            music_adapter::netease::auth::LOGIN_METHOD_MOBILE_CAPTCHA => {
                let phone = self.take_trimmed(LoginFieldKind::Phone);
                let country_code = self.take_country_code();
                let captcha = self.take_trimmed(LoginFieldKind::Captcha);
                validate_phone(&phone, &country_code)?;
                if captcha.is_empty() {
                    return Err("短信验证码不能为空".into());
                }
                Ok(LoginRequest::CellphoneCaptcha {
                    phone,
                    country_code,
                    captcha,
                })
            }
            music_adapter::netease::auth::LOGIN_METHOD_EMAIL_PASSWORD => {
                let email = self.take_trimmed(LoginFieldKind::Email);
                let password = self.take_value(LoginFieldKind::Password);
                if !email.contains('@') {
                    return Err("邮箱格式不正确".into());
                }
                if password.is_empty() {
                    return Err("密码不能为空".into());
                }
                Ok(LoginRequest::EmailPassword { email, password })
            }
            _ => Err("不支持的登录方式".into()),
        }
    }

    fn take_value(&mut self, kind: LoginFieldKind) -> String {
        self.fields
            .iter_mut()
            .find(|field| field.kind == kind)
            .map(|field| field.value.take())
            .unwrap_or_default()
    }

    fn take_trimmed(&mut self, kind: LoginFieldKind) -> String {
        self.take_value(kind).trim().to_string()
    }

    fn take_country_code(&mut self) -> String {
        let value = self.take_trimmed(LoginFieldKind::CountryCode);
        if value.is_empty() {
            "86".into()
        } else {
            value
        }
    }
}

fn validate_phone(phone: &str, country_code: &str) -> Result<(), String> {
    if phone.is_empty() || !phone.chars().all(|ch| ch.is_ascii_digit()) {
        return Err("手机号只能包含数字".into());
    }
    if country_code.is_empty() || !country_code.chars().all(|ch| ch.is_ascii_digit()) {
        return Err("国家码只能包含数字".into());
    }
    Ok(())
}

fn imported_cookie_method(platform: PlatformId) -> &'static str {
    match platform {
        PlatformId::Netease => music_adapter::netease::auth::LOGIN_METHOD_WEB_COOKIE,
        PlatformId::Kugou => music_adapter::kugou::auth::LOGIN_METHOD_TOKEN_IMPORT,
        PlatformId::QQ => music_adapter::qq::auth::LOGIN_METHOD_COOKIE_IMPORT,
        PlatformId::Local => "local-file",
    }
}

pub(crate) enum LoginRequest {
    ImportSession {
        platform: PlatformId,
        path: String,
    },
    ImportBrowser {
        platform: PlatformId,
        source: BrowserCookieSource,
    },
    CellphonePassword {
        phone: String,
        country_code: String,
        password: String,
    },
    CellphoneCaptcha {
        phone: String,
        country_code: String,
        captcha: String,
    },
    EmailPassword {
        email: String,
        password: String,
    },
    KugouCellphoneCaptcha {
        phone: String,
        captcha: String,
    },
}

pub(crate) struct NowPlaying {
    pub track: Track,
    pub availability: Option<Availability>,
    pub switched_from: Option<PlatformId>,
    pub note: Option<String>,
}

pub(crate) struct ResolvedPlayback {
    pub track: Track,
    pub url: PlayUrl,
    pub availability: Availability,
    pub switched_from: Option<PlatformId>,
    pub note: Option<String>,
    pub lyrics_fallback: Option<Track>,
}
