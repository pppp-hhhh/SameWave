//! 酷狗公开移动端接口。
//!
//! 这是默认通道：匿名搜索、歌曲信息、免费曲取流，不需要设备签名材料，
//! 也不发送任何账号 Cookie。付费/会员曲只返回明确的不可播结果，不尝试绕过。
//!
//! 移动端接口偶发 502/503/504，因此对临时错误做有限重试；不会重试 4xx
//! 业务错误，也不会退回社区逆向路由。

use super::client::value_i64;
use super::config::LiveConfig;
use super::dto::{AlbumRecord, MvRecord, PlaylistRecord, SongRecord, UrlData};
use super::{decode_artist_page, decode_page, map, ID};
use crate::kugou::search::{build_params, endpoint_for};
use music_core::{
    Availability, PlatformError, PlayUrl, Quality, SearchCategory, SearchHit, SearchQuery, Track,
};
use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;

const RETRIES: usize = 3;
const RETRY_DELAY: Duration = Duration::from_millis(180);

/// 公开接口客户端。
#[derive(Clone)]
pub struct PublicClient {
    http: reqwest::Client,
    config: LiveConfig,
}

impl PublicClient {
    pub fn new(config: &LiveConfig) -> Result<Self, PlatformError> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| PlatformError::network(ID, "酷狗公开接口 HTTP 客户端初始化失败"))?;
        Ok(Self {
            http,
            config: config.clone(),
        })
    }

    pub(super) fn config(&self) -> &LiveConfig {
        &self.config
    }

    /// 读取 JSON。`base` 由测试注入 wiremock 地址，生产为酷狗公开域名。
    pub(super) async fn get_json(
        &self,
        base: &str,
        path: &str,
        params: &[(String, String)],
    ) -> Result<Value, PlatformError> {
        let url = format!("{}{}", base.trim_end_matches('/'), path);
        let mut last_error = None;

        for attempt in 0..RETRIES {
            let response = self
                .http
                .get(&url)
                .query(params)
                .header(reqwest::header::USER_AGENT, &self.config.user_agent)
                .header(reqwest::header::REFERER, "https://www.kugou.com/")
                .header(reqwest::header::ACCEPT, "application/json, text/plain, */*")
                .send()
                .await;

            match response {
                Ok(response) if response.status().is_success() => {
                    let body = response
                        .text()
                        .await
                        .map_err(|_| PlatformError::network(ID, "酷狗公开接口响应体读取失败"))?;
                    return serde_json::from_str(&body).map_err(|_| {
                        PlatformError::bad_response(ID, "酷狗公开接口响应不是合法 JSON")
                    });
                }
                Ok(response) => {
                    let status = response.status().as_u16();
                    let transient = matches!(status, 500 | 502 | 503 | 504);
                    if transient && attempt + 1 < RETRIES {
                        tokio::time::sleep(RETRY_DELAY * (attempt as u32 + 1)).await;
                        continue;
                    }
                    return Err(map_http_status(status));
                }
                Err(error) => {
                    let transient = error.is_timeout() || error.is_connect();
                    last_error = Some(if error.is_timeout() {
                        "请求超时"
                    } else if error.is_connect() {
                        "连接失败"
                    } else {
                        "请求失败"
                    });
                    if transient && attempt + 1 < RETRIES {
                        tokio::time::sleep(RETRY_DELAY * (attempt as u32 + 1)).await;
                        continue;
                    }
                    break;
                }
            }
        }

        Err(PlatformError::network(
            ID,
            last_error.unwrap_or("酷狗公开接口请求失败"),
        ))
    }

    pub async fn search(&self, query: &SearchQuery) -> Result<Vec<SearchHit>, PlatformError> {
        if query.category == SearchCategory::Lyric {
            return super::lyric::search(self, query).await;
        }

        let path = endpoint_for(query.category).ok_or(PlatformError::UnsupportedCategory {
            platform: ID,
            category: query.category,
        })?;
        let value = self
            .get_json(&self.config.mobile_base_url, path, &build_params(query))
            .await?;
        let data = MobileEnvelope::from_value(value)?.data;

        match query.category {
            SearchCategory::Song => Ok(decode_page::<SongRecord>(&data)?
                .into_iter()
                .map(map::track_from_song)
                .filter(|track| !track.source_id.is_empty())
                .map(SearchHit::Track)
                .collect()),
            SearchCategory::Album => Ok(decode_page::<AlbumRecord>(&data)?
                .into_iter()
                .map(map::album_from_record)
                .filter(|album| !album.album_id.is_empty())
                .map(SearchHit::Album)
                .collect()),
            SearchCategory::Artist => Ok(decode_artist_page(&data)?
                .into_iter()
                .map(map::artist_from_record)
                .filter(|artist| !artist.artist_id.is_empty())
                .map(SearchHit::Artist)
                .collect()),
            SearchCategory::Playlist => Ok(decode_page::<PlaylistRecord>(&data)?
                .into_iter()
                .map(map::playlist_from_record)
                .filter(|playlist| !playlist.playlist_id.is_empty())
                .map(SearchHit::Playlist)
                .collect()),
            SearchCategory::Mv => Ok(decode_page::<MvRecord>(&data)?
                .into_iter()
                .map(map::mv_from_record)
                .filter(|mv| !mv.mv_id.is_empty())
                .map(SearchHit::Mv)
                .collect()),
            SearchCategory::Lyric => unreachable!("歌词搜索已在上方分流"),
        }
    }

    pub async fn song_info(&self, hash: &str) -> Result<SongInfo, PlatformError> {
        let hash = hash.trim().to_ascii_lowercase();
        if hash.is_empty() {
            return Err(PlatformError::bad_response(ID, "酷狗曲目缺少 hash"));
        }
        let params = vec![
            ("cmd".to_string(), "playInfo".to_string()),
            ("hash".to_string(), hash),
        ];
        let value = self
            .get_json(
                &self.config.songinfo_base_url,
                "/app/i/getSongInfo.php",
                &params,
            )
            .await?;
        serde_json::from_value(value)
            .map_err(|error| PlatformError::bad_response(ID, format!("歌曲信息解析失败: {error}")))
    }

    pub async fn probe(&self, track: &Track) -> Result<Availability, PlatformError> {
        ensure_track(track)?;
        let info = self.song_info(&track.source_id).await?;
        Ok(info.availability(track.duration_secs))
    }

    pub async fn play_url(
        &self,
        track: &Track,
        quality: Quality,
    ) -> Result<PlayUrl, PlatformError> {
        ensure_track(track)?;
        let info = self.song_info(&track.source_id).await?;
        let data = info.url_data();
        let availability = info.availability(track.duration_secs);
        let url = map::first_url(&data).ok_or_else(|| match availability {
            Availability::NeedsAccount { .. } => PlatformError::Unauthorized { platform: ID },
            Availability::Unavailable { reason } => PlatformError::unavailable(ID, reason),
            _ => PlatformError::unavailable(ID, "酷狗公开接口未返回播放地址"),
        })?;

        Ok(PlayUrl {
            expires_in: map::url_expires_in(&url),
            url,
            quality: map::actual_quality(&data).unwrap_or(quality),
            referer: Some("https://www.kugou.com/".into()),
            user_agent: Some(self.config.user_agent.clone()),
        })
    }
}

