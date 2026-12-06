//! 网易云网页版详情与取流。
//!
//! 网页播放接口在匿名状态下对免费曲返回真实 URL，对付费/会员曲返回
//! 空 URL 和 `code=-110`。这里把空 URL 显式映射成 `NeedsAccount` /
//! `Unavailable`，不会把“请求成功”误判成“可播放”。

use super::client::{ensure_ok, WebClient};
use super::dto::{PlayUrlItem, PlayUrlResponse, SongDetailResponse, WebSong};
use super::map;
use crate::netease::ID;
use music_core::{Availability, PlatformError, PlayUrl, Quality, Track};

pub const ENDPOINT_DETAIL: &str = "/api/v3/song/detail";
pub const ENDPOINT_PLAY: &str = "/api/song/enhance/player/url/v1";

pub fn level_param(quality: Quality) -> &'static str {
    match quality {
        Quality::Low128 => "standard",
        Quality::High320 => "exhigh",
        Quality::Flac => "lossless",
        Quality::Flac24Bit => "hires",
        Quality::HiRes => "jymaster",
        Quality::ViperAtmos => "sky",
        Quality::ViperClear => "jyeffect",
        Quality::ViperTape => "jymaster",
        Quality::Dsd => "jymaster",
    }
}

pub fn encode_type(quality: Quality) -> &'static str {
    match quality {
        Quality::Low128 | Quality::High320 => "mp3",
        Quality::Flac
        | Quality::Flac24Bit
        | Quality::HiRes
        | Quality::ViperAtmos
        | Quality::ViperClear
        | Quality::ViperTape
        | Quality::Dsd => "flac",
    }
}

pub fn build_detail_params(song_id: &str) -> Vec<(String, String)> {
    vec![(
        "c".to_string(),
        serde_json::json!([{ "id": song_id }]).to_string(),
    )]
}

pub fn build_url_params(track: &Track, quality: Quality) -> Vec<(String, String)> {
    vec![
        (
            "ids".to_string(),
            serde_json::json!([track.source_id]).to_string(),
        ),
        ("level".to_string(), level_param(quality).to_string()),
        ("encodeType".to_string(), encode_type(quality).to_string()),
    ]
}

pub async fn song(client: &WebClient, song_id: &str) -> Result<Track, PlatformError> {
    let song = detail(client, song_id).await?;
    Ok(map::track_from_song(song))
}

pub async fn detail(client: &WebClient, song_id: &str) -> Result<WebSong, PlatformError> {
    let response: SongDetailResponse = client
        .get_json(ENDPOINT_DETAIL, &build_detail_params(song_id))
        .await?;
    ensure_ok(response.code, &response.message)?;

    let mut songs = response.songs.into_iter();
    let song = songs.next().ok_or_else(|| {
        PlatformError::unavailable(ID, format!("歌曲 {song_id} 不存在或没有详情"))
    })?;
    Ok(song)
}

pub async fn play_url(
    client: &WebClient,
    track: &Track,
    quality: Quality,
) -> Result<PlayUrl, PlatformError> {
    ensure_track(track)?;
    let item = fetch_item(client, track, quality).await?;
    let url = item
        .url
        .as_deref()
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .ok_or_else(|| empty_url_error(&item, client.is_logged_in()))?;

    Ok(PlayUrl {
        url: url.to_string(),
        quality: actual_quality(&item).unwrap_or(quality),
        expires_in: item.expi.filter(|seconds| *seconds > 0),
        referer: Some(super::client::REFERER_URL.to_string()),
        user_agent: Some(client.config().user_agent.clone()),
    })
}

pub async fn probe(
    client: &WebClient,
    track: &Track,
    quality: Quality,
) -> Result<Availability, PlatformError> {
    ensure_track(track)?;
    let item = fetch_item(client, track, quality).await?;

    if item
        .url
        .as_deref()
        .is_some_and(|url| !url.trim().is_empty())
    {
        if let Some(seconds) = trial_seconds(&item) {
            return Ok(Availability::Preview { seconds });
        }
        return Ok(Availability::Playable);
    }

    if item.code == Some(-110) || item.code == Some(404) {
        return Ok(availability_from_empty(&item, client.is_logged_in()));
    }

    Err(empty_url_error(&item, client.is_logged_in()))
}

