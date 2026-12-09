//! QQ live 接入的本地 wiremock 测试。不会访问真实 QQ 音乐。

use super::comment;
use super::config::QqLiveConfig;
use super::detail;
use super::load;
use super::lyric;
use super::playlist;
use super::search;
use super::similar;
use super::user;
use super::QqLivePlatform;
use crate::qq::auth::QqAuth;
use crate::qq::ID;
use base64::Engine;
use music_core::{
    Artist, Availability, CommentSort, Platform, PlatformError, PlatformStatus, Quality,
    SearchCategory, SearchHit, SearchQuery, Track,
};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const API_PATH: &str = "/cgi-bin/musicu.fcg";
const SONGMID: &str = "003OUlho2HcRHC";
const MEDIA_MID: &str = "media-mid-001";

fn auth(logged_in: bool) -> QqAuth {
    if logged_in {
        QqAuth::from_cookie("uin=o123456; qm_keyst=fake-key; skey=fake-skey; guid=test-guid")
    } else {
        QqAuth::default()
    }
}

fn platform(server: &MockServer, logged_in: bool, verify: bool) -> QqLivePlatform {
    let endpoint = format!("{}{}", server.uri(), API_PATH);
    QqLivePlatform::new(QqLiveConfig::new(endpoint, auth(logged_in), verify))
        .expect("QQ live 平台应可初始化")
}

fn track() -> Track {
    Track {
        source: ID,
        source_id: SONGMID.into(),
        title: "晴天".into(),
        artists: vec![Artist::new("周杰伦")],
        album: Some("叶惠美".into()),
        album_id: None,
        duration_secs: 269,
        cover_url: None,
        credits: Default::default(),
    }
}

fn detail_response(media_mid: Option<&str>) -> Value {
    let mut track_info = json!({
        "id": 123456,
        "mid": SONGMID,
        "name": "晴天",
        "interval": 269,
        "type": 0,
        "singer": [{ "mid": "singer-mid", "name": "周杰伦", "title": "周杰伦" }],
        "album": {
            "mid": "album-mid",
            "name": "叶惠美",
            "title": "叶惠美",
            "song_count": 11
        }
    });
    if let Some(media_mid) = media_mid {
        track_info["file"] = json!({ "media_mid": media_mid });
    }

    json!({
        "code": 0,
        "req_0": {
            "code": 0,
            "data": { "track_info": track_info }
        }
    })
}

fn playlist_song(id: i64, mid: &str, name: &str, interval: u32) -> Value {
    json!({
        "id": id,
        "mid": mid,
        "name": name,
        "title": name,
        "interval": interval,
        "songtype": 3,
        "singer": [{ "mid": "singer-mid", "name": "周杰伦", "title": "周杰伦" }],
        "album": { "mid": "album-mid", "name": "叶惠美", "title": "叶惠美" }
    })
}

fn search_response() -> Value {
    json!({
        "code": 0,
        (search::MODULE): {
            "code": 0,
            "data": {
                "body": {
                    "item_song": {
                        "items": [{
                            "id": 123456,
                            "mid": SONGMID,
                            "name": "晴天",
                            "interval": 269,
                            "type": 1,
                            "desc": "作词: <em>方文山</em>",
                            "singer": [{ "mid": "singer-mid", "name": "周杰伦", "title": "周杰伦" }],
                            "album": { "mid": "album-mid", "name": "叶惠美", "title": "叶惠美" },
                            "file": { "media_mid": MEDIA_MID }
                        }]
                    },
                    "singer": {
                        "items": [{
                            "singerMID": "singer-mid",
                            "singerName": "周杰伦",
                            "title": "周杰伦",
                            "singerPic": "https://example.invalid/artist.jpg"
                        }]
                    },
                    "item_album": {
                        "items": [{
                            "albummid": "album-mid",
                            "name": "叶惠美",
                            "title": "叶惠美",
                            "singer_list": [{ "mid": "singer-mid", "name": "周杰伦", "title": "周杰伦" }],
                            "song_num": 11
                        }]
                    },
                    "item_songlist": {
                        "items": [{
                            "dissid": "8841616310",
                            "dissname": "华语<em>金曲</em>精选",
                            "nickname": "QQ<em>音乐</em>用户",
                            "logo": "https://example.invalid/playlist.jpg",
                            "songnum": 80
                        }]
                    },
                    "item_mv": {
                        "items": [{
                            "vid": "mv-001",
                            "title_main": "晴天",
                            "mvname": "晴天",
                            "singername": "<em>周杰伦</em>",
                            "pic": "https://example.invalid/mv.jpg",
                            "duration": 269
                        }]
                    }
                }
            }
        }
    })
}