#[derive(Debug, Deserialize)]
struct MobileEnvelope {
    #[serde(default)]
    status: Value,
    #[serde(default)]
    error_code: Value,
    #[serde(default)]
    errcode: Value,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    errmsg: Option<String>,
    #[serde(default)]
    data: Value,
}

impl MobileEnvelope {
    fn from_value(value: Value) -> Result<Self, PlatformError> {
        let envelope: Self = serde_json::from_value(value).map_err(|error| {
            PlatformError::bad_response(ID, format!("搜索响应结构异常: {error}"))
        })?;
        let code = value_i64(&envelope.error_code)
            .filter(|code| *code != 0)
            .or_else(|| value_i64(&envelope.errcode))
            .unwrap_or(0);
        let status = value_i64(&envelope.status);
        if code != 0 || !matches!(status, None | Some(1)) {
            let message = envelope
                .error
                .as_deref()
                .or(envelope.errmsg.as_deref())
                .unwrap_or("公开搜索接口返回失败");
            return Err(PlatformError::bad_response(
                ID,
                format!(
                    "公开搜索接口 status={} errcode={code}: {message}",
                    status.map_or_else(|| "null".into(), |value| value.to_string())
                ),
            ));
        }
        Ok(envelope)
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SongInfo {
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    url: Option<Value>,
    #[serde(default)]
    backup_url: Option<Value>,
    #[serde(default, alias = "extName")]
    ext: Option<String>,
    #[serde(default, alias = "bitRate")]
    bitrate: Option<Value>,
    #[serde(default, alias = "timeLength")]
    time_length: Option<Value>,
    #[serde(default, alias = "fileSize")]
    file_size: Option<Value>,
    #[serde(default)]
    privilege: Option<Value>,
    #[serde(default)]
    pay_type: Option<Value>,
    #[serde(default)]
    fail_process: Option<Value>,
}

impl SongInfo {
    pub fn url_data(&self) -> UrlData {
        UrlData {
            url: self.url.clone(),
            backup_url: backup_url_value(self.backup_url.as_ref()),
            ext: self.ext.clone(),
            bitrate: self.bitrate.clone(),
            file_size: self.file_size.clone(),
            time_length: self.time_length.clone(),
            free_trail: None,
            is_free_part: None,
            fail_process: self.fail_process.clone(),
        }
    }

    pub fn availability(&self, track_duration_secs: u32) -> Availability {
        let data = self.url_data();
        if map::first_url(&data).is_some() {
            return map::availability_from_url(&data, track_duration_secs);
        }

        if self.needs_account() {
            return Availability::NeedsAccount {
                hint: "酷狗公开接口只提供免费歌曲；该曲需要登录、会员或购买".into(),
            };
        }

        Availability::Unavailable {
            reason: self
                .error
                .as_deref()
                .filter(|message| !message.trim().is_empty())
                .unwrap_or("酷狗公开接口未返回播放地址")
                .to_string(),
        }
    }

    fn needs_account(&self) -> bool {
        self.pay_type
            .as_ref()
            .and_then(value_i64)
            .is_some_and(|value| value > 0)
            || self
                .privilege
                .as_ref()
                .and_then(value_i64)
                .is_some_and(|value| value > 0)
            || self.error.as_deref().is_some_and(|message| {
                let message = message.to_ascii_lowercase();
                message.contains("付费")
                    || message.contains("会员")
                    || message.contains("购买")
                    || message.contains("vip")
            })
    }
}

/// 公开接口的 `backup_url` 可能是数组、字符串，或付费曲的 `{}`。
fn backup_url_value(value: Option<&Value>) -> Option<Value> {
    match value? {
        Value::String(url) => non_empty_url(url).map(|url| Value::Array(vec![Value::String(url)])),
        Value::Array(items) => {
            let urls: Vec<Value> = items
                .iter()
                .filter_map(Value::as_str)
                .filter_map(non_empty_url)
                .map(Value::String)
                .collect();
            (!urls.is_empty()).then_some(Value::Array(urls))
        }
        Value::Object(map) => {
            let urls: Vec<Value> = map
                .values()
                .filter_map(Value::as_str)
                .filter_map(non_empty_url)
                .map(Value::String)
                .collect();
            (!urls.is_empty()).then_some(Value::Array(urls))
        }
        _ => None,
    }
}

fn non_empty_url(url: &str) -> Option<String> {
    let url = url.trim();
    (!url.is_empty()).then(|| url.to_string())
}

fn ensure_track(track: &Track) -> Result<(), PlatformError> {
    if track.source != ID {
        return Err(PlatformError::bad_response(ID, "传入曲目不属于酷狗"));
    }
    if track.source_id.trim().is_empty() {
        return Err(PlatformError::bad_response(ID, "酷狗曲目缺少 hash"));
    }
    Ok(())
}

fn map_http_status(status: u16) -> PlatformError {
    match status {
        401 => PlatformError::Unauthorized { platform: ID },
        403 | 429 => PlatformError::RiskControl {
            platform: ID,
            message: format!("酷狗公开接口拒绝请求或触发限流（HTTP {status}）"),
        },
        404 => PlatformError::unavailable(ID, "酷狗公开接口不存在"),
        _ => PlatformError::network(ID, format!("酷狗公开接口 HTTP {status}")),
    }
}
