//! 酷狗相似歌曲。
//!
//! 端点使用 `album_audio_id` 做种子，签名范围只包含该端点自己的参数，
//! 因此走 `get_exact_at`，不注入公共 query。

use super::client::KugouClient;
use super::config::LiveConfig;
use super::detail;
use super::extract;
use super::sign::signature_for;
use music_core::{PlatformError, Track};
use serde_json::Value;
use std::collections::BTreeMap;

pub const ENDPOINT: &str = "/v3/album_audio/related";

pub async fn fetch(
    client: &KugouClient,
    config: &LiveConfig,
    track: &Track,
    limit: usize,
) -> Result<Vec<Track>, PlatformError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let meta = detail::song(client, config, track).await?;
    let album_audio_id = detail::mixsongid(client, config, &meta).await?;

    let mut params = BTreeMap::from([
        ("album_audio_id".to_string(), album_audio_id),
        ("appid".to_string(), "1005".to_string()),
        ("area_code".to_string(), "1".to_string()),
        ("clientver".to_string(), "12329".to_string()),
        ("page".to_string(), "1".to_string()),
        (
            "pagesize".to_string(),
            limit.saturating_add(1).min(100).to_string(),
        ),
        ("show_input".to_string(), "1".to_string()),
        ("show_type".to_string(), "0".to_string()),
        ("sort".to_string(), "1".to_string()),
        ("type".to_string(), "0".to_string()),
        ("version".to_string(), "1".to_string()),
    ]);
    let signature = signature_for(&params, "", &config.sign_salt);
    params.insert("signature".to_string(), signature);

    let envelope = client
        .get_exact_at(&config.similar_base_url, ENDPOINT, params, None)
        .await?;
    let source_id = track.source_id.trim().to_ascii_lowercase();
    let mut seen = std::collections::BTreeSet::new();
    Ok(extract::objects(&envelope.data)
        .into_iter()
        .filter_map(|value| extract::song_track(&Value::Object(value.clone())))
        .filter(|item| item.source_id != source_id)
        .filter(|item| seen.insert(item.source_id.clone()))
        .take(limit)
        .collect())
}