fn vkey_response(sip: &str, purl: &str, filename: &str, result: i64) -> Value {
    json!({
        "code": 0,
        "req_0": {
            "code": 0,
            "data": {
                "expiration": 3600,
                "sip": [sip],
                "midurlinfo": [{
                    "songmid": SONGMID,
                    "filename": filename,
                    "purl": purl,
                    "vkey": "fake-vkey",
                    "result": result
                }]
            }
        }
    })
}

async fn mount_detail(server: &MockServer, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": detail::MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_search(server: &MockServer, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            (search::MODULE): { "module": search::MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_lyric_search(server: &MockServer, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            (search::LYRIC_MODULE): { "module": search::LYRIC_MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_vkey(server: &MockServer, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": load::MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_lyric(server: &MockServer, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": lyric::MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_comment(server: &MockServer, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": comment::MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_similar(server: &MockServer, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": similar::MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_playlist_page(server: &MockServer, song_begin: i64, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": {
                "module": playlist::MODULE,
                "param": { "song_begin": song_begin }
            }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_user_playlists(server: &MockServer, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": playlist::USER_MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_account_profile(server: &MockServer, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": super::LOGIN_MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_vip(server: &MockServer, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": user::VIP_MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_follow_singers(server: &MockServer, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": user::FOLLOW_MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn search_requests(server: &MockServer) -> Vec<Value> {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|request| serde_json::from_slice(&request.body).ok())
        .collect()
}

#[tokio::test]
async fn lyric_decodes_lrc_and_translation() {
    let server = MockServer::start().await;
    mount_detail(&server, detail_response(Some(MEDIA_MID))).await;
    let encode = |text: &str| base64::engine::general_purpose::STANDARD.encode(text);
    mount_lyric(
        &server,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "lyric": encode("[00:01.00]第一行\n[00:05.00]第二行"),
                    "trans": encode("[00:01.00]Line 1\n[00:05.00]Line 2")
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, true, false);

    let lyric = platform.lyric(&track()).await.expect("歌词应成功");
    assert_eq!(lyric.lines.len(), 2);
    assert_eq!(lyric.lines[0].text, "第一行");
    assert_eq!(lyric.translated[1].text, "Line 2");
}

#[tokio::test]
async fn comments_map_hot_list() {
    let server = MockServer::start().await;
    mount_detail(&server, detail_response(Some(MEDIA_MID))).await;
    mount_comment(
        &server,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "CommentList": {
                        "Comments": [{
                            "CmId": "c1",
                            "Nick": "小明",
                            "Content": "好听",
                            "PraiseNum": 9,
                            "PubTime": 1700000000
                        }]
                    }
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, true, false);

    let comments = platform
        .comments(&track(), CommentSort::Hot, 5)
        .await
        .expect("评论应成功");
    assert_eq!(comments.len(), 1);
    assert_eq!(comments[0].target_id, "123456");
    assert_eq!(comments[0].liked_count, 9);
}

#[tokio::test]
async fn similar_songs_map_grouped_tracks() {
    let server = MockServer::start().await;
    mount_detail(&server, detail_response(Some(MEDIA_MID))).await;
    mount_similar(
        &server,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "vecSongNew": [{
                        "songs": [{
                            "track": {
                                "mid": "similar-mid",
                                "name": "简单爱",
                                "interval": 270,
                                "singer": [{ "name": "周杰伦" }]
                            }
                        }]
                    }]
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, true, false);

    let tracks = platform
        .similar_songs(&track(), 5)
        .await
        .expect("相似歌曲应成功");
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].source_id, "similar-mid");
    assert_eq!(tracks[0].title, "简单爱");
}

#[tokio::test]
async fn search_uses_general_envelope_and_maps_hits() {
    let server = MockServer::start().await;
    mount_search(&server, search_response()).await;
    let platform = platform(&server, false, false);

    let hits = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .expect("单曲搜索应成功");
    match &hits[0] {
        SearchHit::Track(track) => {
            assert_eq!(track.source_id, SONGMID);
            assert_eq!(track.title, "晴天");
            assert_eq!(track.artists[0].name, "周杰伦");
            assert_eq!(track.album.as_deref(), Some("叶惠美"));
            assert_eq!(track.duration_secs, 269);
            assert_eq!(track.credits.lyricists, vec!["方文山"]);
            assert!(track.credits.composers.is_empty());
        }
        other => panic!("期望单曲结果，实际 {other:?}"),
    }

    let artists = platform
        .search(&SearchQuery::new("周杰伦", SearchCategory::Artist, 5))
        .await
        .expect("歌手搜索应成功");
    match &artists[0] {
        SearchHit::Artist(artist) => {
            assert_eq!(artist.artist_id, "singer-mid");
            assert_eq!(artist.name, "周杰伦");
        }
        other => panic!("期望歌手结果，实际 {other:?}"),
    }

    let albums = platform
        .search(&SearchQuery::new("叶惠美", SearchCategory::Album, 5))
        .await
        .expect("专辑搜索应成功");
    match &albums[0] {
        SearchHit::Album(album) => {
            assert_eq!(album.album_id, "album-mid");
            assert_eq!(album.song_count, Some(11));
            assert_eq!(album.artists[0].name, "周杰伦");
        }
        other => panic!("期望专辑结果，实际 {other:?}"),
    }

    let playlists = platform
        .search(&SearchQuery::new("华语", SearchCategory::Playlist, 5))
        .await
        .expect("歌单搜索应成功");
    match &playlists[0] {
        SearchHit::Playlist(playlist) => {
            assert_eq!(playlist.playlist_id, "8841616310");
            assert_eq!(playlist.title, "华语金曲精选");
            assert_eq!(playlist.creator.as_deref(), Some("QQ音乐用户"));
            assert_eq!(playlist.track_count, Some(80));
        }
        other => panic!("期望歌单结果，实际 {other:?}"),
    }

    let trait_playlists = Platform::search_playlists(&platform, "华语", 1, 0)
        .await
        .expect("Platform trait 应暴露 QQ 歌单搜索");
    assert_eq!(trait_playlists.len(), 1);
    assert_eq!(trait_playlists[0].playlist_id, "8841616310");

    let mvs = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Mv, 5))
        .await
        .expect("MV 搜索应成功");
    match &mvs[0] {
        SearchHit::Mv(mv) => {
            assert_eq!(mv.mv_id, "mv-001");
            assert_eq!(mv.title, "晴天");
            assert_eq!(mv.artists[0].name, "周杰伦");
            assert_eq!(mv.duration_secs, 269);
        }
        other => panic!("期望 MV 结果，实际 {other:?}"),
    }

    let bodies = search_requests(&server).await;
    let body = &bodies[0];
    assert!(body.get(search::MODULE).is_some());
    assert!(body.get("comm").is_none());
    assert_eq!(
        body[search::MODULE]["param"]["search_type"],
        search::GENERAL_SEARCH_TYPE
    );
    assert_eq!(body[search::MODULE]["param"]["page_num"], 5);
    assert_eq!(body[search::MODULE]["param"]["page_id"], 1);
}

