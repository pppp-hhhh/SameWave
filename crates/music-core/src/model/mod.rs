//! 领域模型。
//!
//! 按实体分组：
//! - platform : 平台标识与音质档位
//! - track    : 曲目、可用性、播放直链
//! - search   : 搜索分类、请求、结果
//! - entity   : 专辑 / 歌手 / 歌单 / MV / 歌词命中
//! - album    : 专辑详情
//! - artist   : 歌手详情
//! - mv       : MV 详情与播放直链
//! - lyric    : 歌词（行级与逐字）
//! - comment  : 评论
//! - radio    : 电台与节目
//! - rank     : 排行榜
//! - account  : 账户与会员
//! - login    : 登录方式与账号槽位

pub mod account;
pub mod album;
pub mod artist;
pub mod comment;
pub mod entity;
pub mod login;
pub mod lyric;
pub mod mv;
pub mod platform;
pub mod radio;
pub mod rank;
pub mod search;
pub mod track;

pub use account::{Account, VipStatus};
pub use album::AlbumDetail;
pub use artist::ArtistDetail;
pub use comment::{Comment, CommentSort};
pub use entity::{Album, ArtistItem, LyricHit, MvItem, Playlist, PlaylistDetail};
pub use login::{AccountSlot, LoginMethod, LoginMethodKind, LoginMethodStatus};
pub use lyric::{Lyric, LyricKind, LyricLine, Syllable};
pub use mv::{MvDetail, MvPlayUrl, MvQuality};
pub use platform::{PlatformId, Quality};
pub use radio::{Radio, RadioProgram};
pub use rank::RankingBoard;
pub use search::{SearchCategory, SearchHit, SearchQuery};
pub use track::{Artist, Availability, Credits, PlayUrl, Track};
