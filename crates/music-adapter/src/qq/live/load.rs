//! QQ 社区 Web 取流（vkey）。
//!
//! 流程：
//! 1. 详情拿到 `songmid / media_mid / song_type`；
//! 2. 按音质拼 `filename`，请求 `vkey.GetVkeyServer/CgiGetVkey`；
//! 3. `purl` 为空 = 无权限 / 未登录 / 无版权，不能当成功；
//! 4. 完整 URL = `sip[0] + purl`，播放时带 Referer / UA；
//! 5. 320k 可能静默降级成 128k，按返回文件名前缀如实反映；
//! 6. QQ 不支持的档位返回 `Unavailable`，由换源层自动降级。

use super::client::{comm, QqClient, REFERER};
use super::detail::QqTrackMeta;
use super::dto::VkeyData;
use super::error::map_code;
use crate::qq::ID;
use music_core::{Availability, PlatformError, PlayUrl, Quality};
use serde_json::{json, Value};

pub const MODULE: &str = "vkey.GetVkeyServer";
pub const METHOD: &str = "CgiGetVkey";

pub fn file_type(quality: Quality) -> Option<&'static str> {
    match quality {
        Quality::Low128 => Some("M500"),
        Quality::High320 => Some("M800"),
        Quality::Flac => Some("F000"),
        Quality::Flac24Bit | Quality::HiRes => Some("RS01"),
        Quality::ViperAtmos | Quality::ViperClear | Quality::ViperTape | Quality::Dsd => None,
    }
}

pub fn extension(quality: Quality) -> Option<&'static str> {
    match quality {
        Quality::Low128 | Quality::High320 => Some(".mp3"),
        Quality::Flac | Quality::Flac24Bit | Quality::HiRes => Some(".flac"),
        Quality::ViperAtmos | Quality::ViperClear | Quality::ViperTape | Quality::Dsd => None,
    }
}

/// 拼 vkey 文件名。
///
/// - 有 `media_mid`：`{prefix}{media_mid}{ext}`；
/// - 无 `media_mid`：`{prefix}{songmid}{songmid}{ext}`。
pub fn build_filename(songmid: &str, media_mid: &str, quality: Quality) -> Option<String> {
    let prefix = file_type(quality)?;
    let ext = extension(quality)?;
    let media_mid = media_mid.trim();

    Some(if media_mid.is_empty() {
        format!("{prefix}{songmid}{songmid}{ext}")
    } else {
        format!("{prefix}{media_mid}{ext}")
    })
}

pub fn envelope(
    client: &QqClient,
    meta: &QqTrackMeta,
    quality: Quality,
) -> Result<Value, PlatformError> {
    let auth = &client.config().auth;
    let uin = auth.uin_or_zero();
    let filename =
        build_filename(&meta.track.source_id, &meta.media_mid, quality).ok_or_else(|| {
            PlatformError::unavailable(ID, format!("QQ 音乐不支持音质档位 {quality}"))
        })?;

    let mut param = json!({
        "filename": [filename],
        "guid": auth.guid(),
        "songmid": [meta.track.source_id],
        "songtype": [meta.song_type],
        "uin": uin,
        "loginflag": 1,
        "platform": "20",
    });

    if let Some(authst) = auth.authst() {
        param["authst"] = Value::String(authst.to_string());
    }

    Ok(json!({
        "req_0": {
            "module": MODULE,
            "method": METHOD,
            "param": param
        },
        "loginUin": uin,
        "comm": comm(auth)
    }))
}

pub async fn fetch(
    client: &QqClient,
    meta: &QqTrackMeta,
    quality: Quality,
) -> Result<PlayUrl, PlatformError> {
    let body = envelope(client, meta, quality)?;
    let value = client.post(&body).await?;
    let block = client.pick_block(&value, &["req_0", "req"])?;
    parse(
        block,
        quality,
        client.config().auth.is_logged_in(),
        &client.config().user_agent,
    )
}