#[tokio::test]
async fn search_tolerates_null_sections() {
    let server = MockServer::start().await;
    mount_search(
        &server,
        json!({
            "code": 0,
            (search::MODULE): {
                "code": 0,
                "data": {
                    "body": {
                        "item_song": {
                            "items": [{
                                "mid": SONGMID,
                                "name": "晴天",
                                "singer": [{ "name": "周杰伦" }]
                            }]
                        },
                        "singer": null,
                        "album": null,
                        "songlist": null,
                        "mv": null
                    }
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, false, false);

    let songs = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .expect("null 分类不应导致整次搜索失败");
    assert_eq!(songs.len(), 1);

    let artists = platform
        .search(&SearchQuery::new("周杰伦", SearchCategory::Artist, 5))
        .await
        .expect("null 分类应视为空列表");
    assert!(artists.is_empty());
}

#[tokio::test]
async fn search_retries_once_on_transient_2001() {
    let server = MockServer::start().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            (search::MODULE): { "module": search::MODULE }
        })))
        .respond_with(move |_: &Request| {
            let index = counter.fetch_add(1, Ordering::SeqCst);
            if index == 0 {
                ResponseTemplate::new(200).set_body_json(json!({
                    "code": 0,
                    (search::MODULE): { "code": 2001 }
                }))
            } else {
                ResponseTemplate::new(200).set_body_json(search_response())
            }
        })
        .mount(&server)
        .await;
    let platform = platform(&server, false, false);

    let hits = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .expect("2001 重试一次后应成功");
    assert_eq!(hits.len(), 1);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn detail_prefers_media_mid_and_keeps_numeric_id() {
    let server = MockServer::start().await;
    mount_detail(&server, detail_response(Some(MEDIA_MID))).await;
    let platform = platform(&server, false, false);

    let meta = detail::fetch(platform_client(&platform), SONGMID)
        .await
        .expect("详情应成功");
    assert_eq!(meta.media_mid, MEDIA_MID);
    assert_eq!(meta.song_id, Some(123456));
    assert_eq!(meta.song_type, 0);
    assert_eq!(meta.track.source_id, SONGMID);
}

#[tokio::test]
async fn detail_falls_back_to_double_songmid_when_media_mid_missing() {
    let server = MockServer::start().await;
    mount_detail(&server, detail_response(None)).await;
    let platform = platform(&server, false, false);

    let meta = detail::fetch(platform_client(&platform), SONGMID)
        .await
        .expect("详情应成功");
    assert!(meta.media_mid.is_empty());
    assert_eq!(
        load::build_filename(SONGMID, "", Quality::Low128),
        Some(format!("M500{SONGMID}{SONGMID}.mp3"))
    );
}

#[test]
fn quality_mapping_matches_qq_capabilities() {
    assert_eq!(load::file_type(Quality::Low128), Some("M500"));
    assert_eq!(load::file_type(Quality::High320), Some("M800"));
    assert_eq!(load::file_type(Quality::Flac), Some("F000"));
    assert_eq!(load::file_type(Quality::Flac24Bit), Some("RS01"));
    assert_eq!(load::file_type(Quality::HiRes), Some("RS01"));
    assert_eq!(load::file_type(Quality::ViperAtmos), None);
    assert_eq!(load::file_type(Quality::ViperClear), None);
    assert_eq!(load::file_type(Quality::ViperTape), None);
    assert_eq!(load::file_type(Quality::Dsd), None);
    assert_eq!(
        load::build_filename(SONGMID, MEDIA_MID, Quality::Flac24Bit),
        Some(format!("RS01{MEDIA_MID}.flac"))
    );
    assert_eq!(load::build_filename(SONGMID, MEDIA_MID, Quality::Dsd), None);
}

#[tokio::test]
async fn unsupported_quality_fails_without_requesting_detail() {
    let server = MockServer::start().await;
    let platform = platform(&server, true, false);

    let error = platform
        .play_url(&track(), Quality::Dsd)
        .await
        .expect_err("QQ 不支持 DSD");
    assert!(matches!(error, PlatformError::Unavailable { .. }));
}

#[tokio::test]
async fn empty_purl_is_needs_account_for_anonymous_users() {
    let server = MockServer::start().await;
    mount_detail(&server, detail_response(Some(MEDIA_MID))).await;
    mount_vkey(
        &server,
        vkey_response(&server.uri(), "", &format!("M500{MEDIA_MID}.mp3"), 104003),
    )
    .await;
    let platform = platform(&server, false, false);

    let availability = platform.probe(&track()).await.expect("探测应成功");
    assert!(matches!(availability, Availability::NeedsAccount { .. }));

    let error = platform
        .play_url(&track(), Quality::Low128)
        .await
        .expect_err("匿名取流应失败");
    assert!(matches!(error, PlatformError::Unauthorized { .. }));
}

#[tokio::test]
async fn empty_purl_is_unavailable_for_logged_in_users() {
    let server = MockServer::start().await;
    mount_detail(&server, detail_response(Some(MEDIA_MID))).await;
    mount_vkey(
        &server,
        vkey_response(&server.uri(), "", &format!("M500{MEDIA_MID}.mp3"), 0),
    )
    .await;
    let platform = platform(&server, true, false);

    let availability = platform.probe(&track()).await.expect("探测应成功");
    assert!(matches!(availability, Availability::Unavailable { .. }));

    let error = platform
        .play_url(&track(), Quality::Low128)
        .await
        .expect_err("空 purl 应失败");
    assert!(matches!(error, PlatformError::Unavailable { .. }));
}

#[tokio::test]
async fn silent_downgrade_is_reflected_in_play_url() {
    let server = MockServer::start().await;
    mount_detail(&server, detail_response(Some(MEDIA_MID))).await;
    mount_vkey(
        &server,
        vkey_response(
            &server.uri(),
            &format!("/M500{MEDIA_MID}.mp3?vkey=fake"),
            &format!("M500{MEDIA_MID}.mp3"),
            0,
        ),
    )
    .await;
    let platform = platform(&server, true, false);

    let play = platform
        .play_url(&track(), Quality::High320)
        .await
        .expect("取流应成功");
    assert_eq!(play.quality, Quality::Low128);
    assert!(play.url.starts_with(&server.uri()));
    assert_eq!(play.referer.as_deref(), Some("https://y.qq.com/"));
}

#[tokio::test]
async fn vkey_request_uses_media_mid_arrays_and_login_fields() {
    let server = MockServer::start().await;
    mount_detail(&server, detail_response(Some(MEDIA_MID))).await;
    mount_vkey(
        &server,
        vkey_response(
            &server.uri(),
            &format!("/M800{MEDIA_MID}.mp3?vkey=fake"),
            &format!("M800{MEDIA_MID}.mp3"),
            0,
        ),
    )
    .await;
    let platform = platform(&server, true, false);

    platform
        .play_url(&track(), Quality::High320)
        .await
        .expect("取流应成功");

    let bodies = search_requests(&server).await;
    let detail_body = bodies
        .iter()
        .find(|body| body["req_0"]["module"] == detail::MODULE)
        .expect("应发出详情请求");
    assert_eq!(detail_body["req_0"]["param"]["song_mid"], SONGMID);

    let vkey_body = bodies
        .iter()
        .find(|body| body["req_0"]["module"] == load::MODULE)
        .expect("应发出 vkey 请求");
    let param = &vkey_body["req_0"]["param"];
    assert_eq!(param["filename"][0], format!("M800{MEDIA_MID}.mp3"));
    assert_eq!(param["songmid"][0], SONGMID);
    assert_eq!(param["songtype"][0], 0);
    assert_eq!(param["guid"], "test-guid");
    assert_eq!(param["uin"], "123456");
    assert_eq!(param["authst"], "fake-key");
    assert_eq!(vkey_body["comm"]["uin"], "123456");
    assert!(vkey_body["comm"]["g_tk"].is_number());
}

#[tokio::test]
async fn http_403_maps_to_unauthorized() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .respond_with(ResponseTemplate::new(403))
        .mount(&server)
        .await;
    let platform = platform(&server, false, false);

    let error = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .expect_err("HTTP 403 应失败");
    assert!(matches!(error, PlatformError::Unauthorized { .. }));
}

