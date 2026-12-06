//! 网易云网页版歌手详情。
//!
//! `GET /api/v1/artist/<artist_id>` 返回歌手资料与最多 50 首 `hotSongs`；
//! 热门专辑另走 `GET /api/artist/albums/<artist_id>`。

use super::client::{ensure_ok, WebClient};
use super::dto::{ArtistAlbumsResponse, ArtistDetailResponse, WebArtistRecord};
use super::map;
use crate::netease::ID;
use music_core::{ArtistDetail, PlatformError};

pub const ENDPOINT_ARTIST: &str = "/api/v1/artist/";
pub const ENDPOINT_ARTIST_ALBUMS: &str = "/api/artist/albums/";
pub const ALBUM_PAGE: usize = 50;

pub fn build_album_params(limit: usize, offset: usize) -> Vec<(String, String)> {
    vec![
        ("limit".to_string(), limit.to_string()),
        ("offset".to_string(), offset.to_string()),
    ]
}

pub async fn detail(client: &WebClient, artist_id: &str) -> Result<ArtistDetail, PlatformError> {
    let artist_path = format!("{ENDPOINT_ARTIST}{artist_id}");
    let artist_response: ArtistDetailResponse = client.get_json(&artist_path, &[]).await?;
    if artist_response.code == Some(404) {
        return Err(PlatformError::bad_response(
            ID,
            format!("歌手 {artist_id} 不存在"),
        ));
    }
    ensure_ok(artist_response.code, &artist_response.message)?;
    let artist_value = artist_response.artist.ok_or_else(|| {
        PlatformError::bad_response(ID, format!("歌手 {artist_id} 的响应缺少 artist"))
    })?;
    let artist: WebArtistRecord = serde_json::from_value(artist_value).map_err(|error| {
        PlatformError::bad_response(ID, format!("歌手 {artist_id} 的资料解析失败: {error}"))
    })?;

    let albums_path = format!("{ENDPOINT_ARTIST_ALBUMS}{artist_id}");
    let albums_response: ArtistAlbumsResponse = client
        .get_json(&albums_path, &build_album_params(ALBUM_PAGE, 0))
        .await?;
    ensure_ok(albums_response.code, &albums_response.message)?;
    let albums = albums_response
        .hot_albums
        .into_iter()
        .map(map::album_from_hit)
        .collect();

    Ok(map::artist_detail_from_record(
        artist,
        artist_response.hot_songs,
        artist_response.more,
        albums,
        albums_response.more,
    ))
}
