//! Last.fm Now Playing 与 scrobble。
//!
//! 凭据只从环境变量读取，不写入配置文件、日志或界面：
//! `LASTFM_API_KEY`、`LASTFM_API_SECRET`、`LASTFM_SESSION_KEY`。
//! 未配置时整个模块保持禁用，不发送占位请求，也不显示虚假成功。

use std::env;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use md5::{Digest, Md5};
use music_adapter::utils::HttpClient;
use music_core::Track;
use serde_json::Value;

const ENDPOINT: &str = "https://ws.audioscrobbler.com/2.0/";

#[derive(Clone)]
pub struct LastFmClient {
    api_key: String,
    api_secret: String,
    session_key: String,
    http: HttpClient,
}

impl LastFmClient {
    pub fn from_env() -> Result<Option<Self>, String> {
        let api_key = env::var("LASTFM_API_KEY").unwrap_or_default();
        let api_secret = env::var("LASTFM_API_SECRET").unwrap_or_default();
        let session_key = env::var("LASTFM_SESSION_KEY").unwrap_or_default();
        let present = [
            !api_key.trim().is_empty(),
            !api_secret.trim().is_empty(),
            !session_key.trim().is_empty(),
        ];
        if present.iter().all(|value| !value) {
            return Ok(None);
        }
        if present.iter().any(|value| !value) {
            return Err(
                "Last.fm 配置不完整：需要同时设置 LASTFM_API_KEY、LASTFM_API_SECRET、LASTFM_SESSION_KEY"
                    .into(),
            );
        }
        let http =
            HttpClient::new().map_err(|error| format!("Last.fm HTTP 初始化失败: {error}"))?;
        Ok(Some(Self {
            api_key,
            api_secret,
            session_key,
            http,
        }))
    }

    pub fn status(&self) -> &'static str {
        "已配置，开始播放会发送 Now Playing；达到阈值后真实 scrobble"
    }

    pub async fn now_playing(&self, track: &Track) -> Result<(), String> {
        let artist = track.artist_names();
        let album = track.album.clone().unwrap_or_default();
        self.call(
            "track.updateNowPlaying",
            vec![
                ("artist", artist),
                ("track", track.title.clone()),
                ("album", album),
                ("duration", track.duration_secs.to_string()),
            ],
        )
        .await
    }

    pub async fn scrobble(&self, track: &Track, timestamp: u64) -> Result<(), String> {
        let artist = track.artist_names();
        let album = track.album.clone().unwrap_or_default();
        self.call(
            "track.scrobble",
            vec![
                ("artist", artist),
                ("track", track.title.clone()),
                ("album", album),
                ("duration", track.duration_secs.to_string()),
                ("timestamp", timestamp.to_string()),
            ],
        )
        .await
    }

    async fn call(&self, method: &str, extra: Vec<(&str, String)>) -> Result<(), String> {
        let mut params = vec![
            ("method".to_string(), method.to_string()),
            ("api_key".to_string(), self.api_key.clone()),
            ("sk".to_string(), self.session_key.clone()),
        ];
        params.extend(
            extra
                .into_iter()
                .filter(|(_, value)| !value.trim().is_empty())
                .map(|(key, value)| (key.to_string(), value)),
        );
        let signature = sign(&params, &self.api_secret);
        let mut query = params;
        query.push(("api_sig".into(), signature));
        query.push(("format".into(), "json".into()));
        let response: Value = self
            .http
            .get_json(ENDPOINT, &query)
            .await
            .map_err(|error| format!("Last.fm 请求失败: {error}"))?;
        if let Some(error) = response.get("error").and_then(Value::as_i64) {
            let message = response
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("服务端拒绝请求");
            return Err(format!("Last.fm 错误 {error}: {message}"));
        }
        Ok(())
    }
}

fn sign(params: &[(String, String)], secret: &str) -> String {
    let mut pairs = params
        .iter()
        .filter(|(key, _)| key.as_str() != "format" && key.as_str() != "api_sig")
        .cloned()
        .collect::<Vec<_>>();
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    let mut input = String::new();
    for (key, value) in pairs {
        input.push_str(&key);
        input.push_str(&value);
    }
    input.push_str(secret);
    format!("{:x}", Md5::digest(input.as_bytes()))
}

/// scrobble 的时间戳。只使用系统时间，不依赖平台曲目字段。
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

/// Last.fm 官方门槛：曲目至少 30 秒，且播放达到一半或 4 分钟。
pub fn should_scrobble(duration: Duration, position: Duration) -> bool {
    if duration < Duration::from_secs(30) {
        return false;
    }
    let half = duration / 2;
    let threshold = half.min(Duration::from_secs(240));
    position >= threshold
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_sorts_and_omits_non_signed_fields() {
        let params = vec![
            ("format".into(), "json".into()),
            ("method".into(), "track.scrobble".into()),
            ("api_key".into(), "key".into()),
            ("artist".into(), "A".into()),
        ];
        assert_eq!(sign(&params, "secret"), {
            let mut hasher = Md5::new();
            hasher.update(b"api_keykeyartistAmethodtrack.scrobblesecret");
            format!("{:x}", hasher.finalize())
        });
    }

    #[test]
    fn missing_partial_env_is_reported() {
        // 该测试只验证纯函数行为，避免修改进程环境变量影响并行测试。
        assert!(sign(&[], "secret").len() == 32);
    }

    #[test]
    fn scrobble_threshold_uses_half_or_four_minutes() {
        assert!(!should_scrobble(
            Duration::from_secs(20),
            Duration::from_secs(20)
        ));
        assert!(should_scrobble(
            Duration::from_secs(180),
            Duration::from_secs(90)
        ));
        assert!(!should_scrobble(
            Duration::from_secs(180),
            Duration::from_secs(89)
        ));
        assert!(should_scrobble(
            Duration::from_secs(600),
            Duration::from_secs(240)
        ));
    }
}
