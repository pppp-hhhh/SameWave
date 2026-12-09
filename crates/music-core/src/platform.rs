//! 平台抽象。
//!
//! 每家平台实现同一个 trait，上层（music-service / cli / 将来的 gpui 界面）
//! 只依赖这个 trait，不关心底层是网页版还是社区接口。

use crate::model::{
    Account, AlbumDetail, ArtistDetail, ArtistItem, Availability, Comment, CommentSort,
    LoginMethod, Lyric, MvDetail, MvPlayUrl, PlatformId, PlayUrl, Playlist, PlaylistDetail,
    Quality, Radio, SearchCategory, SearchHit, SearchQuery, Track,
};
use async_trait::async_trait;
use std::fmt;

/// 平台侧错误。
#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    /// 网络层失败（超时、连接、HTTP 非 2xx）。
    #[error("{platform} 网络错误: {message}")]
    Network {
        platform: PlatformId,
        message: String,
    },

    /// 登录态缺失或已过期，需要重新登录。
    #[error("{platform} 未登录或登录已过期")]
    Unauthorized { platform: PlatformId },

    /// 接口返回了预期之外的结构。
    #[error("{platform} 响应格式异常: {message}")]
    BadResponse {
        platform: PlatformId,
        message: String,
    },

    /// 风控命中（SSA 验证码、频率限制、设备验证）。
    #[error("{platform} 疑似触发风控: {message}")]
    RiskControl {
        platform: PlatformId,
        message: String,
    },

    /// 本地配置或签名材料有误，请求未通过平台校验。
    #[error("{platform} 配置错误: {message}")]
    Config {
        platform: PlatformId,
        message: String,
    },

    /// 平台明确返回不可播放（无版权、当前端不提供、需要付费/会员）。
    ///
    /// 这类情况不是网络异常，也不是响应格式错误；`probe` 会尽量提前识别，
    /// 但调用方跳过探测直接取流时仍可能收到它。
    #[error("{platform} 当前不可播放: {reason}")]
    Unavailable {
        platform: PlatformId,
        reason: String,
    },

    /// 该平台不支持这个分类。
    #[error("{platform} 不支持分类 {category}")]
    UnsupportedCategory {
        platform: PlatformId,
        category: SearchCategory,
    },

    /// 该实现尚未接入。
    #[error("{platform} 的 {feature} 尚未实现")]
    NotImplemented {
        platform: PlatformId,
        feature: &'static str,
    },
}

impl PlatformError {
    pub fn network(platform: PlatformId, message: impl fmt::Display) -> Self {
        Self::Network {
            platform,
            message: message.to_string(),
        }
    }

    pub fn bad_response(platform: PlatformId, message: impl fmt::Display) -> Self {
        Self::BadResponse {
            platform,
            message: message.to_string(),
        }
    }

    pub fn config(platform: PlatformId, message: impl fmt::Display) -> Self {
        Self::Config {
            platform,
            message: message.to_string(),
        }
    }

    pub fn unavailable(platform: PlatformId, reason: impl fmt::Display) -> Self {
        Self::Unavailable {
            platform,
            reason: reason.to_string(),
        }
    }
}

/// 登录状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformStatus {
    LoggedOut,
    LoggedIn {
        /// 账号展示名（昵称或 uid）。
        account: String,
        /// 是否会员 —— 决定能不能拿高音质。
        vip: bool,
    },
    /// 本地存了凭据但已失效。
    Expired,
}

impl PlatformStatus {
    pub fn is_logged_in(&self) -> bool {
        matches!(self, PlatformStatus::LoggedIn { .. })
    }

    pub fn describe(&self) -> String {
        match self {
            PlatformStatus::LoggedIn { account, vip } => {
                if *vip {
                    format!("已登录 {account} (VIP)")
                } else {
                    format!("已登录 {account}")
                }
            }
            _ => String::new(),
        }
    }
}

