//! 网易云网页版真实接入。
//!
//! 使用 `music.163.com` 的公开网页接口 + Cookie（`MUSIC_U` / `__csrf`），
//! 全部使用数字 id。
//!
//! 未登录也能搜索、看详情和歌词；免费曲可匿名取流，付费/会员曲会明确返回
//! `NeedsAccount` 或 `Unauthorized`。扫码登录使用网页二维码。

mod album;
mod artist;
mod client;
mod comments;
mod config;
mod cookie;
mod dto;
mod load;
mod login;
mod lyric;
mod map;
mod mv;
mod playlist;
mod recommend;
mod search;
mod similar;
mod suggest;
mod user;

#[cfg(test)]
mod tests;

pub use config::NeteaseWebConfig;

use super::ID;
use async_trait::async_trait;
use client::WebClient;
use dto::AccountResponse;
use music_core::{
    Account, AlbumDetail, ArtistDetail, Availability, Comment, CommentSort, LoginMethod, Lyric,
    MvDetail, MvPlayUrl, Platform, PlatformCategorySupport, PlatformError, PlatformId,
    PlatformStatus, PlayUrl, Playlist, PlaylistDetail, Quality, SearchHit, SearchQuery, Track,
};
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

pub struct NeteaseWebPlatform {
    client: WebClient,
}

impl NeteaseWebPlatform {
    pub fn new(config: NeteaseWebConfig) -> Result<Self, PlatformError> {
        Ok(Self {
            client: WebClient::new(config)?,
        })
    }

    pub fn from_env() -> Result<Self, PlatformError> {
        Self::new(NeteaseWebConfig::from_env())
    }

    /// 用浏览器 Cookie 构造临时会话；网络登录态由 `status()` 验证。
    pub fn from_cookie(cookie: impl Into<String>) -> Result<Self, PlatformError> {
        let mut config = NeteaseWebConfig::from_env();
        config.initial_cookie = Some(cookie.into());
        Self::new(config)
    }

