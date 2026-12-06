//! 网易云网页版专辑详情。
//!
//! 直连 `GET /api/v1/album/<album_id>`。同一响应里返回完整专辑对象与
//! 按专辑内顺序排列的 `songs`，不需要再走歌曲详情批量接口。

use super::client::{ensure_ok, WebClient};
use super::dto::AlbumDetailResponse;
use super::map;
use crate::netease::ID;
use music_core::{AlbumDetail, PlatformError};

pub const ENDPOINT_ALBUM: &str = "/api/v1/album/";

pub async fn detail(client: &WebClient, album_id: &str) -> Result<AlbumDetail, PlatformError> {
    let path = format!("{ENDPOINT_ALBUM}{album_id}");
    let response: AlbumDetailResponse = client.get_json(&path, &[]).await?;
    if response.code == Some(404) || (!response.resource_state && response.album.is_none()) {
        return Err(PlatformError::bad_response(
            ID,
            format!("专辑 {album_id} 不存在"),
        ));
    }
    ensure_ok(response.code, &response.message)?;

    let album = response.album.ok_or_else(|| {
        PlatformError::bad_response(ID, format!("专辑 {album_id} 的响应缺少 album"))
    })?;
    Ok(map::album_detail_from_record(album, response.songs))
}
