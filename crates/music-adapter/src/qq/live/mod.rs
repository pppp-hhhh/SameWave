//! QQ 社区 Web 真实接入。
//!
//! CLI 默认构造 `QqLivePlatform`。没有 Cookie 时允许匿名搜索、详情与探测，
//! 但 `purl` 为空会明确表现为「需登录」或「不可用」，不会伪造播放地址。
//!
//! 当前打通：
//! - `search`：综合搜索 `SearchAdaptor/do_search_v2`，按 section 归类；
//! - `detail`：`pf_song_detail_svr/get_song_detail_yqq`，拿到 `media_mid`；
//! - `lyric`：`PlayLyricInfo/GetPlayLyricInfo`，LRC + 翻译；
//! - `comments`：`CommentRead`，热门/最新评论；
//! - `similar_songs`：`TrackRelationServer/GetSimilarSongs`；
//! - `play_url`：`vkey.GetVkeyServer/CgiGetVkey`，Range 校验 + 403 刷新一次；
//! - `status` / `account`：登录资料、`vip_login_base` 会员状态与歌单统计；
//! - `playlist`：歌单详情、全量曲目、我的歌单、歌单搜索与“我喜欢”；
//! - `playlist_write`：新建 / 编辑 / 删除歌单、加删曲目、收藏歌单；
//! - `favorite`：红心状态读取与写入；
//! - `playlist_square` / `recommended_playlists`：推荐歌单流；
//! - `toplist`：`music.musicToplist.Toplist/GetAll` 与 `GetDetail`；
//! - `daily_recommendations` / `personal_fm`：账号级每日推荐与私人 FM；
//! - `radios` / `radio_tracks`：音乐电台列表与曲目；
//! - `podcasts` / `podcast_tracks`：长音频播客列表与节目；
//! - `search_suggestions` / `hot_searches`：输入联想与热搜；
//! - 歌词检索：`SearchCgiService + search_type=7`；
//! - `album_detail` / `artist_detail`：专辑资料与曲目、歌手热门歌曲与专辑；
//! - `mv_detail` / `mv_play_url`：`VideoDataServer` 详情与 `MvUrlProxy` 取流；
//! - `login`：QQ / 微信扫码授权换 `qm_keyst`，Cookie 保存到 `~/.config/music-player/`；
//! - `auth_refresh`：11109 等失效码触发单飞续期并重试一次。
//!
mod album;
mod artist;
mod auth_refresh;
mod client;
mod comment;
mod config;
mod cookie;
mod detail;
mod dto;
mod error;
mod favorite;
mod load;
mod login;
mod lyric;
mod map;
mod mv;
mod playlist;
mod playlist_write;
mod podcast;
mod radio;
mod rank;
mod recommend;
mod search;
mod similar;
mod suggest;
mod user;

#[cfg(test)]
mod features_tests;

#[cfg(test)]
mod catalog_tests;

#[cfg(test)]
mod write_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod mv_tests;

#[cfg(test)]
mod podcast_tests;

#[cfg(test)]
mod comment_write_tests;

pub use config::QqLiveConfig;
pub use cookie::default_cookie_file;
pub use login::{
    LoginState, QqLoginClient, QqLoginConfig, QqLoginSession, WechatLoginSession, WechatLoginState,
    LOGIN_TIMEOUT, POLL_INTERVAL, QR_REQUEST_TIMEOUT,
};

use crate::qq::ID;
use async_trait::async_trait;
use client::{comm, QqClient};
use music_core::{
    Account, AlbumDetail, ArtistDetail, Availability, Comment, CommentSort, LoginMethod, Lyric,
    MvDetail, MvPlayUrl, Platform, PlatformCategorySupport, PlatformError, PlatformId,
    PlatformStatus, PlayUrl, Playlist, PlaylistDetail, Quality, Radio, SearchHit, SearchQuery,
    Track, VipStatus,
};
use serde_json::json;

pub const LOGIN_MODULE: &str = "music.UserInfo.userInfoServer";
pub const LOGIN_METHOD: &str = "GetLoginUserInfo";

/// QQ 社区 Web 平台实现。
pub struct QqLivePlatform {
    client: QqClient,
}