#[tokio::test]
async fn outer_code_maps_to_risk_control() {
    let server = MockServer::start().await;
    mount_search(&server, json!({ "code": 2000, "msg": "need sign" })).await;
    let platform = platform(&server, false, false);

    let error = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .expect_err("签名要求不应伪装成成功");
    assert!(matches!(error, PlatformError::RiskControl { .. }));
}

#[tokio::test]
async fn block_code_maps_to_unavailable() {
    let server = MockServer::start().await;
    mount_detail(
        &server,
        json!({
            "code": 0,
            "req_0": { "code": 104003, "msg": "no right" }
        }),
    )
    .await;
    let platform = platform(&server, false, false);

    let error = detail::fetch(platform_client(&platform), SONGMID)
        .await
        .expect_err("业务块错误码应失败");
    assert!(matches!(error, PlatformError::Unavailable { .. }));
}

#[tokio::test]
async fn data_ret_code_is_checked() {
    let server = MockServer::start().await;
    mount_detail(&server, detail_response(Some(MEDIA_MID))).await;
    mount_vkey(
        &server,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "retCode": 104013,
                    "sip": [],
                    "midurlinfo": []
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, true, false);

    let error = platform
        .play_url(&track(), Quality::Low128)
        .await
        .expect_err("内层 retCode 应失败");
    assert!(matches!(error, PlatformError::Unavailable { .. }));
}

