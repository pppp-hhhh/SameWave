//! 酷狗真实接入。
//!
//! 默认使用公开移动端接口：匿名可搜索、取歌词与免费曲试听/播放。
//! 当外部同时提供 `KUGOU_SIGN_SALT` 与 `KUGOU_URL_KEY_SALT` 时，自动切到
//! 社区网关，使用权益查询和签名取流；两条路径都不会伪造播放结果。
//!
//! - `search`：公开接口支持单曲、专辑、歌手、歌单、MV、歌词；
//! - `probe` / `play_url`：公开接口只接受明确返回的非空 URL，付费/会员曲
//!   映射为 `NeedsAccount` / `Unauthorized`；
//! - `lyric`：歌词搜索 + base64 LRC 下载；
//!
//! - `login`：`/v2/qrcode` + `/v2/get_userinfo_qrcode`，成功后保存会话。
//!   登录签名材料按环境变量 → macOS Keychain 的顺序解析，可用
//!   `store_login_sign_salt_interactive()` 一次性写入 Keychain。
//!   缺少材料时可运行 `music kugou-salt sync` 自动获取三项材料。
//! - `register`：登录后调用官方设备注册接口刷新 `dfid`，不伪造 SSA 结果。
//!
//! 歌曲/专辑/歌手/MV 详情、歌单读写与广场、榜单、评论、相似歌曲、推荐、
//! 搜索建议、电台/长音频、账号扩展均由 `live/` 内同名模块实现；上层的
//! `detail` / `playlist` / `user` 等顶层文件仅保留平台接口规划骨架。

mod client;
mod comment;
mod config;
mod crypto;
mod detail;
mod dto;
mod extract;
mod keychain;
mod load;
mod login;
mod lyric;
mod map;
mod mv;
mod playlist;
mod playlist_write;
mod public;
mod radio;
mod rank;
mod recommend;
mod register;
mod salt_sync;
mod search;
mod sign;
mod similar;
mod suggest;
mod user;

#[cfg(test)]
mod features_tests;
#[cfg(test)]
mod playlist_tests;
#[cfg(test)]
mod public_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;

use crate::kugou::ID;
use async_trait::async_trait;
use client::KugouClient;
use dto::{
    AlbumRecord, ArtistRecord, LyricRecord, MvRecord, PlaylistRecord, PrivilegeData, RawPage,
    SongRecord, UrlData,
};
use music_core::{
    Account, AlbumDetail, ArtistDetail, Availability, Comment, CommentSort, LoginMethod, Lyric,
    MvDetail, MvPlayUrl, Platform, PlatformCategorySupport, PlatformError, PlatformId,
    PlatformStatus, PlayUrl, Playlist, PlaylistDetail, Quality, Radio, SearchHit, SearchQuery,
    Track,
};
use public::PublicClient;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::BTreeMap;

pub use config::{
    clear_session, gateway_sign_salt, load_session, login_sign_salt, save_session,
    store_login_sign_salt_interactive, url_key_sign_salt, ConfigError, DeviceConfig, Edition,
    LiveConfig, LoginConfig, StoredSession,
};
pub use login::{import_session, KugouQrLogin, WechatPoll, WechatQrSession};
pub use register::{register_device, RegisterReport};
pub use salt_sync::{
    auto_sync_kugou_salts, salt_status, sync_kugou_salts, Need, SaltBundle, SaltStatus, SyncReport,
    DEFAULT_SOURCE_URL,
};
pub use user::{KugouUser, UserProfile};
/// 酷狗平台实现。
pub struct KugouLivePlatform {
    config: LiveConfig,
    client: KugouClient,
    public_client: PublicClient,
}

impl KugouLivePlatform {
    pub fn new(config: LiveConfig) -> Result<Self, PlatformError> {
        let client = KugouClient::new(&config)?;
        let public_client = PublicClient::new(&config)?;
        Ok(Self {
            config,
            client,
            public_client,
        })
    }