async fn fetch_item(
    client: &WebClient,
    track: &Track,
    quality: Quality,
) -> Result<PlayUrlItem, PlatformError> {
    let response: PlayUrlResponse = client
        .get_json(ENDPOINT_PLAY, &build_url_params(track, quality))
        .await?;
    ensure_ok(response.code, &response.message)?;
    response
        .data
        .into_iter()
        .next()
        .ok_or_else(|| PlatformError::unavailable(ID, "网页播放接口没有返回歌曲数据"))
}

fn availability_from_empty(item: &PlayUrlItem, logged_in: bool) -> Availability {
    match item.code {
        Some(404) => Availability::Unavailable {
            reason: "歌曲资源不存在".into(),
        },
        Some(-110) if !logged_in => Availability::NeedsAccount {
            hint: "网页版匿名只能播放免费歌曲，请先扫码登录".into(),
        },
        Some(-110) if item.fee == Some(1) => Availability::NeedsAccount {
            hint: "该歌曲需要 VIP、购买或当前账号无版权".into(),
        },
        Some(-110) => Availability::Unavailable {
            reason: "当前账号或当前端没有该歌曲版权".into(),
        },
        code => Availability::Unavailable {
            reason: format!(
                "网页播放接口未返回 URL（code={}）",
                code.map(|value| value.to_string())
                    .unwrap_or_else(|| "无".into())
            ),
        },
    }
}

fn empty_url_error(item: &PlayUrlItem, logged_in: bool) -> PlatformError {
    match availability_from_empty(item, logged_in) {
        Availability::NeedsAccount { .. } => PlatformError::Unauthorized { platform: ID },
        Availability::Unavailable { reason } => PlatformError::unavailable(ID, reason),
        _ => PlatformError::unavailable(ID, "网页播放接口未返回 URL"),
    }
}

fn trial_seconds(item: &PlayUrlItem) -> Option<u32> {
    let trial = item.free_trial_info.as_ref()?;
    let start = trial.start.unwrap_or(0);
    let end = trial.end?;
    let seconds = end.saturating_sub(start);
    if seconds <= 0 {
        return None;
    }
    Some(seconds.min(u32::MAX as i64) as u32)
}

fn actual_quality(item: &PlayUrlItem) -> Option<Quality> {
    if let Some(level) = item.level.as_deref() {
        if let Some(quality) = quality_from_level(level) {
            return Some(quality);
        }
    }
    quality_from_bitrate(item.br)
}

fn quality_from_level(level: &str) -> Option<Quality> {
    match level {
        "standard" | "higher" => Some(Quality::Low128),
        "exhigh" => Some(Quality::High320),
        "lossless" => Some(Quality::Flac),
        "hires" => Some(Quality::Flac24Bit),
        "jymaster" => Some(Quality::HiRes),
        "jyeffect" => Some(Quality::ViperClear),
        "sky" => Some(Quality::ViperAtmos),
        _ => None,
    }
}

fn quality_from_bitrate(bitrate: Option<i64>) -> Option<Quality> {
    let bitrate = bitrate.filter(|value| *value > 0)?;
    Some(if bitrate <= 192_000 {
        Quality::Low128
    } else if bitrate <= 320_000 {
        Quality::High320
    } else if bitrate <= 1_000_000 {
        Quality::Flac
    } else if bitrate <= 2_000_000 {
        Quality::Flac24Bit
    } else {
        Quality::HiRes
    })
}

fn ensure_track(track: &Track) -> Result<(), PlatformError> {
    if track.source != ID {
        return Err(PlatformError::bad_response(ID, "传入曲目不属于网易云"));
    }
    if track.source_id.trim().is_empty() {
        return Err(PlatformError::bad_response(ID, "曲目缺少网易云歌曲 id"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_levels_and_encode_types() {
        assert_eq!(level_param(Quality::Low128), "standard");
        assert_eq!(level_param(Quality::High320), "exhigh");
        assert_eq!(encode_type(Quality::Flac), "flac");
        assert_eq!(encode_type(Quality::Low128), "mp3");
    }

    #[test]
    fn empty_paid_url_needs_account() {
        let item = PlayUrlItem {
            code: Some(-110),
            fee: Some(1),
            ..Default::default()
        };
        assert!(matches!(
            availability_from_empty(&item, false),
            Availability::NeedsAccount { .. }
        ));
    }

    #[test]
    fn trial_seconds_uses_trial_window() {
        let item = PlayUrlItem {
            free_trial_info: Some(super::super::dto::FreeTrialInfo {
                start: Some(30),
                end: Some(90),
            }),
            ..Default::default()
        };
        assert_eq!(trial_seconds(&item), Some(60));
    }
}