#[tokio::test]
async fn range_403_refreshes_vkey_once() {
    let server = MockServer::start().await;
    mount_detail(&server, detail_response(Some(MEDIA_MID))).await;

    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let sip = server.uri();
    let media_mid = MEDIA_MID.to_string();
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": load::MODULE }
        })))
        .respond_with(move |_: &Request| {
            let index = counter.fetch_add(1, Ordering::SeqCst);
            let purl = if index == 0 {
                format!("/M500{media_mid}.mp3?expired=1")
            } else {
                format!("/M500{media_mid}.mp3?fresh=1")
            };
            ResponseTemplate::new(200).set_body_json(vkey_response(
                &sip,
                &purl,
                &format!("M500{media_mid}.mp3"),
                0,
            ))
        })
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path(format!("/M500{MEDIA_MID}.mp3")))
        .and(wiremock::matchers::header("Range", "bytes=0-1"))
        .respond_with(|request: &Request| {
            if request.url.query().is_some() && request.url.query().unwrap().contains("expired") {
                ResponseTemplate::new(403)
            } else {
                ResponseTemplate::new(206)
            }
        })
        .mount(&server)
        .await;

    let platform = platform(&server, true, true);
    let play = platform
        .play_url(&track(), Quality::Low128)
        .await
        .expect("403 后刷新 vkey 应成功");
    assert!(play.url.contains("fresh=1"));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn range_success_does_not_refresh_vkey() {
    let server = MockServer::start().await;
    mount_detail(&server, detail_response(Some(MEDIA_MID))).await;
    let sip = server.uri();
    mount_vkey(
        &server,
        vkey_response(
            &sip,
            &format!("/M500{MEDIA_MID}.mp3?ok=1"),
            &format!("M500{MEDIA_MID}.mp3"),
            0,
        ),
    )
    .await;
    Mock::given(method("GET"))
        .and(path(format!("/M500{MEDIA_MID}.mp3")))
        .respond_with(ResponseTemplate::new(206))
        .mount(&server)
        .await;

    let platform = platform(&server, true, true);
    let play = platform
        .play_url(&track(), Quality::Low128)
        .await
        .expect("Range 206 应通过");
    assert!(play.url.contains("ok=1"));
}