    pub fn from_env() -> Result<Self, PlatformError> {
        let config = LiveConfig::from_env().map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("酷狗 live 配置无效: {error}"),
        })?;
        Self::new(config)
    }

    /// 当前账号概览。会员状态会尽量在线刷新；失败时保留本地会话状态。
    pub async fn account(&self) -> Result<Account, PlatformError> {
        user::account(&self.client, &self.config).await
    }

    fn require_playlist_gateway(&self) -> Result<(), PlatformError> {
        if self.config.sign_salt.trim().is_empty() {
            return Err(PlatformError::config(
                ID,
                "酷狗歌单需要社区网关签名材料；请先运行 music kugou-salt sync",
            ));
        }
        Ok(())
    }

    /// 详情、评论、推荐等社区路由需要签名材料；缺失时明确报配置错误。
    fn require_gateway(&self, feature: &str) -> Result<(), PlatformError> {
        if self.config.sign_salt.trim().is_empty() {
            return Err(PlatformError::config(
                ID,
                format!("酷狗{feature}需要社区网关签名材料；请先运行 music kugou-salt sync"),
            ));
        }
        Ok(())
    }

    /// 默认搜索词（未在统一 trait 暴露，供搜索框占位文案使用）。
    pub async fn default_search_keyword(&self) -> Result<Option<String>, PlatformError> {
        self.require_gateway("默认搜索词")?;
        suggest::default_keyword(&self.client, &self.config).await
    }

    /// 场景音乐曲目。
    pub async fn scene_tracks(
        &self,
        scene_id: &str,
        module_id: Option<&str>,
        tag: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError> {
        self.require_gateway("场景音乐")?;
        recommend::scene_tracks(&self.client, &self.config, scene_id, module_id, tag, limit).await
    }

    /// 长音频（有声书/播客）专辑列表。
    pub async fn long_audio_playlists(&self, limit: usize) -> Result<Vec<Playlist>, PlatformError> {
        radio::long_audio_playlists(&self.client, limit).await
    }

    /// 账号资料、听歌历史、云盘、关注歌手与粉丝。
    pub async fn user_profile(&self) -> Result<user::UserProfile, PlatformError> {
        user::fetch_profile(&self.client, &self.config).await
    }

    pub async fn listening_history(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        user::history(&self.client, &self.config, limit).await
    }

    pub async fn cloud_tracks(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        user::cloud_tracks(&self.client, &self.config, limit).await
    }

    pub async fn followed_artists(
        &self,
        page: usize,
    ) -> Result<(Vec<music_core::ArtistItem>, bool), PlatformError> {
        user::fetch_followed_artists(&self.client, &self.config, page).await
    }

    pub async fn followers(&self, limit: usize) -> Result<Vec<user::KugouUser>, PlatformError> {
        user::fans(&self.client, &self.config, limit).await
    }

    async fn privilege(&self, track: &Track) -> Result<Vec<PrivilegeData>, PlatformError> {
        if track.source_id.trim().is_empty() {
            return Err(PlatformError::bad_response(ID, "酷狗曲目缺少 hash"));
        }
        let body = load::privilege_body(track, &self.config);
        let envelope = self
            .client
            .post(
                load::ENDPOINT_PRIVILEGE,
                BTreeMap::new(),
                &body,
                Some(load::ROUTER_PRIVILEGE),
            )
            .await?;
        tracing::debug!(
            status = ?envelope.status,
            error_code = ?envelope.error_code,
            records = envelope.data.as_array().map(Vec::len),
            first = ?envelope
                .data
                .as_array()
                .and_then(|items| items.first())
                .map(describe_privilege),
            "酷狗权益响应"
        );
        decode_list(&envelope.data)
    }

    async fn fetch_url(
        &self,
        track: &Track,
        quality: Quality,
        free_part: bool,
    ) -> Result<UrlData, PlatformError> {
        if track.source_id.trim().is_empty() {
            return Err(PlatformError::bad_response(ID, "酷狗曲目缺少 hash"));
        }
        let params = load::url_params(track, quality, &self.config, free_part);
        let envelope = self
            .client
            .get(load::ENDPOINT_URL, params, Some(load::ROUTER_URL))
            .await
            .map_err(url_error)?;
        tracing::debug!(
            status = ?envelope.status,
            error_code = ?envelope.error_code,
            message = envelope.message().unwrap_or(""),
            data_kind = value_kind(&envelope.data),
            data_keys = ?envelope.data.as_object().map(|map| map.keys().cloned().collect::<Vec<_>>()),
            "酷狗取流响应"
        );
        let data = decode_first::<UrlData>(&envelope.data).map_err(|_| {
            PlatformError::unavailable(
                ID,
                "取流接口未返回 data；可能是版权/会员限制，或 SSA 设备验证未通过",
            )
        })?;
        if map::first_url(&data).is_none() {
            return Err(PlatformError::unavailable(
                ID,
                "取流接口未返回播放地址（版权、账号权限或试听次数限制）",
            ));
        }
        Ok(data)
    }

    async fn search_data(&self, query: &SearchQuery) -> Result<Value, PlatformError> {
        let endpoint =
            search::endpoint(query.category).ok_or(PlatformError::UnsupportedCategory {
                platform: ID,
                category: query.category,
            })?;
        let params = search::params(query.category, query, &self.config);
        let envelope = self
            .client
            .get(endpoint, params, Some(search::ROUTER_HEADER))
            .await?;
        Ok(envelope.data)
    }

    async fn search_page<T: DeserializeOwned>(
        &self,
        query: &SearchQuery,
    ) -> Result<Vec<T>, PlatformError> {
        let data = self.search_data(query).await?;
        decode_page(&data)
    }

    async fn search_signed(&self, query: &SearchQuery) -> Result<Vec<SearchHit>, PlatformError> {
        match query.category {
            music_core::SearchCategory::Song => Ok(self
                .search_page::<SongRecord>(query)
                .await?
                .into_iter()
                .map(map::track_from_song)
                .filter(|track| !track.source_id.is_empty())
                .map(SearchHit::Track)
                .collect()),
            music_core::SearchCategory::Album => Ok(self
                .search_page::<AlbumRecord>(query)
                .await?
                .into_iter()
                .map(map::album_from_record)
                .filter(|album| !album.album_id.is_empty())
                .map(SearchHit::Album)
                .collect()),
            music_core::SearchCategory::Artist => {
                let data = self.search_data(query).await?;
                Ok(decode_artist_page(&data)?
                    .into_iter()
                    .map(map::artist_from_record)
                    .filter(|artist| !artist.artist_id.is_empty())
                    .map(SearchHit::Artist)
                    .collect())
            }
            music_core::SearchCategory::Playlist => Ok(self
                .search_page::<PlaylistRecord>(query)
                .await?
                .into_iter()
                .map(map::playlist_from_record)
                .filter(|playlist| !playlist.playlist_id.is_empty())
                .map(SearchHit::Playlist)
                .collect()),
            music_core::SearchCategory::Mv => Ok(self
                .search_page::<MvRecord>(query)
                .await?
                .into_iter()
                .map(map::mv_from_record)
                .filter(|mv| !mv.mv_id.is_empty())
                .map(SearchHit::Mv)
                .collect()),
            music_core::SearchCategory::Lyric => Ok(self
                .search_page::<LyricRecord>(query)
                .await?
                .into_iter()
                .map(map::lyric_from_record)
                .filter(|hit| !hit.song_id.is_empty())
                .map(SearchHit::Lyric)
                .collect()),
        }
    }

    async fn probe_signed(&self, track: &Track) -> Result<Availability, PlatformError> {
        let privileges = self.privilege(track).await?;
        match map::availability_from_privileges(&privileges, self.config.edition) {
            Availability::NeedsAccount { hint } => {
                // 权益字段只说明资源需要会员/付费，不能区分当前账号是否已有权限。
                // 先用完整取流确认 VIP 是否生效，再退回试听片段；SSA/风控错误原样上抛。
                match self.fetch_url(track, Quality::Low128, false).await {
                    Ok(data) => Ok(map::availability_from_url(&data, track.duration_secs)),
                    Err(PlatformError::Unavailable { .. }) => {
                        match self.fetch_url(track, Quality::Low128, true).await {
                            Ok(data) => {
                                let detected =
                                    map::availability_from_url(&data, track.duration_secs);
                                if matches!(detected, Availability::Unavailable { .. }) {
                                    Ok(Availability::NeedsAccount { hint })
                                } else {
                                    Ok(detected)
                                }
                            }
                            Err(PlatformError::Unavailable { .. }) => {
                                Ok(Availability::NeedsAccount { hint })
                            }
                            Err(error) => Err(error),
                        }
                    }
                    Err(error) => Err(error),
                }
            }
            other => Ok(other),
        }
    }

    async fn play_url_signed(
        &self,
        track: &Track,
        quality: Quality,
    ) -> Result<PlayUrl, PlatformError> {
        let data = match self.fetch_url(track, quality, false).await {
            Ok(data) => data,
            Err(PlatformError::Unavailable { .. }) => self.fetch_url(track, quality, true).await?,
            Err(error) => return Err(error),
        };
        let url = map::first_url(&data)
            .ok_or_else(|| PlatformError::unavailable(ID, "取流接口未返回播放地址"))?;
        let expires_in = map::url_expires_in(&url);
        let actual_quality = map::actual_quality(&data).unwrap_or(quality);

        Ok(PlayUrl {
            url,
            quality: actual_quality,
            expires_in,
            referer: Some("https://www.kugou.com/".into()),
            user_agent: Some(self.config.user_agent.clone()),
        })
    }
}

