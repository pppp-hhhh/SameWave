//! 网易云网页版接口的响应结构。
//!
//! 网页接口的 id 同时存在数字与字符串两种形式；这里用 `WebId` 统一。
//! 只声明当前用到的字段，未知字段由 serde 忽略。

use serde::{Deserialize, Deserializer};
use std::fmt;

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum WebId {
    Number(i64),
    Text(String),
}

impl WebId {
    pub fn as_string(&self) -> String {
        match self {
            WebId::Number(value) => value.to_string(),
            WebId::Text(value) => value.clone(),
        }
    }
}

impl fmt::Display for WebId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.as_string())
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebArtist {
    #[serde(default)]
    pub id: Option<WebId>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebAlbum {
    #[serde(default)]
    pub id: Option<WebId>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub pic_url: Option<String>,
}

/// 专辑详情接口返回的完整专辑对象。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebAlbumRecord {
    pub id: WebId,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub pic_url: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub publish_time: Option<i64>,
    #[serde(default)]
    pub company: Option<String>,
    #[serde(default)]
    pub size: Option<u32>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub artists: Vec<WebArtist>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub alias: Vec<String>,
}

/// 歌手详情接口返回的完整歌手对象。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebArtistRecord {
    pub id: WebId,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub pic_url: Option<String>,
    #[serde(default)]
    pub brief_desc: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub alias: Vec<String>,
    #[serde(default)]
    pub followed: bool,
    #[serde(default)]
    pub music_size: Option<u32>,
    #[serde(default)]
    pub album_size: Option<u32>,
    #[serde(default)]
    pub mv_size: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebSong {
    pub id: WebId,
    #[serde(default)]
    pub name: String,
    /// 搜索接口使用 `ar`。
    #[serde(default)]
    pub ar: Vec<WebArtist>,
    /// 详情接口使用 `artists`。
    #[serde(default)]
    pub artists: Vec<WebArtist>,
    /// 搜索接口使用 `al`。
    #[serde(default)]
    pub al: Option<WebAlbum>,
    /// 详情接口使用 `album`。
    #[serde(default)]
    pub album: Option<WebAlbum>,
    #[serde(default)]
    pub dt: Option<i64>,
    #[serde(default)]
    pub duration: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebAlbumHit {
    pub id: WebId,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub pic_url: Option<String>,
    #[serde(default)]
    pub size: Option<u32>,
    #[serde(default)]
    pub artists: Vec<WebArtist>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebArtistHit {
    pub id: WebId,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub pic_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebCreator {
    #[serde(default)]
    pub id: Option<WebId>,
    #[serde(default)]
    pub nickname: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebPlaylistHit {
    pub id: WebId,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub cover_img_url: Option<String>,
    #[serde(default)]
    pub creator: Option<WebCreator>,
    #[serde(default)]
    pub track_count: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebTrackId {
    pub id: WebId,
}

/// 歌单详情、用户歌单、歌单广场与榜单共用的结构。
///
/// 不同入口返回的字段并不完全一致，因此除 `id` 外全部给默认值。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebPlaylist {
    pub id: WebId,
    #[serde(default, deserialize_with = "null_to_default")]
    pub name: String,
    /// 网易云网页版用 `specialType=5` 标记“我喜欢的音乐”。
    #[serde(default)]
    pub special_type: Option<i64>,
    #[serde(default)]
    pub cover_img_url: Option<String>,
    #[serde(default)]
    pub creator: Option<WebCreator>,
    #[serde(default)]
    pub track_count: Option<u32>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub tags: Vec<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub subscribed: bool,
    #[serde(default)]
    pub user_id: Option<WebId>,
    #[serde(default)]
    pub privacy: Option<i64>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub track_ids: Vec<WebTrackId>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub tracks: Vec<WebSong>,
    #[serde(default)]
    pub play_count: Option<u64>,
}

fn null_to_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// 网页接口的字节数偶尔以 `19440528.0` 这样的浮点形式返回。
fn opt_u64<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: Deserializer<'de>,
{
    use serde::de::Error;

    match Option::<serde_json::Number>::deserialize(deserializer)? {
        None => Ok(None),
        Some(number) => number
            .as_u64()
            .or_else(|| number.as_f64().map(|value| value.max(0.0) as u64))
            .map(Some)
            .ok_or_else(|| Error::custom(format!("无法把 {number} 解析为字节数"))),
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebMvArtist {
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebMvHit {
    pub id: WebId,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub artist_name: Option<String>,
    #[serde(default)]
    pub artists: Vec<WebMvArtist>,
    #[serde(default)]
    pub duration: Option<i64>,
}

/// MV 详情接口返回的完整 MV 对象。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebMvRecord {
    pub id: WebId,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub artist_name: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub artists: Vec<WebMvArtist>,
    #[serde(default)]
    pub desc: Option<String>,
    #[serde(default)]
    pub brief_desc: Option<String>,
    #[serde(default)]
    pub duration: Option<i64>,
    #[serde(default)]
    pub publish_time: Option<String>,
    #[serde(default)]
    pub play_count: Option<u64>,
    #[serde(default)]
    pub sub_count: Option<u64>,
    #[serde(default)]
    pub share_count: Option<u64>,
    #[serde(default)]
    pub comment_count: Option<u64>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub brs: Vec<WebMvBr>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WebMvBr {
    #[serde(default)]
    pub br: u32,
    #[serde(default, deserialize_with = "opt_u64")]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    #[serde(default)]
    pub songs: Vec<WebSong>,
    #[serde(default)]
    pub albums: Vec<WebAlbumHit>,
    #[serde(default)]
    pub artists: Vec<WebArtistHit>,
    #[serde(default)]
    pub playlists: Vec<WebPlaylistHit>,
    #[serde(default)]
    pub mvs: Vec<WebMvHit>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CloudSearchResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub result: Option<SearchResult>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SongDetailResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub songs: Vec<WebSong>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MvDetailResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub data: Option<WebMvRecord>,
}

/// MV 播放接口的 `data`。`code` 是资源级状态，和顶层 `code` 分开判断。
#[derive(Debug, Clone, Default, Deserialize)]
pub struct MvPlayItem {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub r: Option<u32>,
    #[serde(default, deserialize_with = "opt_u64")]
    pub size: Option<u64>,
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub expi: Option<u64>,
    #[serde(default)]
    pub msg: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MvPlayResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub data: Option<MvPlayItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumDetailResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub resource_state: bool,
    #[serde(default)]
    pub album: Option<WebAlbumRecord>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub songs: Vec<WebSong>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDetailResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    /// 上游歌手对象里 `followed` 可能重复，先保留为 `Value` 去重后再解析。
    #[serde(default)]
    pub artist: Option<serde_json::Value>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub hot_songs: Vec<WebSong>,
    #[serde(default)]
    pub more: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistAlbumsResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub hot_albums: Vec<WebAlbumHit>,
    #[serde(default)]
    pub more: bool,
}

/// 评论作者。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebCommentUser {
    #[serde(default)]
    pub nickname: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

/// 评论里被回复的楼层。
#[derive(Debug, Clone, Default, Deserialize)]
pub struct WebBeReplied {
    #[serde(default)]
    pub user: Option<WebCommentUser>,
}

/// 单条评论。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebComment {
    #[serde(default)]
    pub comment_id: Option<WebId>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub liked_count: Option<i64>,
    /// 毫秒时间戳。
    #[serde(default)]
    pub time: Option<i64>,
    #[serde(default)]
    pub user: Option<WebCommentUser>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub be_replied: Vec<WebBeReplied>,
}

/// `GET /api/v1/resource/comments/R_SO_4_<id>` 的响应。
///
/// 同一响应里同时带热门与最新两套列表；`hotComments` 不受 `limit` 约束，
/// 需要调用方自行截断。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentsResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub hot_comments: Vec<WebComment>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub comments: Vec<WebComment>,
}

/// `GET /api/v1/discovery/simiSong` 的响应。
///
/// 相似歌曲使用旧版歌曲结构（`duration` / `artists` / `album`）。
#[derive(Debug, Clone, Deserialize)]
pub struct SimilarSongsResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub songs: Vec<WebSong>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlaylistDetailResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub playlist: Option<WebPlaylist>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UserPlaylistResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub playlist: Vec<WebPlaylist>,
    #[serde(default)]
    pub more: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlaylistListResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub playlists: Vec<WebPlaylist>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ToplistResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub list: Vec<WebPlaylist>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreatePlaylistResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub id: Option<WebId>,
    #[serde(default)]
    pub playlist: Option<WebPlaylist>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SimpleCodeResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeTrialInfo {
    #[serde(default)]
    pub start: Option<i64>,
    #[serde(default)]
    pub end: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayUrlItem {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub br: Option<i64>,
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub fee: Option<i64>,
    #[serde(default)]
    pub level: Option<String>,
    #[serde(default)]
    pub free_trial_info: Option<FreeTrialInfo>,
    #[serde(default)]
    pub expi: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlayUrlResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub data: Vec<PlayUrlItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebAccount {
    #[serde(default)]
    pub id: Option<WebId>,
    #[serde(default)]
    pub nickname: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub vip_type: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebProfile {
    #[serde(default)]
    pub user_id: Option<WebId>,
    #[serde(default)]
    pub nickname: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub vip_type: Option<i64>,
    #[serde(default)]
    pub playlist_count: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AccountResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub account: Option<WebAccount>,
    #[serde(default)]
    pub profile: Option<WebProfile>,
}

/// `GET /api/v1/user/detail/<uid>` 的响应。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebUserDetailResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub profile: Option<WebProfile>,
}

/// `GET /api/song/like/get?uid=<uid>` 的响应。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LikedIdsResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub ids: Vec<WebId>,
}

/// `GET /api/artist/sublist` 的响应。这里只关心总数与可选的列表。
#[derive(Debug, Clone, Deserialize)]
pub struct ArtistSublistResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub count: Option<u32>,
}

/// `GET /api/v1/discovery/recommend/songs` 的响应。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyRecommendationData {
    #[serde(default, deserialize_with = "null_to_default")]
    pub daily_songs: Vec<WebSong>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DailyRecommendationResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub data: Option<DailyRecommendationData>,
}

/// 手机号 / 邮箱密码登录的响应。
#[derive(Debug, Clone, Deserialize)]
pub struct WebLoginResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub msg: Option<String>,
    /// 少数网关版本会把登录 Cookie 直接放在 JSON 里。
    #[serde(default)]
    pub cookie: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CaptchaSentResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub msg: Option<String>,
    #[serde(default)]
    pub data: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QrKeyResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub unikey: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrPollResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    /// 少数网关版本会把 Cookie 直接放在 JSON 里。
    #[serde(default)]
    pub cookie: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct LyricText {
    #[serde(default)]
    pub lyric: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct LyricResponse {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub lrc: Option<LyricText>,
    #[serde(default)]
    pub tlyric: Option<LyricText>,
    #[serde(default)]
    pub romalrc: Option<LyricText>,
}