/// 平台能力表。
///
/// 上层界面在进入某个功能前用它做预检，避免先展示入口、执行后才收到
/// `NotImplemented`。各平台按实际接入情况显式声明，未声明的能力默认关闭。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformCapabilities {
    /// 支持歌单搜索。
    pub playlist_search: bool,
    /// 支持“我的歌单”。
    pub my_playlists: bool,
    /// 支持歌单广场。
    pub playlist_square: bool,
    /// 支持官方榜单。
    pub toplist: bool,
    /// 支持歌单写操作（新建、改名、加删曲目等）。
    pub playlist_write: bool,
    /// 支持专辑详情。
    pub album_detail: bool,
    /// 支持歌手详情。
    pub artist_detail: bool,
    /// 支持 MV 详情。
    pub mv_detail: bool,
    /// 支持每日推荐。
    pub daily_recommendations: bool,
    /// 支持读取“我喜欢的音乐”。
    pub liked_songs: bool,
    /// 支持红心/取消红心。
    pub liked_write: bool,
    /// 支持读取账号听歌历史。
    pub listening_history: bool,
    /// 支持读取账号云盘曲目。
    pub cloud_tracks: bool,
    /// 支持读取账号关注歌手。
    pub followed_artists: bool,
}

impl PlatformCapabilities {
    /// 只读歌单能力：搜索与“我的歌单”。
    pub const fn read_only_playlists() -> Self {
        Self {
            playlist_search: true,
            my_playlists: true,
            playlist_square: false,
            toplist: false,
            playlist_write: false,
            album_detail: false,
            artist_detail: false,
            mv_detail: false,
            daily_recommendations: false,
            liked_songs: false,
            liked_write: false,
            listening_history: false,
            cloud_tracks: false,
            followed_artists: false,
        }
    }
}

impl Default for PlatformCapabilities {
    fn default() -> Self {
        Self {
            playlist_search: false,
            my_playlists: false,
            playlist_square: false,
            toplist: false,
            playlist_write: false,
            album_detail: false,
            artist_detail: false,
            mv_detail: false,
            daily_recommendations: false,
            liked_songs: false,
            liked_write: false,
            listening_history: false,
            cloud_tracks: false,
            followed_artists: false,
        }
    }
}

/// 某平台对某个统一分类的支持情况。
///
/// 用于把「统一类别」翻译成「平台自己的官方参数」，也是分类对照表的来源。
#[derive(Debug, Clone)]
pub struct PlatformCategorySupport {
    /// 统一分类。
    pub category: SearchCategory,
    /// 该平台官方接口里对应的参数值（如网易云 type=1、酷狗 type=song、QQ t=0）。
    pub platform_param: &'static str,
    /// 备注：接口路径或额外说明。
    pub note: &'static str,
}

impl PlatformCategorySupport {
    pub fn new(category: SearchCategory, platform_param: &'static str, note: &'static str) -> Self {
        Self {
            category,
            platform_param,
            note,
        }
    }
}

/// 平台能力抽象。
#[async_trait]
pub trait Platform: Send + Sync {
    fn id(&self) -> PlatformId;

    /// 该平台官方支持的搜索分类与参数映射。
    fn category_support(&self) -> Vec<PlatformCategorySupport>;