pub fn parse(
    block: &Value,
    requested: Quality,
    logged_in: bool,
    user_agent: &str,
) -> Result<PlayUrl, PlatformError> {
    let data_value = block.get("data").cloned().unwrap_or(Value::Null);
    let data: VkeyData =
        serde_json::from_value(data_value).map_err(|error| PlatformError::BadResponse {
            platform: ID,
            message: format!("vkey 响应结构异常: {error}"),
        })?;

    let item = data
        .midurlinfo
        .first()
        .ok_or_else(|| PlatformError::BadResponse {
            platform: ID,
            message: "vkey 响应缺少 midurlinfo".into(),
        })?;

    let purl = item.purl.trim();
    if purl.is_empty() {
        if !logged_in {
            return Err(PlatformError::Unauthorized { platform: ID });
        }
        return Err(PlatformError::unavailable(
            ID,
            "vkey 返回空 purl：无权限 / 需要 VIP / 无版权 / 设备受限",
        ));
    }

    if let Some(code) = item.result.as_ref().and_then(|value| value.as_i64()) {
        if code != 0 {
            return Err(map_code(code, "vkey 单文件失败"));
        }
    }

    let sip = choose_sip(&data.sip).ok_or_else(|| PlatformError::BadResponse {
        platform: ID,
        message: "vkey 响应缺少 sip".into(),
    })?;
    let url = join_url(sip, purl);
    let quality = actual_quality(&item.filename, purl).unwrap_or(requested);
    let expires_in = data
        .expiration
        .as_ref()
        .and_then(|value| value.as_i64())
        .filter(|value| *value > 0)
        .map(|value| value as u64);

    Ok(PlayUrl {
        url,
        quality,
        expires_in,
        referer: Some(REFERER.to_string()),
        user_agent: Some(user_agent.to_string()),
    })
}

/// 探测可播性。`purl` 为空时区分「未登录」和「已登录但无权限」。
pub async fn probe(
    client: &QqClient,
    meta: &QqTrackMeta,
    quality: Quality,
) -> Result<Availability, PlatformError> {
    match fetch(client, meta, quality).await {
        Ok(_) => Ok(Availability::Playable),
        Err(PlatformError::Unauthorized { .. }) => Ok(Availability::NeedsAccount {
            hint: "QQ 音乐需要有效 Cookie 才能取流（purl 为空）".into(),
        }),
        Err(PlatformError::Unavailable { reason, .. }) => Ok(Availability::Unavailable { reason }),
        Err(error) => Err(error),
    }
}

fn choose_sip(sip: &[String]) -> Option<&str> {
    let urls: Vec<&str> = sip
        .iter()
        .map(|url| url.trim())
        .filter(|url| !url.is_empty())
        .collect();

    urls.iter()
        .copied()
        .find(|url| url.starts_with("https://") && !url.contains("//ws."))
        .or_else(|| urls.first().copied())
}

fn join_url(domain: &str, path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        return path.to_string();
    }
    format!(
        "{}/{}",
        domain.trim_end_matches('/'),
        path.trim_start_matches('/')
    )
}

fn actual_quality(filename: &str, purl: &str) -> Option<Quality> {
    let from_filename = filename.get(..4).and_then(quality_from_prefix);
    if from_filename.is_some() {
        return from_filename;
    }

    let name = purl.split('?').next().unwrap_or(purl);
    let name = name.rsplit('/').next().unwrap_or(name);
    name.get(..4).and_then(quality_from_prefix)
}

fn quality_from_prefix(prefix: &str) -> Option<Quality> {
    match prefix {
        "M500" | "C400" => Some(Quality::Low128),
        "M800" | "C600" | "O800" => Some(Quality::High320),
        "F000" | "A000" => Some(Quality::Flac),
        "RS01" | "AI00" => Some(Quality::HiRes),
        _ => None,
    }
}
