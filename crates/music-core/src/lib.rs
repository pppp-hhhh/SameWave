//! 音乐聚合播放器的核心领域模型。
//!
//! 这里定义三件事：
//! 1. 统一领域模型 model/ —— 曲目、搜索、歌词、评论、电台、排行榜、账户；
//! 2. 平台抽象 Platform —— 每家实现登录、分类搜索、探测、取流；
//! 3. 可用性 Availability —— 换源调度的唯一判据。

pub mod model;
pub mod platform;

pub use model::{
    Account, AccountSlot, Album, AlbumDetail, Artist, ArtistDetail, ArtistItem, Availability,
    Comment, CommentSort, Credits, LoginMethod, LoginMethodKind, LoginMethodStatus, Lyric,
    LyricHit, LyricKind, LyricLine, MvDetail, MvItem, MvPlayUrl, MvQuality, PlatformId, PlayUrl,
    Playlist, PlaylistDetail, Quality, Radio, RadioProgram, RankingBoard, SearchCategory,
    SearchHit, SearchQuery, Syllable, Track, VipStatus,
};
pub use platform::{
    Platform, PlatformCapabilities, PlatformCategorySupport, PlatformError, PlatformStatus,
};