#[tokio::test]
async fn status_is_logged_out_without_cookie() {
    let server = MockServer::start().await;
    let platform = platform(&server, false, false);
    assert_eq!(platform.status().await.unwrap(), PlatformStatus::LoggedOut);
}

#[tokio::test]
async fn status_maps_expired_cookie() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": super::LOGIN_MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "req_0": { "code": 1000, "msg": "login expired" }
        })))
        .mount(&server)
        .await;
    let platform = platform(&server, true, false);
    assert_eq!(platform.status().await.unwrap(), PlatformStatus::Expired);
}

#[tokio::test]
async fn status_reports_logged_in_when_login_check_succeeds() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": super::LOGIN_MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "req_0": { "code": 0, "data": { "info": { "nick": "tester" } } }
        })))
        .mount(&server)
        .await;
    let platform = platform(&server, true, false);
    match platform.status().await.unwrap() {
        PlatformStatus::LoggedIn { account, vip } => {
            assert_eq!(account, "tester");
            assert!(!vip);
        }
        other => panic!("期望已登录，实际 {other:?}"),
    }
}

#[tokio::test]
async fn status_reads_vip_from_vip_login_base() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": super::LOGIN_MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": { "info": { "nick": "tester" } }
            }
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": super::user::VIP_MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "req_0": { "code": 0, "data": { "svip": 1 } }
        })))
        .mount(&server)
        .await;
    let platform = platform(&server, true, false);

    match platform.status().await.unwrap() {
        PlatformStatus::LoggedIn { vip, .. } => assert!(vip),
        other => panic!("期望已登录，实际 {other:?}"),
    }
}