    /// 登录态摘要，不包含 Cookie 值。
    pub fn auth_summary(&self) -> &'static str {
        if self.client.is_logged_in() {
            "网页 Cookie 已加载"
        } else {
            "网页版匿名（未登录）"
        }
    }

    pub fn cookie_count(&self) -> usize {
        self.client.cookie_count()
    }

    /// 将当前内存 Cookie 写入配置的会话文件。
    pub fn save_session(&self) -> Result<(), PlatformError> {
        self.client.save_cookies()
    }

    /// 删除已保存的网易云网页会话文件。
    pub fn clear_session(&self) -> Result<Option<PathBuf>, PlatformError> {
        let Some(path) = &self.client.config().cookie_file else {
            return Ok(None);
        };
        match fs::remove_file(path) {
            Ok(()) => Ok(Some(path.clone())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(PlatformError::BadResponse {
                platform: ID,
                message: format!("删除网易云网页会话失败: {error}"),
            }),
        }
    }

    pub async fn song(&self, song_id: &str) -> Result<Track, PlatformError> {
        load::song(&self.client, song_id).await
    }

    /// 当前网页账号资料、会员与统计。
    pub async fn account(&self) -> Result<Account, PlatformError> {
        user::account(&self.client).await
    }

    pub async fn liked_song_ids(&self) -> Result<Vec<String>, PlatformError> {
        user::liked_song_ids(&self.client).await
    }

    pub async fn liked_songs(
        &self,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError> {
        user::liked_songs(&self.client, offset, limit).await
    }

    pub async fn set_track_liked(&self, track_id: &str, liked: bool) -> Result<(), PlatformError> {
        user::set_liked(&self.client, track_id, liked).await
    }

    pub async fn daily_recommendations(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        recommend::daily(&self.client, limit).await
    }

    pub async fn search_suggestions(
        &self,
        keyword: &str,
        limit: usize,
    ) -> Result<Vec<String>, PlatformError> {
        suggest::suggestions(&self.client, keyword, limit).await
    }

    pub async fn album_detail(&self, album_id: &str) -> Result<AlbumDetail, PlatformError> {
        album::detail(&self.client, album_id).await
    }

    pub async fn artist_detail(&self, artist_id: &str) -> Result<ArtistDetail, PlatformError> {
        artist::detail(&self.client, artist_id).await
    }

    pub async fn mv_detail(&self, mv_id: &str) -> Result<MvDetail, PlatformError> {
        mv::detail(&self.client, mv_id).await
    }

    pub async fn mv_play_url(&self, mv_id: &str, br: u32) -> Result<MvPlayUrl, PlatformError> {
        mv::play_url(&self.client, mv_id, br).await
    }

    pub async fn lyric(&self, song_id: &str) -> Result<Lyric, PlatformError> {
        lyric::fetch(&self.client, song_id).await
    }

    /// 歌单详情。`track_ids` 是完整顺序，`tracks` 只是详情附带的前 10 首。
    pub async fn playlist_detail(
        &self,
        playlist_id: &str,
    ) -> Result<PlaylistDetail, PlatformError> {
        playlist::detail(&self.client, playlist_id).await
    }

    /// 按 `track_ids` 的原始顺序取歌单曲目；`limit=None` 表示取全部。
    pub async fn playlist_tracks(
        &self,
        playlist_id: &str,
        offset: usize,
        limit: Option<usize>,
    ) -> Result<Vec<Track>, PlatformError> {
        playlist::tracks(&self.client, playlist_id, offset, limit).await
    }

    /// 一次请求返回歌单详情与全量曲目，适合 TUI 打开歌单时使用。
    pub async fn playlist_detail_with_tracks(
        &self,
        playlist_id: &str,
    ) -> Result<(PlaylistDetail, Vec<Track>), PlatformError> {
        playlist::detail_with_tracks(&self.client, playlist_id).await
    }

    /// 当前账号的歌单；`limit=None` 自动翻页取全部。
    pub async fn my_playlists(
        &self,
        limit: Option<usize>,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        playlist::my_playlists(&self.client, limit, offset).await
    }

    pub async fn playlist_square(
        &self,
        cat: &str,
        order: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        playlist::square(&self.client, cat, order, limit, offset).await
    }

    /// 只搜索网易云歌单，支持 offset。
    pub async fn search_playlists(
        &self,
        keyword: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        search::search_playlists(&self.client, keyword, limit, offset).await
    }

    /// 官方榜单列表。榜单本身也是歌单，详情用 `playlist_detail`。
    pub async fn toplist(&self) -> Result<Vec<Playlist>, PlatformError> {
        playlist::toplist(&self.client).await
    }

    pub async fn create_playlist(
        &self,
        name: &str,
        private: bool,
    ) -> Result<Playlist, PlatformError> {
        playlist::create(&self.client, name, private).await
    }

    pub async fn rename_playlist(
        &self,
        playlist_id: &str,
        name: &str,
    ) -> Result<(), PlatformError> {
        playlist::rename(&self.client, playlist_id, name).await
    }

    pub async fn set_playlist_desc(
        &self,
        playlist_id: &str,
        desc: &str,
    ) -> Result<(), PlatformError> {
        playlist::set_desc(&self.client, playlist_id, desc).await
    }

    pub async fn set_playlist_tags(
        &self,
        playlist_id: &str,
        tags: &[String],
    ) -> Result<(), PlatformError> {
        playlist::set_tags(&self.client, playlist_id, tags).await
    }

    pub async fn add_playlist_tracks(
        &self,
        playlist_id: &str,
        track_ids: &[String],
    ) -> Result<(), PlatformError> {
        playlist::add_tracks(&self.client, playlist_id, track_ids).await
    }

    pub async fn del_playlist_tracks(
        &self,
        playlist_id: &str,
        track_ids: &[String],
    ) -> Result<(), PlatformError> {
        playlist::del_tracks(&self.client, playlist_id, track_ids).await
    }

    pub async fn remove_playlist(&self, playlist_id: &str) -> Result<(), PlatformError> {
        playlist::remove(&self.client, playlist_id).await
    }

    pub async fn set_playlist_subscribed(
        &self,
        playlist_id: &str,
        subscribed: bool,
    ) -> Result<(), PlatformError> {
        playlist::subscribe(&self.client, playlist_id, subscribed).await
    }

    /// 网页扫码登录。成功后 Cookie 写入 `~/.config/music-player/netease-web-cookie.json`。
    ///
    /// `on_qr` 收到 `https://music.163.com/login?codekey=...`，`on_status` 收到
    /// 等待扫码 / 已扫码 / 登录成功。
    pub async fn login_with_qr<F, G>(
        &self,
        mut on_qr: F,
        mut on_status: G,
    ) -> Result<(), PlatformError>
    where
        F: FnMut(&str),
        G: FnMut(&str),
    {
        let session = login::start(&self.client).await?;
        on_qr(&session.qr_url);

        let started = Instant::now();
        let mut last_status = String::new();
        loop {
            if started.elapsed() >= login::LOGIN_TIMEOUT {
                return Err(PlatformError::Network {
                    platform: ID,
                    message: "网页二维码登录超时，请重新执行 login".into(),
                });
            }
            tokio::time::sleep(login::POLL_INTERVAL).await;

            match login::poll(&self.client, &session).await? {
                login::QrPoll::Waiting => notify_once(&mut last_status, "等待扫码", &mut on_status),
                login::QrPoll::Scanned => {
                    notify_once(&mut last_status, "已扫码，请在手机上确认", &mut on_status)
                }
                login::QrPoll::Confirmed => {
                    self.client.save_cookies()?;
                    on_status("登录成功，网页 Cookie 已保存");
                    return Ok(());
                }
                login::QrPoll::Expired => {
                    return Err(PlatformError::Unauthorized { platform: ID });
                }
                login::QrPoll::Unknown(message) => {
                    return Err(PlatformError::BadResponse {
                        platform: ID,
                        message: format!("网页二维码登录失败: {message}"),
                    });
                }
            }
        }
    }

    /// 手机号 + 密码登录，成功后保存网页 Cookie 并返回最新登录态。
    pub async fn login_with_cellphone_password(
        &self,
        phone: &str,
        country_code: &str,
        password: &str,
    ) -> Result<PlatformStatus, PlatformError> {
        login::login_cellphone(&self.client, phone, country_code, password).await?;
        self.persist_login_state().await
    }

    /// 手机号 + 短信验证码登录。
    pub async fn login_with_cellphone_captcha(
        &self,
        phone: &str,
        country_code: &str,
        captcha: &str,
    ) -> Result<PlatformStatus, PlatformError> {
        login::login_cellphone_captcha(&self.client, phone, country_code, captcha).await?;
        self.persist_login_state().await
    }

    /// 网易邮箱 + 密码登录。
    pub async fn login_with_email_password(
        &self,
        email: &str,
        password: &str,
    ) -> Result<PlatformStatus, PlatformError> {
        login::login_email(&self.client, email, password).await?;
        self.persist_login_state().await
    }

    /// 请求登录短信验证码。
    pub async fn send_login_captcha(
        &self,
        phone: &str,
        country_code: &str,
    ) -> Result<(), PlatformError> {
        login::send_captcha(&self.client, phone, country_code).await
    }

    async fn persist_login_state(&self) -> Result<PlatformStatus, PlatformError> {
        let status = self.status().await?;
        if !status.is_logged_in() {
            return Err(PlatformError::bad_response(
                ID,
                "登录接口返回成功，但账号状态复核仍未登录",
            ));
        }
        self.client.save_cookies()?;
        Ok(status)
    }
}

#[async_trait]
impl Platform for NeteaseWebPlatform {
    fn id(&self) -> PlatformId {
        ID
    }

    fn category_support(&self) -> Vec<PlatformCategorySupport> {
        search::support()
    }

    fn capabilities(&self) -> music_core::PlatformCapabilities {
        music_core::PlatformCapabilities {
            playlist_search: true,
            my_playlists: true,
            playlist_square: true,
            toplist: true,
            playlist_write: true,
            album_detail: true,
            artist_detail: true,
            mv_detail: true,
            daily_recommendations: true,
            liked_songs: true,
            liked_write: true,
            listening_history: false,
            cloud_tracks: false,
            followed_artists: false,
        }
    }

    fn login_methods(&self) -> Vec<LoginMethod> {
        crate::netease::auth::login_methods()
    }

    async fn status(&self) -> Result<PlatformStatus, PlatformError> {
        let had_cookie = self.client.is_logged_in();
        let response: AccountResponse = self.client.get_json(user::ENDPOINT_ACCOUNT, &[]).await?;
        if response.code == Some(301) {
            return Ok(PlatformStatus::LoggedOut);
        }
        client::ensure_ok(response.code, &response.message)?;

        let Some(account) = response.account else {
            return Ok(if had_cookie {
                PlatformStatus::Expired
            } else {
                PlatformStatus::LoggedOut
            });
        };

        let nickname = response
            .profile
            .as_ref()
            .and_then(|profile| profile.nickname.clone())
            .or_else(|| account.nickname.clone())
            .filter(|name| !name.trim().is_empty())
            .or_else(|| account.id.as_ref().map(|id| id.as_string()))
            .unwrap_or_else(|| "网易云用户".into());
        let vip_type = account.vip_type.or_else(|| {
            response
                .profile
                .as_ref()
                .and_then(|profile| profile.vip_type)
        });

        Ok(PlatformStatus::LoggedIn {
            account: nickname,
            vip: vip_type.unwrap_or(0) > 0,
        })
    }

    async fn account(&self) -> Result<Account, PlatformError> {
        NeteaseWebPlatform::account(self).await
    }

    async fn search(&self, query: &SearchQuery) -> Result<Vec<SearchHit>, PlatformError> {
        search::search(&self.client, query).await
    }

    async fn song_detail(&self, track: &Track) -> Result<Track, PlatformError> {
        ensure_track(track)?;
        load::song(&self.client, &track.source_id).await
    }

    async fn album_detail(&self, album_id: &str) -> Result<AlbumDetail, PlatformError> {
        album::detail(&self.client, album_id).await
    }

    async fn artist_detail(&self, artist_id: &str) -> Result<ArtistDetail, PlatformError> {
        artist::detail(&self.client, artist_id).await
    }

    async fn mv_detail(&self, mv_id: &str) -> Result<MvDetail, PlatformError> {
        NeteaseWebPlatform::mv_detail(self, mv_id).await
    }

    async fn mv_play_url(&self, mv_id: &str, br: u32) -> Result<MvPlayUrl, PlatformError> {
        NeteaseWebPlatform::mv_play_url(self, mv_id, br).await
    }

    async fn probe(&self, track: &Track) -> Result<Availability, PlatformError> {
        load::probe(&self.client, track, Quality::Low128).await
    }

    async fn play_url(&self, track: &Track, quality: Quality) -> Result<PlayUrl, PlatformError> {
        load::play_url(&self.client, track, quality).await
    }

    async fn lyric(&self, track: &Track) -> Result<Lyric, PlatformError> {
        ensure_track(track)?;
        lyric::fetch(&self.client, &track.source_id).await
    }

    async fn comments(
        &self,
        track: &Track,
        sort: CommentSort,
        limit: usize,
    ) -> Result<Vec<Comment>, PlatformError> {
        ensure_track(track)?;
        comments::fetch(&self.client, &track.source_id, sort, limit).await
    }

    async fn similar_songs(
        &self,
        track: &Track,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError> {
        ensure_track(track)?;
        similar::fetch(&self.client, &track.source_id, limit).await
    }

    async fn search_playlists(
        &self,
        keyword: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<music_core::Playlist>, PlatformError> {
        NeteaseWebPlatform::search_playlists(self, keyword, limit, offset).await
    }

    async fn playlist_detail(
        &self,
        playlist_id: &str,
    ) -> Result<music_core::PlaylistDetail, PlatformError> {
        NeteaseWebPlatform::playlist_detail(self, playlist_id).await
    }

    async fn playlist_tracks(
        &self,
        playlist_id: &str,
        offset: usize,
        limit: Option<usize>,
    ) -> Result<Vec<Track>, PlatformError> {
        NeteaseWebPlatform::playlist_tracks(self, playlist_id, offset, limit).await
    }

    async fn playlist_detail_with_tracks(
        &self,
        playlist_id: &str,
    ) -> Result<(music_core::PlaylistDetail, Vec<Track>), PlatformError> {
        NeteaseWebPlatform::playlist_detail_with_tracks(self, playlist_id).await
    }

    async fn my_playlists(
        &self,
        limit: Option<usize>,
        offset: usize,
    ) -> Result<Vec<music_core::Playlist>, PlatformError> {
        NeteaseWebPlatform::my_playlists(self, limit, offset).await
    }

    async fn playlist_square(
        &self,
        cat: &str,
        order: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<music_core::Playlist>, PlatformError> {
        NeteaseWebPlatform::playlist_square(self, cat, order, limit, offset).await
    }

    async fn toplist(&self) -> Result<Vec<music_core::Playlist>, PlatformError> {
        NeteaseWebPlatform::toplist(self).await
    }

    async fn liked_song_ids(&self) -> Result<Vec<String>, PlatformError> {
        NeteaseWebPlatform::liked_song_ids(self).await
    }

    async fn liked_songs(&self, offset: usize, limit: usize) -> Result<Vec<Track>, PlatformError> {
        NeteaseWebPlatform::liked_songs(self, offset, limit).await
    }

    async fn set_track_liked(&self, track_id: &str, liked: bool) -> Result<(), PlatformError> {
        NeteaseWebPlatform::set_track_liked(self, track_id, liked).await
    }

    async fn daily_recommendations(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        NeteaseWebPlatform::daily_recommendations(self, limit).await
    }

    async fn search_suggestions(
        &self,
        keyword: &str,
        limit: usize,
    ) -> Result<Vec<String>, PlatformError> {
        NeteaseWebPlatform::search_suggestions(self, keyword, limit).await
    }

    async fn create_playlist(
        &self,
        name: &str,
        private: bool,
    ) -> Result<music_core::Playlist, PlatformError> {
        NeteaseWebPlatform::create_playlist(self, name, private).await
    }

    async fn rename_playlist(&self, playlist_id: &str, name: &str) -> Result<(), PlatformError> {
        NeteaseWebPlatform::rename_playlist(self, playlist_id, name).await
    }

    async fn set_playlist_desc(&self, playlist_id: &str, desc: &str) -> Result<(), PlatformError> {
        NeteaseWebPlatform::set_playlist_desc(self, playlist_id, desc).await
    }

    async fn set_playlist_tags(
        &self,
        playlist_id: &str,
        tags: &[String],
    ) -> Result<(), PlatformError> {
        NeteaseWebPlatform::set_playlist_tags(self, playlist_id, tags).await
    }

    async fn add_playlist_tracks(
        &self,
        playlist_id: &str,
        track_ids: &[String],
    ) -> Result<(), PlatformError> {
        NeteaseWebPlatform::add_playlist_tracks(self, playlist_id, track_ids).await
    }

    async fn del_playlist_tracks(
        &self,
        playlist_id: &str,
        track_ids: &[String],
    ) -> Result<(), PlatformError> {
        NeteaseWebPlatform::del_playlist_tracks(self, playlist_id, track_ids).await
    }

    async fn remove_playlist(&self, playlist_id: &str) -> Result<(), PlatformError> {
        NeteaseWebPlatform::remove_playlist(self, playlist_id).await
    }

    async fn set_playlist_subscribed(
        &self,
        playlist_id: &str,
        subscribed: bool,
    ) -> Result<(), PlatformError> {
        NeteaseWebPlatform::set_playlist_subscribed(self, playlist_id, subscribed).await
    }
}

fn ensure_track(track: &Track) -> Result<(), PlatformError> {
    if track.source != ID {
        return Err(PlatformError::bad_response(ID, "传入曲目不属于网易云音乐"));
    }
    if track.source_id.trim().is_empty() {
        return Err(PlatformError::bad_response(ID, "曲目缺少歌曲 id"));
    }
    Ok(())
}

fn notify_once<F>(last: &mut String, message: &str, on_status: &mut F)
where
    F: FnMut(&str),
{
    if last != message {
        last.clear();
        last.push_str(message);
        on_status(message);
    }
}
