//! 网易云网页版 MV 详情与播放地址。
//!
//! 详情直连 `GET /api/v1/mv/detail?id=<id>`；注意参数名是 `id`，不是社区文档里
//! 常写的 `mvid`，`/api/mv/detail` 在网页端不会返回数据。
//!
//! 播放直连 `GET /api/song/enhance/play/mv/url?id=<id>&r=<br>`，返回短时效
//! mp4 直链。`r` 可选 240 / 480 / 720 / 1080；超出档位时上游会降级。

use super::client::{ensure_ok, WebClient, REFERER_URL};
use super::dto::{MvDetailResponse, MvPlayResponse};
use super::map;
use crate::netease::ID;
use music_core::{MvDetail, MvPlayUrl, PlatformError};

pub const ENDPOINT_DETAIL: &str = "/api/v1/mv/detail";
pub const ENDPOINT_PLAY: &str = "/api/song/enhance/play/mv/url";
pub const DEFAULT_BR: u32 = 1080;

pub async fn detail(client: &WebClient, mv_id: &str) -> Result<MvDetail, PlatformError> {
    ensure_id(mv_id)?;
    let response: MvDetailResponse = client
        .get_json(ENDPOINT_DETAIL, &[("id".to_string(), mv_id.to_string())])
        .await?;
    if response.code == Some(404) {
        return Err(PlatformError::bad_response(
            ID,
            format!("MV {mv_id} 不存在"),
        ));
    }
    ensure_ok(response.code, &response.message)?;
    let record = response
        .data
        .ok_or_else(|| PlatformError::bad_response(ID, format!("MV {mv_id} 的响应缺少 data")))?;
    Ok(map::mv_detail_from_record(record))
}

pub async fn play_url(
    client: &WebClient,
    mv_id: &str,
    br: u32,
) -> Result<MvPlayUrl, PlatformError> {
    ensure_id(mv_id)?;
    let br = if br == 0 { DEFAULT_BR } else { br };
    let response: MvPlayResponse = client
        .get_json(
            ENDPOINT_PLAY,
            &[
                ("id".to_string(), mv_id.to_string()),
                ("r".to_string(), br.to_string()),
            ],
        )
        .await?;
    ensure_ok(response.code, &response.message)?;
    let data = response.data.ok_or_else(|| {
        PlatformError::bad_response(ID, format!("MV {mv_id} 的播放响应缺少 data"))
    })?;

    if data.code != Some(200) {
        let reason = data
            .msg
            .as_deref()
            .map(str::trim)
            .filter(|message| !message.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                format!(
                    "MV 播放接口返回 code={}",
                    data.code
                        .map(|code| code.to_string())
                        .unwrap_or_else(|| "未知".into())
                )
            });
        return Err(PlatformError::unavailable(ID, reason));
    }

    let url = data
        .url
        .as_deref()
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
        .ok_or_else(|| PlatformError::unavailable(ID, format!("MV {mv_id} 没有返回播放地址")))?;

    Ok(MvPlayUrl {
        url,
        br: data.r.unwrap_or(br),
        size: data.size,
        expires_in: data.expi,
        referer: Some(REFERER_URL.to_string()),
        user_agent: Some(client.config().user_agent.clone()),
    })
}

fn ensure_id(mv_id: &str) -> Result<(), PlatformError> {
    if mv_id.trim().is_empty() {
        return Err(PlatformError::bad_response(ID, "MV id 不能为空"));
    }
    Ok(())
}