#[tokio::test]
async fn playlist_detail_paginates_and_maps_preview() {
    let server = MockServer::start().await;
    mount_playlist_page(
        &server,
        0,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "dirinfo": {
                        "id": 1169459379,
                        "title": "测试歌单",
                        "desc": "歌单简介",
                        "picurl": "https://example.invalid/cover.jpg",
                        "songnum": 3,
                        "listennum": 42,
                        "host_nick": "创建者",
                        "vec_tagname": ["华语", "流行"],
                        "dir_show": 1,
                        "encrypt_uin": "enc-owner"
                    },
                    "songlist": [
                        playlist_song(1, "mid-1", "第一首", 100),
                        playlist_song(2, "mid-2", "第二首", 200)
                    ],
                    "total_song_num": 3,
                    "hasmore": 1,
                    "accessed_byfav": 1
                }
            }
        }),
    )
    .await;
    mount_playlist_page(
        &server,
        2,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "songlist": [playlist_song(3, "mid-3", "第三首", 300)],
                    "total_song_num": 3,
                    "hasmore": 0
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, true, false);

    let (detail, tracks) = Platform::playlist_detail_with_tracks(&platform, "1169459379")
        .await
        .expect("歌单详情应成功");
    assert_eq!(detail.playlist.title, "测试歌单");
    assert_eq!(detail.playlist.creator.as_deref(), Some("创建者"));
    assert_eq!(detail.track_ids, vec!["mid-1", "mid-2", "mid-3"]);
    assert_eq!(detail.tracks.len(), 3);
    assert_eq!(tracks.len(), 3);
    assert_eq!(detail.tags, vec!["华语", "流行"]);
    assert_eq!(detail.play_count, Some(42));
    assert!(detail.subscribed);
}

#[tokio::test]
async fn my_playlists_maps_liked_dirid_to_stable_id() {
    let server = MockServer::start().await;
    mount_user_playlists(
        &server,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "total": 2,
                    "v_playlist": [
                        {
                            "tid": 1764634550,
                            "dirId": 201,
                            "dirName": "我喜欢",
                            "songNum": 4,
                            "picUrl": "https://example.invalid/like.jpg"
                        },
                        {
                            "tid": 8841616310i64,
                            "dirId": 88,
                            "dirName": "自建歌单",
                            "songNum": 12,
                            "bigpicUrl": "https://example.invalid/mine.jpg",
                            "nick": "我"
                        }
                    ]
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, true, false);

    let playlists = Platform::my_playlists(&platform, None, 0)
        .await
        .expect("歌单列表应成功");
    assert_eq!(playlists.len(), 2);
    assert_eq!(playlists[0].playlist_id, "201");
    assert_eq!(playlists[0].title, "我喜欢");
    assert_eq!(playlists[0].creator.as_deref(), Some("我"));
    assert_eq!(playlists[1].playlist_id, "8841616310");

    let page = Platform::my_playlists(&platform, Some(1), 1)
        .await
        .expect("分页应成功");
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].playlist_id, "8841616310");
}

#[tokio::test]
async fn account_aggregates_profile_vip_and_counts() {
    let server = MockServer::start().await;
    mount_account_profile(
        &server,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "info": {
                        "nick": "无趣",
                        "logo": "https://example.invalid/avatar.jpg"
                    }
                }
            }
        }),
    )
    .await;
    mount_vip(
        &server,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "svip": 1,
                    "identity": { "vip": 1, "HugeVip": 1 }
                }
            }
        }),
    )
    .await;
    mount_user_playlists(
        &server,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "total": 3,
                    "v_playlist": [
                        { "tid": 1764634550, "dirId": 201, "dirName": "我喜欢", "songNum": 9 }
                    ]
                }
            }
        }),
    )
    .await;
    mount_follow_singers(
        &server,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": { "Total": 7, "List": [], "HasMore": false }
            }
        }),
    )
    .await;
    let platform = platform(&server, true, false);

    let account = platform.account().await.expect("账号信息应成功");
    assert_eq!(account.nickname, "无趣");
    assert_eq!(
        account.avatar_url.as_deref(),
        Some("https://example.invalid/avatar.jpg")
    );
    assert_eq!(account.vip, music_core::VipStatus::Vip);
    assert_eq!(account.playlist_count, Some(3));
    assert_eq!(account.liked_count, Some(9));
    assert_eq!(account.followed_artist_count, Some(7));
}

#[tokio::test]
async fn account_requires_login() {
    let server = MockServer::start().await;
    let platform = platform(&server, false, false);
    let error = platform.account().await.expect_err("匿名账号应失败");
    assert!(matches!(error, PlatformError::Unauthorized { .. }));
}