impl QqLivePlatform {
    pub fn new(config: QqLiveConfig) -> Result<Self, PlatformError> {
        Ok(Self {
            client: QqClient::new(config)?,
        })
    }

    pub fn from_env() -> Result<Self, PlatformError> {
        Self::new(QqLiveConfig::from_env())
    }

    /// 登录态摘要，用于 CLI 展示。只说明有没有 Cookie。
    pub fn auth_summary(&self) -> &'static str {
        self.client.config().auth.summary()
    }

    /// 当前账号资料、会员状态与歌单统计。
    pub async fn account(&self) -> Result<Account, PlatformError> {
        user::account(&self.client).await
    }

    /// 当前账号的歌单；`limit=None` 表示取全部。
    pub async fn my_playlists(
        &self,
        limit: Option<usize>,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        playlist::my_playlists(&self.client, limit, offset).await
    }

    /// 歌单详情；“我喜欢”使用 ID `201`。
    pub async fn playlist_detail(
        &self,
        playlist_id: &str,
    ) -> Result<PlaylistDetail, PlatformError> {
        playlist::detail(&self.client, playlist_id).await
    }

    /// 按歌单原始顺序取曲目；`limit=None` 表示取全部。
    pub async fn playlist_tracks(
        &self,
        playlist_id: &str,
        offset: usize,
        limit: Option<usize>,
    ) -> Result<Vec<Track>, PlatformError> {
        playlist::tracks(&self.client, playlist_id, offset, limit).await
    }

    /// 详情与全量曲目一次返回，适合 TUI / 迁移。
    pub async fn playlist_detail_with_tracks(
        &self,
        playlist_id: &str,
    ) -> Result<(PlaylistDetail, Vec<Track>), PlatformError> {
        playlist::detail_with_tracks(&self.client, playlist_id).await
    }

    /// 只搜索 QQ 歌单。
    pub async fn search_playlists(
        &self,
        keyword: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        playlist::search_playlists(&self.client, keyword, limit, offset).await
    }

    /// 歌单广场 / 首页推荐歌单。
    pub async fn playlist_square(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        playlist::square(&self.client, limit, offset).await
    }

    /// 每日推荐曲目。
    pub async fn daily_recommendations(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        recommend::daily_tracks(&self.client, limit).await
    }

    /// 私人 FM。
    pub async fn personal_fm(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        recommend::personal_fm(&self.client, limit).await
    }

    /// 音乐电台列表。
    pub async fn radios(&self, limit: usize) -> Result<Vec<Radio>, PlatformError> {
        radio::list(&self.client, limit).await
    }

    /// 音乐电台曲目。
    pub async fn radio_tracks(
        &self,
        radio_id: &str,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError> {
        radio::tracks(&self.client, radio_id, limit).await
    }

    /// 长音频 / 播客列表。
    pub async fn podcasts(&self, limit: usize) -> Result<Vec<Radio>, PlatformError> {
        podcast::list(&self.client, limit).await
    }

    /// 长音频 / 播客节目。`podcast_id` 是长音频专辑 ID。
    pub async fn podcast_tracks(
        &self,
        podcast_id: &str,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError> {
        podcast::tracks(&self.client, podcast_id, limit).await
    }

    /// 发表歌曲评论，返回新评论 ID。仅 QQ 支持，且必须已登录。
    pub async fn post_comment(
        &self,
        track: &Track,
        content: &str,
    ) -> Result<String, PlatformError> {
        ensure_qq_track(track)?;
        let meta = detail::fetch(&self.client, &track.source_id).await?;
        let song_id = meta
            .song_id
            .ok_or_else(|| PlatformError::bad_response(ID, "QQ 歌曲详情缺少数字 song_id"))?;
        comment::add(&self.client, song_id, content).await
    }

    /// 删除自己的评论。
    pub async fn delete_comment(&self, comment_id: &str) -> Result<(), PlatformError> {
        comment::delete(&self.client, comment_id).await
    }

    /// 点赞或取消赞评论。
    pub async fn set_comment_liked(
        &self,
        comment_id: &str,
        liked: bool,
    ) -> Result<(), PlatformError> {
        comment::set_liked(&self.client, comment_id, liked).await
    }

    /// 搜索建议。
    pub async fn search_suggestions(
        &self,
        keyword: &str,
        limit: usize,
    ) -> Result<Vec<String>, PlatformError> {
        suggest::suggestions(&self.client, keyword, limit).await
    }

    /// 热搜。
    pub async fn hot_searches(&self, limit: usize) -> Result<Vec<String>, PlatformError> {
        suggest::hot_searches(&self.client, limit).await
    }

    /// 专辑详情与完整曲目。
    pub async fn album_detail(&self, album_id: &str) -> Result<AlbumDetail, PlatformError> {
        album::detail(&self.client, album_id).await
    }

    /// 歌手详情、热门歌曲与专辑。
    pub async fn artist_detail(&self, artist_id: &str) -> Result<ArtistDetail, PlatformError> {
        artist::detail(&self.client, artist_id).await
    }

    /// 手动刷新当前登录票据（CLI `music refresh qq` 使用）。
    pub async fn refresh_auth(&self) -> Result<(), PlatformError> {
        self.client.refresh_auth().await
    }

    async fn verify_or_refresh(
        &self,
        meta: &detail::QqTrackMeta,
        quality: Quality,
        play: PlayUrl,
    ) -> Result<PlayUrl, PlatformError> {
        match self.client.range_status(&play.url).await? {
            200 | 204 | 206 => Ok(play),
            403 => {
                let refreshed = load::fetch(&self.client, meta, quality).await?;
                match self.client.range_status(&refreshed.url).await? {
                    200 | 204 | 206 => Ok(refreshed),
                    status => Err(PlatformError::unavailable(
                        ID,
                        format!("刷新 vkey 后直链仍不可读（HTTP {status}）"),
                    )),
                }
            }
            status => Err(PlatformError::unavailable(
                ID,
                format!("直链校验失败（HTTP {status}）"),
            )),
        }
    }
}

#[async_trait]
impl Platform for QqLivePlatform {
    fn id(&self) -> PlatformId {
        ID
    }

    fn category_support(&self) -> Vec<PlatformCategorySupport> {
        search::CATEGORIES
            .iter()
            .map(|(category, param, note)| PlatformCategorySupport::new(*category, param, note))
            .collect()
    }

    fn capabilities(&self) -> music_core::PlatformCapabilities {
        let mut capabilities = music_core::PlatformCapabilities::read_only_playlists();
        capabilities.playlist_square = true;
        capabilities.toplist = true;
        capabilities.album_detail = true;
        capabilities.artist_detail = true;
        capabilities.mv_detail = true;
        capabilities.daily_recommendations = true;
        capabilities.playlist_write = true;
        capabilities.liked_songs = true;
        capabilities.liked_write = true;
        capabilities
    }

    fn login_methods(&self) -> Vec<LoginMethod> {
        crate::qq::auth::login_methods()
    }

    async fn status(&self) -> Result<PlatformStatus, PlatformError> {
        let auth = &self.client.config().auth;
        if !auth.is_logged_in() {
            return Ok(PlatformStatus::LoggedOut);
        }

        let body = json!({
            "comm": comm(auth),
            "req_0": {
                "module": LOGIN_MODULE,
                "method": LOGIN_METHOD,
                "param": {}
            }
        });

        match self.client.post(&body).await {
            Ok(value) => {
                let block = match self.client.pick_block(&value, &["req_0", "req"]) {
                    Ok(block) => block,
                    Err(PlatformError::Unauthorized { .. }) => return Ok(PlatformStatus::Expired),
                    Err(error) => return Err(error),
                };
                let account = user::profile_nickname(block)
                    .unwrap_or_else(|| auth.uin().unwrap_or_else(|| "QQ音乐".to_string()));
                // `GetLoginUserInfo` 不返回会员字段，会员状态单独查
                // `vip_login_base`；查询失败不影响“已登录”的判断。
                let vip = match user::fetch_vip(&self.client).await {
                    Ok(status) => status == VipStatus::Vip,
                    Err(PlatformError::Unauthorized { .. }) => return Ok(PlatformStatus::Expired),
                    Err(_) => false,
                };
                Ok(PlatformStatus::LoggedIn { account, vip })
            }
            Err(PlatformError::Unauthorized { .. }) => Ok(PlatformStatus::Expired),
            Err(error) => Err(error),
        }
    }

    async fn account(&self) -> Result<Account, PlatformError> {
        QqLivePlatform::account(self).await
    }

    async fn search(&self, query: &SearchQuery) -> Result<Vec<SearchHit>, PlatformError> {
        search::search(&self.client, query).await
    }

    async fn song_detail(&self, track: &Track) -> Result<Track, PlatformError> {
        ensure_qq_track(track)?;
        Ok(detail::fetch(&self.client, &track.source_id).await?.track)
    }

    async fn album_detail(&self, album_id: &str) -> Result<AlbumDetail, PlatformError> {
        QqLivePlatform::album_detail(self, album_id).await
    }

    async fn artist_detail(&self, artist_id: &str) -> Result<ArtistDetail, PlatformError> {
        QqLivePlatform::artist_detail(self, artist_id).await
    }

    async fn mv_detail(&self, mv_id: &str) -> Result<MvDetail, PlatformError> {
        mv::detail(&self.client, mv_id).await
    }

    async fn mv_play_url(&self, mv_id: &str, br: u32) -> Result<MvPlayUrl, PlatformError> {
        mv::play_url(&self.client, mv_id, br).await
    }

    async fn probe(&self, track: &Track) -> Result<Availability, PlatformError> {
        ensure_qq_track(track)?;
        let meta = detail::fetch(&self.client, &track.source_id).await?;
        load::probe(&self.client, &meta, Quality::Low128).await
    }

    async fn play_url(&self, track: &Track, quality: Quality) -> Result<PlayUrl, PlatformError> {
        ensure_qq_track(track)?;
        if load::file_type(quality).is_none() {
            return Err(PlatformError::unavailable(
                ID,
                format!("QQ 音乐不支持音质档位 {quality}"),
            ));
        }
        let meta = detail::fetch(&self.client, &track.source_id).await?;
        let play = load::fetch(&self.client, &meta, quality).await?;

        if self.client.config().verify_playback {
            self.verify_or_refresh(&meta, quality, play).await
        } else {
            Ok(play)
        }
    }

    async fn lyric(&self, track: &Track) -> Result<Lyric, PlatformError> {
        ensure_qq_track(track)?;
        let meta = detail::fetch(&self.client, &track.source_id).await?;
        lyric::fetch(&self.client, &track.source_id, meta.song_type).await
    }

    async fn comments(
        &self,
        track: &Track,
        sort: CommentSort,
        limit: usize,
    ) -> Result<Vec<Comment>, PlatformError> {
        ensure_qq_track(track)?;
        if limit == 0 {
            return Ok(Vec::new());
        }
        let meta = detail::fetch(&self.client, &track.source_id).await?;
        let song_id = meta
            .song_id
            .ok_or_else(|| PlatformError::bad_response(ID, "QQ 歌曲详情缺少数字 song_id"))?;
        comment::fetch(&self.client, song_id, sort, limit).await
    }

    async fn similar_songs(
        &self,
        track: &Track,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError> {
        ensure_qq_track(track)?;
        if limit == 0 {
            return Ok(Vec::new());
        }
        let meta = detail::fetch(&self.client, &track.source_id).await?;
        let song_id = meta
            .song_id
            .ok_or_else(|| PlatformError::bad_response(ID, "QQ 歌曲详情缺少数字 song_id"))?;
        similar::fetch(&self.client, song_id, limit).await
    }

    async fn search_playlists(
        &self,
        keyword: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        QqLivePlatform::search_playlists(self, keyword, limit, offset).await
    }

    async fn playlist_detail(&self, playlist_id: &str) -> Result<PlaylistDetail, PlatformError> {
        QqLivePlatform::playlist_detail(self, playlist_id).await
    }

    async fn playlist_tracks(
        &self,
        playlist_id: &str,
        offset: usize,
        limit: Option<usize>,
    ) -> Result<Vec<Track>, PlatformError> {
        QqLivePlatform::playlist_tracks(self, playlist_id, offset, limit).await
    }

    async fn playlist_detail_with_tracks(
        &self,
        playlist_id: &str,
    ) -> Result<(PlaylistDetail, Vec<Track>), PlatformError> {
        QqLivePlatform::playlist_detail_with_tracks(self, playlist_id).await
    }

    async fn my_playlists(
        &self,
        limit: Option<usize>,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        QqLivePlatform::my_playlists(self, limit, offset).await
    }

    async fn playlist_square(
        &self,
        _cat: &str,
        _order: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        QqLivePlatform::playlist_square(self, limit, offset).await
    }

    async fn toplist(&self) -> Result<Vec<Playlist>, PlatformError> {
        rank::toplist(&self.client).await
    }

    async fn daily_recommendations(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        QqLivePlatform::daily_recommendations(self, limit).await
    }

    async fn personal_fm(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        QqLivePlatform::personal_fm(self, limit).await
    }

    async fn recommended_playlists(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        recommend::recommended_playlists(&self.client, limit, offset).await
    }

    async fn radios(&self, limit: usize) -> Result<Vec<Radio>, PlatformError> {
        QqLivePlatform::radios(self, limit).await
    }

    async fn radio_tracks(
        &self,
        radio_id: &str,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError> {
        QqLivePlatform::radio_tracks(self, radio_id, limit).await
    }

    async fn podcasts(&self, limit: usize) -> Result<Vec<Radio>, PlatformError> {
        QqLivePlatform::podcasts(self, limit).await
    }

    async fn podcast_tracks(
        &self,
        podcast_id: &str,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError> {
        QqLivePlatform::podcast_tracks(self, podcast_id, limit).await
    }

    async fn search_suggestions(
        &self,
        keyword: &str,
        limit: usize,
    ) -> Result<Vec<String>, PlatformError> {
        QqLivePlatform::search_suggestions(self, keyword, limit).await
    }

    async fn hot_searches(&self, limit: usize) -> Result<Vec<String>, PlatformError> {
        QqLivePlatform::hot_searches(self, limit).await
    }

    async fn liked_song_ids(&self) -> Result<Vec<String>, PlatformError> {
        playlist::liked_song_ids(&self.client).await
    }

    async fn liked_songs(&self, offset: usize, limit: usize) -> Result<Vec<Track>, PlatformError> {
        playlist::liked_songs(&self.client, offset, limit).await
    }

    async fn set_track_liked(&self, track_id: &str, liked: bool) -> Result<(), PlatformError> {
        favorite::set_liked(&self.client, track_id, liked).await
    }

    async fn create_playlist(&self, name: &str, private: bool) -> Result<Playlist, PlatformError> {
        playlist_write::create(&self.client, name, private).await
    }

    async fn rename_playlist(&self, playlist_id: &str, name: &str) -> Result<(), PlatformError> {
        playlist_write::rename(&self.client, playlist_id, name).await
    }

    async fn set_playlist_desc(&self, playlist_id: &str, desc: &str) -> Result<(), PlatformError> {
        playlist_write::set_desc(&self.client, playlist_id, desc).await
    }

    async fn set_playlist_tags(
        &self,
        playlist_id: &str,
        tags: &[String],
    ) -> Result<(), PlatformError> {
        playlist_write::set_tags(&self.client, playlist_id, tags).await
    }

    async fn add_playlist_tracks(
        &self,
        playlist_id: &str,
        track_ids: &[String],
    ) -> Result<(), PlatformError> {
        playlist_write::add_tracks(&self.client, playlist_id, track_ids).await
    }

    async fn del_playlist_tracks(
        &self,
        playlist_id: &str,
        track_ids: &[String],
    ) -> Result<(), PlatformError> {
        playlist_write::del_tracks(&self.client, playlist_id, track_ids).await
    }

    async fn remove_playlist(&self, playlist_id: &str) -> Result<(), PlatformError> {
        playlist_write::delete(&self.client, playlist_id).await
    }

    async fn set_playlist_subscribed(
        &self,
        playlist_id: &str,
        subscribed: bool,
    ) -> Result<(), PlatformError> {
        playlist_write::set_subscribed(&self.client, playlist_id, subscribed).await
    }
}

fn ensure_qq_track(track: &Track) -> Result<(), PlatformError> {
    if track.source != ID {
        return Err(PlatformError::bad_response(ID, "传入曲目不属于 QQ 音乐"));
    }
    if track.source_id.trim().is_empty() {
        return Err(PlatformError::bad_response(ID, "曲目缺少 songmid"));
    }
    Ok(())
}