    /// 该平台已经接入的可选能力。默认全部关闭，由各平台显式声明。
    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities::default()
    }

    /// 该平台支持的登录方式。默认空列表；平台必须显式声明已接入与规划中的方式。
    ///
    /// 这里只返回元数据，不读取或返回任何凭据。`Available` 项必须有真实执行器；
    /// 未接入的方式标为 `Planned`，上层不得尝试执行。
    fn login_methods(&self) -> Vec<LoginMethod> {
        Vec::new()
    }

    /// 查询当前登录状态。启动时调用一次，用于决定降级策略。
    async fn status(&self) -> Result<PlatformStatus, PlatformError>;

    /// 查询当前账号资料、会员与统计。账号级能力，未登录时返回 `Unauthorized`。
    async fn account(&self) -> Result<Account, PlatformError> {
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "个人账号",
        })
    }

    /// 按官方分类搜索。
    async fn search(&self, query: &SearchQuery) -> Result<Vec<SearchHit>, PlatformError>;

    /// 取单曲的完整详情。
    ///
    /// 平台返回的搜索结果是精简版；详情应补全封面、词曲编等字段。
    async fn song_detail(&self, track: &Track) -> Result<Track, PlatformError> {
        let _ = track;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "歌曲详情",
        })
    }

    /// 取专辑详情与曲目。
    async fn album_detail(&self, album_id: &str) -> Result<AlbumDetail, PlatformError> {
        let _ = album_id;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "专辑详情",
        })
    }

    /// 取歌手详情、热门歌曲与热门专辑。
    async fn artist_detail(&self, artist_id: &str) -> Result<ArtistDetail, PlatformError> {
        let _ = artist_id;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "歌手详情",
        })
    }

    /// 取 MV 详情与可用清晰度。
    async fn mv_detail(&self, mv_id: &str) -> Result<MvDetail, PlatformError> {
        let _ = mv_id;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "MV 详情",
        })
    }

    /// 取 MV 播放直链。`br` 使用网页接口的 240 / 480 / 720 / 1080。
    async fn mv_play_url(&self, mv_id: &str, br: u32) -> Result<MvPlayUrl, PlatformError> {
        let _ = (mv_id, br);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "MV 播放",
        })
    }

    /// 探测某首歌在**当前账号**下能否播放。
    ///
    /// 这是换源调度的前置步骤：先探测、再取流，避免拿到 403/空 URL 才知道不行。
    async fn probe(&self, track: &Track) -> Result<Availability, PlatformError>;

    /// 取播放直链。短时效，不可缓存为长期状态。
    async fn play_url(&self, track: &Track, quality: Quality) -> Result<PlayUrl, PlatformError>;

    /// 取歌词。平台尚未接入歌词接口时明确返回 `NotImplemented`，不伪造空歌词。
    async fn lyric(&self, track: &Track) -> Result<Lyric, PlatformError> {
        let _ = track;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "歌词",
        })
    }

    /// 取歌曲评论。
    async fn comments(
        &self,
        track: &Track,
        sort: CommentSort,
        limit: usize,
    ) -> Result<Vec<Comment>, PlatformError> {
        let _ = (track, sort, limit);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "歌曲评论",
        })
    }

    /// 取相似歌曲。
    async fn similar_songs(
        &self,
        track: &Track,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError> {
        let _ = (track, limit);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "相似歌曲",
        })
    }

    /// 搜索歌单。`offset` 与 `limit` 作用于歌单列表。
    async fn search_playlists(
        &self,
        keyword: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        let _ = (keyword, limit, offset);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "歌单搜索",
        })
    }

    /// 歌单详情。`tracks` 只允许是详情接口附带的预览。
    async fn playlist_detail(&self, playlist_id: &str) -> Result<PlaylistDetail, PlatformError> {
        let _ = playlist_id;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "歌单详情",
        })
    }

    /// 按歌单原始顺序取曲目；`limit=None` 表示从 `offset` 起取全部。
    async fn playlist_tracks(
        &self,
        playlist_id: &str,
        offset: usize,
        limit: Option<usize>,
    ) -> Result<Vec<Track>, PlatformError> {
        let _ = (playlist_id, offset, limit);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "歌单曲目",
        })
    }

    /// 一次返回歌单详情与完整曲目，供 TUI 打开歌单时使用。
    async fn playlist_detail_with_tracks(
        &self,
        playlist_id: &str,
    ) -> Result<(PlaylistDetail, Vec<Track>), PlatformError> {
        let detail = self.playlist_detail(playlist_id).await?;
        let tracks = self.playlist_tracks(playlist_id, 0, None).await?;
        Ok((detail, tracks))
    }

    /// 当前账号的歌单；`limit=None` 表示自动翻页取全部。
    async fn my_playlists(
        &self,
        limit: Option<usize>,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        let _ = (limit, offset);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "我的歌单",
        })
    }

    async fn playlist_square(
        &self,
        cat: &str,
        order: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        let _ = (cat, order, limit, offset);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "歌单广场",
        })
    }

    async fn toplist(&self) -> Result<Vec<Playlist>, PlatformError> {
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "榜单列表",
        })
    }

    /// “我喜欢的音乐”完整歌曲 id。用于 TUI 红心状态与批量展示。
    async fn liked_song_ids(&self) -> Result<Vec<String>, PlatformError> {
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "喜欢列表",
        })
    }

    /// “我喜欢的音乐”曲目，按收藏顺序分页。
    async fn liked_songs(&self, offset: usize, limit: usize) -> Result<Vec<Track>, PlatformError> {
        let _ = (offset, limit);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "喜欢列表",
        })
    }

    /// 账号听歌历史，按平台返回顺序。未接入的平台明确返回 `NotImplemented`。
    async fn listening_history(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        let _ = limit;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "听歌历史",
        })
    }

    /// 账号云盘曲目。未接入的平台明确返回 `NotImplemented`。
    async fn cloud_tracks(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        let _ = limit;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "云盘",
        })
    }

    /// 账号关注歌手；第二个返回值表示是否还有下一页。
    async fn followed_artists(
        &self,
        page: usize,
    ) -> Result<(Vec<ArtistItem>, bool), PlatformError> {
        let _ = page;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "关注歌手",
        })
    }

    /// 设置或取消单曲红心。账号级写操作，未登录时返回 `Unauthorized`。
    async fn set_track_liked(&self, track_id: &str, liked: bool) -> Result<(), PlatformError> {
        let _ = (track_id, liked);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "红心",
        })
    }

    /// 每日推荐曲目。账号级能力，未登录时明确返回 `Unauthorized`。
    async fn daily_recommendations(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        let _ = limit;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "每日推荐",
        })
    }

    /// 私人 FM / 猜你喜欢。账号级能力，未登录时明确返回 `Unauthorized`。
    async fn personal_fm(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        let _ = limit;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "私人 FM",
        })
    }

    /// 首页推荐歌单。`offset` 作用于推荐流游标。
    async fn recommended_playlists(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        let _ = (limit, offset);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "推荐歌单",
        })
    }

    /// 电台 / 电台分组列表。
    async fn radios(&self, limit: usize) -> Result<Vec<Radio>, PlatformError> {
        let _ = limit;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "电台列表",
        })
    }

    /// 电台曲目（音乐电台，不是长音频节目列表）。
    async fn radio_tracks(
        &self,
        radio_id: &str,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError> {
        let _ = (radio_id, limit);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "电台曲目",
        })
    }

    /// 长音频 / 播客列表。与音乐电台是两套 ID 体系，不能混用。
    async fn podcasts(&self, limit: usize) -> Result<Vec<Radio>, PlatformError> {
        let _ = limit;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "长音频列表",
        })
    }

    /// 长音频 / 播客节目列表。`podcast_id` 是长音频专辑 ID。
    async fn podcast_tracks(
        &self,
        podcast_id: &str,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError> {
        let _ = (podcast_id, limit);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "长音频节目",
        })
    }

    /// 搜索建议（输入联想）。
    async fn search_suggestions(
        &self,
        keyword: &str,
        limit: usize,
    ) -> Result<Vec<String>, PlatformError> {
        let _ = (keyword, limit);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "搜索建议",
        })
    }

    /// 热搜词。
    async fn hot_searches(&self, limit: usize) -> Result<Vec<String>, PlatformError> {
        let _ = limit;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "热搜",
        })
    }

    async fn create_playlist(&self, name: &str, private: bool) -> Result<Playlist, PlatformError> {
        let _ = (name, private);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "创建歌单",
        })
    }

    async fn rename_playlist(&self, playlist_id: &str, name: &str) -> Result<(), PlatformError> {
        let _ = (playlist_id, name);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "重命名歌单",
        })
    }

    async fn set_playlist_desc(&self, playlist_id: &str, desc: &str) -> Result<(), PlatformError> {
        let _ = (playlist_id, desc);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "修改歌单描述",
        })
    }

    async fn set_playlist_tags(
        &self,
        playlist_id: &str,
        tags: &[String],
    ) -> Result<(), PlatformError> {
        let _ = (playlist_id, tags);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "修改歌单标签",
        })
    }

    async fn add_playlist_tracks(
        &self,
        playlist_id: &str,
        track_ids: &[String],
    ) -> Result<(), PlatformError> {
        let _ = (playlist_id, track_ids);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "向歌单添加歌曲",
        })
    }

    async fn del_playlist_tracks(
        &self,
        playlist_id: &str,
        track_ids: &[String],
    ) -> Result<(), PlatformError> {
        let _ = (playlist_id, track_ids);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "从歌单移除歌曲",
        })
    }

    async fn remove_playlist(&self, playlist_id: &str) -> Result<(), PlatformError> {
        let _ = playlist_id;
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "删除歌单",
        })
    }

    async fn set_playlist_subscribed(
        &self,
        playlist_id: &str,
        subscribed: bool,
    ) -> Result<(), PlatformError> {
        let _ = (playlist_id, subscribed);
        Err(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "收藏歌单",
        })
    }
}

/// 便捷方法：只取单曲结果。
pub async fn search_tracks(
    platform: &dyn Platform,
    keyword: &str,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    let hits = platform
        .search(&SearchQuery::new(keyword, SearchCategory::Song, limit))
        .await?;
    Ok(hits
        .into_iter()
        .filter_map(|h| match h {
            SearchHit::Track(t) => Some(t),
            _ => None,
        })
        .collect())
}