#[tokio::test]
async fn lyric_search_maps_song_and_cleans_snippet() {
    let server = MockServer::start().await;
    mount_lyric_search(
        &server,
        json!({
            "code": 0,
            (search::LYRIC_MODULE): {
                "code": 0,
                "data": {
                    "body": {
                        "song": {
                            "list": [{
                                "id": 123456,
                                "mid": SONGMID,
                                "name": "晴天",
                                "interval": 269,
                                "content": "雨下整夜 <em>我的爱溢出就像雨水</em>",
                                "singer": [{ "mid": "singer-mid", "name": "周杰伦", "title": "周杰伦" }],
                                "album": { "mid": "album-mid", "name": "叶惠美", "title": "叶惠美" }
                            }]
                        }
                    }
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, false, false);

    let hits = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Lyric, 5))
        .await
        .expect("歌词检索应成功");

    match &hits[0] {
        SearchHit::Lyric(hit) => {
            assert_eq!(hit.song_id, SONGMID);
            assert_eq!(hit.title, "晴天");
            assert_eq!(hit.artists[0].name, "周杰伦");
            assert_eq!(hit.snippet.as_deref(), Some("雨下整夜 我的爱溢出就像雨水"));
        }
        other => panic!("期望歌词结果，实际 {other:?}"),
    }

    let bodies = search_requests(&server).await;
    let body = bodies
        .iter()
        .find(|body| body.get(search::LYRIC_MODULE).is_some())
        .expect("应发出歌词检索请求");
    assert_eq!(body[search::LYRIC_MODULE]["param"]["search_type"], 7);
}

fn platform_client(platform: &QqLivePlatform) -> &super::client::QqClient {
    &platform.client
}

#[tokio::test]
async fn qr_login_walks_full_flow_and_returns_session() {
    use super::login::{LoginState, QqLoginClient, QqLoginConfig};

    let server = MockServer::start().await;
    let base = server.uri();

    Mock::given(method("GET"))
        .and(path("/ptqrshow"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("set-cookie", "qrsig=qrsig-abc; Path=/")
                .set_body_bytes(b"\x89PNG\r\n\x1a\nfake".to_vec()),
        )
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/ptqrlogin"))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!(
            "ptuiCB('0','0','{base}/check_sig?uin=o123456&ptsigx=abc','0','登录成功！', '测试用户')"
        )))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/check_sig"))
        .respond_with(
            ResponseTemplate::new(302)
                .insert_header("location", "/landing")
                .insert_header("set-cookie", "p_skey=pskey123; Path=/"),
        )
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/landing"))
        .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/oauth2/authorize"))
        .respond_with(
            ResponseTemplate::new(302)
                .insert_header("location", format!("{base}/redirect?code=CODE1")),
        )
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/musicu.fcg"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("set-cookie", "qm_keyst=key456; Path=/")
                .set_body_json(json!({
                    "req": {
                        "code": 0,
                        "data": { "musickey": "key456", "musicid": 123456 }
                    }
                })),
        )
        .mount(&server)
        .await;

    let client = QqLoginClient::new(QqLoginConfig::offline(base)).expect("登录客户端应可初始化");
    let mut session = client.start().await.expect("二维码应可获取");
    assert_eq!(session.qrsig, "qrsig-abc");
    assert!(!session.image_png.is_empty());

    match client.poll(&mut session).await.expect("轮询应成功") {
        LoginState::Confirmed { auth, nickname } => {
            assert_eq!(nickname, "测试用户");
            assert!(auth.is_logged_in());
            assert_eq!(auth.uin().as_deref(), Some("123456"));
            assert_eq!(auth.authst().as_deref(), Some("key456"));
        }
        other => panic!("期望登录成功，实际 {other:?}"),
    }
}

#[tokio::test]
async fn qr_login_reports_waiting_state() {
    use super::login::{LoginState, QqLoginClient, QqLoginConfig};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ptqrshow"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("set-cookie", "qrsig=abc; Path=/")
                .set_body_bytes(b"png".to_vec()),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/ptqrlogin"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string("ptuiCB('66','0','','0','二维码未失效。', '')"),
        )
        .mount(&server)
        .await;

    let client =
        QqLoginClient::new(QqLoginConfig::offline(server.uri())).expect("客户端应可初始化");
    let mut session = client.start().await.expect("二维码应可获取");

    assert!(matches!(
        client.poll(&mut session).await.expect("轮询应成功"),
        LoginState::Waiting
    ));
}