#[async_trait]
impl Platform for KugouLivePlatform {
    fn id(&self) -> PlatformId {
        ID
    }

    fn category_support(&self) -> Vec<PlatformCategorySupport> {
        crate::kugou::search::CATEGORIES
            .iter()
            .map(|(category, param, note)| PlatformCategorySupport::new(*category, param, note))
            .collect()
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
            liked_songs: false,
            liked_write: false,
            listening_history: true,
            cloud_tracks: true,
            followed_artists: true,
        }
    }

    fn login_methods(&self) -> Vec<LoginMethod> {
        crate::kugou::auth::login_methods()
    }

    async fn status(&self) -> Result<PlatformStatus, PlatformError> {
        if self.config.token.is_none() {
            return Ok(PlatformStatus::LoggedOut);
        }

        let account = self
            .config
            .nickname
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .map(str::to_string)
            .or_else(|| self.config.userid.clone())
            .unwrap_or_else(|| "酷狗用户".into());
        let vip = self.config.vip_token.is_some()
            || self
                .config
                .vip_type
                .as_deref()
                .and_then(|value| value.trim().parse::<i64>().ok())
                .is_some_and(|value| value > 0);

        Ok(PlatformStatus::LoggedIn { account, vip })
    }

    async fn account(&self) -> Result<Account, PlatformError> {
        KugouLivePlatform::account(self).await
    }

    async fn search(&self, query: &SearchQuery) -> Result<Vec<SearchHit>, PlatformError> {
        if query.keyword.trim().is_empty() {
            return Err(suggest::empty_keyword_error());
        }
        if query.limit == 0 {
            return Ok(Vec::new());
        }
        let hits = if self.config.signed_gateway_ready() {
            match self.search_signed(query).await {
                Ok(hits) => hits,
                Err(error) => {
                    tracing::debug!(
                        error = %error,
                        "酷狗签名网关搜索失败，回退公开接口"
                    );
                    self.public_client.search(query).await?
                }
            }
        } else {
            self.public_client.search(query).await?
        };
        Ok(hits.into_iter().take(query.limit).collect())
    }

    async fn probe(&self, track: &Track) -> Result<Availability, PlatformError> {
        if track.source != ID {
            return Err(PlatformError::bad_response(ID, "传入曲目不属于酷狗"));
        }

        if !self.config.signed_gateway_ready() {
            return self.public_client.probe(track).await;
        }

        match self.probe_signed(track).await {
            Ok(result @ Availability::Unavailable { .. }) => {
                match self.public_client.probe(track).await {
                    Ok(availability) => Ok(availability),
                    Err(error) => {
                        tracing::debug!(
                            error = %error,
                            "酷狗公开接口探测失败，保留签名网关结果"
                        );
                        Ok(result)
                    }
                }
            }
            Ok(availability) => Ok(availability),
            Err(error) => {
                tracing::debug!(error = %error, "酷狗签名网关探测失败，回退公开接口");
                self.public_client.probe(track).await
            }
        }
    }

    async fn play_url(&self, track: &Track, quality: Quality) -> Result<PlayUrl, PlatformError> {
        if track.source != ID {
            return Err(PlatformError::bad_response(ID, "传入曲目不属于酷狗"));
        }

        if !self.config.signed_gateway_ready() {
            return self.public_client.play_url(track, quality).await;
        }

        match self.play_url_signed(track, quality).await {
            Ok(play) => Ok(play),
            Err(error) => {
                tracing::debug!(error = %error, "酷狗签名网关取流失败，回退公开接口");
                self.public_client.play_url(track, quality).await
            }
        }
    }

    async fn lyric(&self, track: &Track) -> Result<Lyric, PlatformError> {
        lyric::fetch(&self.public_client, track).await
    }

    async fn search_playlists(
        &self,
        keyword: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let query = SearchQuery::new(
            keyword,
            music_core::SearchCategory::Playlist,
            limit.saturating_add(offset),
        );
        let hits = self.search(&query).await?;
        Ok(hits
            .into_iter()
            .filter_map(|hit| match hit {
                SearchHit::Playlist(playlist) => Some(playlist),
                _ => None,
            })
            .skip(offset)
            .take(limit)
            .collect())
    }

    async fn playlist_detail(&self, playlist_id: &str) -> Result<PlaylistDetail, PlatformError> {
        if rank::is_rank_id(playlist_id) {
            self.require_gateway("榜单详情")?;
            return rank::detail(&self.client, &self.config, playlist_id).await;
        }
        self.require_playlist_gateway()?;
        match playlist::detail(&self.client, &self.config, playlist_id).await {
            Ok(detail) => Ok(detail),
            Err(error) if self.config.token.is_some() => {
                match playlist::my_detail(&self.client, &self.config, playlist_id).await {
                    Ok(Some(detail)) => Ok(detail),
                    Ok(None) | Err(_) => Err(error),
                }
            }
            Err(error) => Err(error),
        }
    }

    async fn playlist_tracks(
        &self,
        playlist_id: &str,
        offset: usize,
        limit: Option<usize>,
    ) -> Result<Vec<Track>, PlatformError> {
        if rank::is_rank_id(playlist_id) {
            self.require_gateway("榜单曲目")?;
            return rank::playlist_tracks(&self.client, &self.config, playlist_id, offset, limit)
                .await;
        }
        self.require_playlist_gateway()?;
        playlist::tracks(&self.client, &self.config, playlist_id, offset, limit).await
    }

    async fn my_playlists(
        &self,
        limit: Option<usize>,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        self.require_playlist_gateway()?;
        playlist::my_playlists(&self.client, &self.config, limit, offset).await
    }

    async fn song_detail(&self, track: &Track) -> Result<Track, PlatformError> {
        if track.source != ID {
            return Err(PlatformError::bad_response(ID, "传入曲目不属于酷狗"));
        }
        self.require_gateway("歌曲详情")?;
        Ok(detail::song(&self.client, &self.config, track).await?.track)
    }

    async fn album_detail(&self, album_id: &str) -> Result<AlbumDetail, PlatformError> {
        self.require_gateway("专辑详情")?;
        detail::album(&self.client, &self.config, album_id).await
    }

    async fn artist_detail(&self, artist_id: &str) -> Result<ArtistDetail, PlatformError> {
        self.require_gateway("歌手详情")?;
        detail::artist(&self.client, &self.config, artist_id).await
    }

    async fn mv_detail(&self, mv_id: &str) -> Result<MvDetail, PlatformError> {
        self.require_gateway("MV 详情")?;
        mv::detail(&self.client, &self.config, mv_id).await
    }

    async fn mv_play_url(&self, mv_id: &str, br: u32) -> Result<MvPlayUrl, PlatformError> {
        self.require_gateway("MV 播放")?;
        mv::play_url(&self.client, &self.config, mv_id, br).await
    }

    async fn comments(
        &self,
        track: &Track,
        sort: CommentSort,
        limit: usize,
    ) -> Result<Vec<Comment>, PlatformError> {
        if track.source != ID {
            return Err(PlatformError::bad_response(ID, "传入曲目不属于酷狗"));
        }
        self.require_gateway("歌曲评论")?;
        comment::fetch(&self.client, &self.config, track, sort, limit).await
    }

    async fn similar_songs(
        &self,
        track: &Track,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError> {
        if track.source != ID {
            return Err(PlatformError::bad_response(ID, "传入曲目不属于酷狗"));
        }
        self.require_gateway("相似歌曲")?;
        similar::fetch(&self.client, &self.config, track, limit).await
    }

    async fn playlist_square(
        &self,
        cat: &str,
        order: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        self.require_gateway("歌单广场")?;
        playlist::square(&self.client, &self.config, cat, order, limit, offset).await
    }

    async fn toplist(&self) -> Result<Vec<Playlist>, PlatformError> {
        self.require_gateway("官方榜单")?;
        rank::playlists(&self.client, 30).await
    }

    async fn daily_recommendations(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        self.require_gateway("每日推荐")?;
        recommend::daily(&self.client, &self.config, limit).await
    }

    async fn personal_fm(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        self.require_gateway("私人 FM")?;
        recommend::personal_fm(&self.client, &self.config, limit).await
    }

    async fn listening_history(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        KugouLivePlatform::listening_history(self, limit).await
    }

    async fn cloud_tracks(&self, limit: usize) -> Result<Vec<Track>, PlatformError> {
        KugouLivePlatform::cloud_tracks(self, limit).await
    }

    async fn followed_artists(
        &self,
        page: usize,
    ) -> Result<(Vec<music_core::ArtistItem>, bool), PlatformError> {
        KugouLivePlatform::followed_artists(self, page).await
    }

    async fn recommended_playlists(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Playlist>, PlatformError> {
        self.require_gateway("推荐歌单")?;
        recommend::recommended_playlists(&self.client, &self.config, limit, offset).await
    }

    async fn radios(&self, limit: usize) -> Result<Vec<Radio>, PlatformError> {
        self.require_gateway("电台列表")?;
        radio::radios(&self.client, &self.config, limit).await
    }

    async fn radio_tracks(
        &self,
        radio_id: &str,
        limit: usize,
    ) -> Result<Vec<Track>, PlatformError> {
        self.require_gateway("电台曲目")?;
        radio::tracks(&self.client, &self.config, radio_id, limit).await
    }

    async fn search_suggestions(
        &self,
        keyword: &str,
        limit: usize,
    ) -> Result<Vec<String>, PlatformError> {
        self.require_gateway("搜索建议")?;
        suggest::suggestions(&self.client, keyword, limit).await
    }

    async fn hot_searches(&self, limit: usize) -> Result<Vec<String>, PlatformError> {
        self.require_gateway("热搜")?;
        suggest::hot_searches(&self.client, limit).await
    }

    async fn create_playlist(&self, name: &str, private: bool) -> Result<Playlist, PlatformError> {
        self.require_playlist_gateway()?;
        playlist_write::create(&self.client, &self.config, name, private).await
    }

    async fn rename_playlist(&self, playlist_id: &str, name: &str) -> Result<(), PlatformError> {
        self.require_playlist_gateway()?;
        playlist_write::rename(&self.client, &self.config, playlist_id, name).await
    }

    async fn set_playlist_desc(&self, playlist_id: &str, desc: &str) -> Result<(), PlatformError> {
        self.require_playlist_gateway()?;
        playlist_write::set_desc(&self.client, &self.config, playlist_id, desc).await
    }

    async fn set_playlist_tags(
        &self,
        playlist_id: &str,
        tags: &[String],
    ) -> Result<(), PlatformError> {
        self.require_playlist_gateway()?;
        playlist_write::set_tags(&self.client, &self.config, playlist_id, tags).await
    }

    async fn add_playlist_tracks(
        &self,
        playlist_id: &str,
        track_ids: &[String],
    ) -> Result<(), PlatformError> {
        self.require_playlist_gateway()?;
        playlist_write::add_tracks(&self.client, &self.config, playlist_id, track_ids).await
    }

    async fn del_playlist_tracks(
        &self,
        playlist_id: &str,
        track_ids: &[String],
    ) -> Result<(), PlatformError> {
        self.require_playlist_gateway()?;
        playlist_write::del_tracks(&self.client, &self.config, playlist_id, track_ids).await
    }

    async fn remove_playlist(&self, playlist_id: &str) -> Result<(), PlatformError> {
        self.require_playlist_gateway()?;
        playlist_write::delete(&self.client, &self.config, playlist_id, 0).await
    }

    async fn set_playlist_subscribed(
        &self,
        playlist_id: &str,
        subscribed: bool,
    ) -> Result<(), PlatformError> {
        self.require_playlist_gateway()?;
        if subscribed {
            playlist_write::subscribe(&self.client, &self.config, playlist_id).await
        } else {
            playlist_write::delete(&self.client, &self.config, playlist_id, 1).await
        }
    }
}

fn decode_page<T: DeserializeOwned>(value: &Value) -> Result<Vec<T>, PlatformError> {
    if let Value::Array(items) = value {
        return serde_json::from_value(Value::Array(items.clone())).map_err(|error| {
            PlatformError::bad_response(ID, format!("搜索结果解析失败: {error}"))
        });
    }
    let page: RawPage = serde_json::from_value(value.clone())
        .map_err(|error| PlatformError::bad_response(ID, format!("搜索响应结构异常: {error}")))?;
    if let Some(items) = page.array() {
        return serde_json::from_value(Value::Array(items.clone())).map_err(|error| {
            PlatformError::bad_response(ID, format!("搜索结果解析失败: {error}"))
        });
    }
    Ok(Vec::new())
}

/// 歌手搜索的响应有两种形态：`data.lists[]` 直接是歌手，
/// 或 `data.info[].singer[]` 分组。两种都兼容。
fn decode_artist_page(value: &Value) -> Result<Vec<ArtistRecord>, PlatformError> {
    let records = decode_page::<ArtistRecord>(value)?;
    if records
        .iter()
        .any(|record| record.author_id.is_some() || record.author_name.is_some())
    {
        return Ok(records);
    }

    if let Some(Value::Array(groups)) = value.get("info") {
        let mut items = Vec::new();
        for group in groups {
            if let Some(Value::Array(singers)) = group.get("singer") {
                items.extend(singers.iter().cloned());
            }
        }
        if !items.is_empty() {
            return serde_json::from_value(Value::Array(items)).map_err(|error| {
                PlatformError::bad_response(ID, format!("歌手搜索结果解析失败: {error}"))
            });
        }
    }

    Ok(records)
}

fn decode_list<T: DeserializeOwned>(value: &Value) -> Result<Vec<T>, PlatformError> {
    match value {
        Value::Array(_) => serde_json::from_value(value.clone())
            .map_err(|error| PlatformError::bad_response(ID, format!("响应列表解析失败: {error}"))),
        Value::Object(_) => serde_json::from_value(value.clone())
            .map(|item| vec![item])
            .map_err(|error| PlatformError::bad_response(ID, format!("响应对象解析失败: {error}"))),
        Value::Null => Ok(Vec::new()),
        _ => Err(PlatformError::bad_response(ID, "响应 data 不是数组或对象")),
    }
}

fn decode_first<T: DeserializeOwned>(value: &Value) -> Result<T, PlatformError> {
    match value {
        Value::Object(_) => serde_json::from_value(value.clone())
            .map_err(|error| PlatformError::bad_response(ID, format!("响应对象解析失败: {error}"))),
        Value::Array(items) => items
            .first()
            .ok_or_else(|| PlatformError::bad_response(ID, "响应 data 为空数组"))
            .and_then(|item| {
                serde_json::from_value(item.clone()).map_err(|error| {
                    PlatformError::bad_response(ID, format!("响应对象解析失败: {error}"))
                })
            }),
        _ => Err(PlatformError::bad_response(ID, "响应 data 不是对象或数组")),
    }
}

fn value_kind(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(_) => "bool".into(),
        Value::Number(_) => "number".into(),
        Value::String(text) => format!("string(len={})", text.len()),
        Value::Array(items) => format!("array(len={})", items.len()),
        Value::Object(map) => format!("object(keys={})", map.len()),
    }
}

fn describe_privilege(value: &Value) -> String {
    let status = value.get("status").and_then(client::value_i64);
    let privilege = value.get("privilege").and_then(client::value_i64);
    let goods = value
        .get("relate_goods")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|good| {
                    format!(
                        "{}:status={} privilege={} pay_type={} fail={}",
                        good.get("quality").and_then(Value::as_str).unwrap_or("-"),
                        good.get("status").and_then(client::value_i64).unwrap_or(0),
                        good.get("privilege")
                            .and_then(client::value_i64)
                            .unwrap_or(1),
                        good.get("pay_type")
                            .and_then(client::value_i64)
                            .unwrap_or(0),
                        good.get("fail_process")
                            .and_then(client::value_i64)
                            .unwrap_or(0),
                    )
                })
                .collect::<Vec<_>>()
        });
    format!("status={status:?} privilege={privilege:?} goods={goods:?}")
}

/// 取流接口的 `status=0` 等业务失败统一按「不可播」处理，
/// 但保留风控、登录失效等更强语义。
fn url_error(error: PlatformError) -> PlatformError {
    match error {
        PlatformError::BadResponse { message, .. } => PlatformError::unavailable(ID, message),
        other => other,
    }
}
