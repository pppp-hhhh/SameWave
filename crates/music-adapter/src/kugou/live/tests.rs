//! live 接入的本地 wiremock 测试。不会访问真实酷狗。

use super::client::expected_signature;
use super::config::LiveConfig;
use super::load::{quality_param, ENDPOINT_PRIVILEGE, ENDPOINT_URL};
use super::sign::sign_key;
use super::test_support::{test_config, test_lite_config};
use super::KugouLivePlatform;
use music_core::{
    Availability, Platform, PlatformError, PlatformStatus, Quality, SearchCategory, SearchHit,
    SearchQuery, Track,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

async fn mount_get(server: &MockServer, endpoint: &str, body: Value) {
    Mock::given(method("GET"))
        .and(path(endpoint))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_post(server: &MockServer, endpoint: &str, body: Value) {
    Mock::given(method("POST"))
        .and(path(endpoint))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

fn query_map(request: &Request) -> HashMap<String, String> {
    request.url.query_pairs().into_owned().collect()
}

fn header_value(request: &Request, name: &str) -> Option<String> {
    request
        .headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}

fn body_text(request: &Request) -> String {
    String::from_utf8_lossy(&request.body).to_string()
}

fn assert_signature(request: &Request, salt: &str) {
    let params = query_map(request);
    let mut sorted = BTreeMap::new();
    for (key, value) in &params {
        if key != "signature" {
            sorted.insert(key.clone(), value.clone());
        }
    }
    let signature = params.get("signature").expect("请求应包含 signature");
    assert_eq!(
        signature,
        &expected_signature(&sorted, &body_text(request), salt)
    );
}

fn build_platform(_server: &MockServer, config: LiveConfig) -> KugouLivePlatform {
    KugouLivePlatform::new(config).expect("平台应可初始化")
}

fn track(hash: &str) -> Track {
    Track {
        source: music_core::PlatformId::Kugou,
        source_id: hash.into(),
        title: "晴天".into(),
        artists: vec![music_core::Artist::new("周杰伦")],
        album: Some("叶惠美".into()),
        album_id: None,
        duration_secs: 269,
        cover_url: None,
        credits: Default::default(),
    }
}

#[tokio::test]
async fn search_song_signs_request_and_maps_track() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/v2/search/song",
        json!({
            "status": 1,
            "error_code": 0,
            "data": {
                "total": 1,
                "lists": [{
                    "FileHash": "A1B2C3D4E5F6A1B2C3D4E5F6A1B2C3D4",
                    "SongName": "晴天",
                    "SingerName": "周杰伦",
                    "AlbumName": "叶惠美",
                    "AlbumID": 123,
                    "MixSongID": 456,
                    "Duration": 269,
                    "sizable_cover": "https://example.invalid/{size}.jpg"
                }]
            }
        }),
    )
    .await;

    let config = test_config(server.uri(), Some("user-token"));
    let platform = build_platform(&server, config.clone());
    let hits = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .expect("搜索应成功");

    assert_eq!(hits.len(), 1);
    let SearchHit::Track(track) = &hits[0] else {
        panic!("应映射为 Track");
    };
    assert_eq!(track.source_id, "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4");
    assert_eq!(track.title, "晴天");
    assert_eq!(track.artists[0].name, "周杰伦");
    assert_eq!(track.album.as_deref(), Some("叶惠美"));
    assert_eq!(track.duration_secs, 269);
    assert_eq!(
        track.cover_url.as_deref(),
        Some("https://example.invalid/400.jpg")
    );

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(
        header_value(request, "x-router").as_deref(),
        Some("complexsearch.kugou.com")
    );
    assert_eq!(header_value(request, "dfid").as_deref(), Some("test-dfid"));
    assert_eq!(header_value(request, "mid").as_deref(), Some("test-mid"));
    assert_eq!(
        header_value(request, "user-agent").as_deref(),
        Some("test-agent")
    );

    let params = query_map(request);
    assert_eq!(params.get("dfid").map(String::as_str), Some("test-dfid"));
    assert_eq!(params.get("mid").map(String::as_str), Some("test-mid"));
    assert_eq!(params.get("uuid").map(String::as_str), Some("test-uuid"));
    assert_eq!(params.get("appid").map(String::as_str), Some("1005"));
    assert_eq!(params.get("clientver").map(String::as_str), Some("20489"));
    assert_eq!(params.get("token").map(String::as_str), Some("user-token"));
    assert_eq!(params.get("userid").map(String::as_str), Some("42"));
    assert!(params.contains_key("clienttime"));
    assert_eq!(params.get("keyword").map(String::as_str), Some("晴天"));
    assert_eq!(
        params.get("platform").map(String::as_str),
        Some("AndroidFilter")
    );
    assert_eq!(params.get("iscorrection").map(String::as_str), Some("1"));
    assert_eq!(params.get("dopicfull").map(String::as_str), Some("1"));
    assert_signature(request, &config.sign_salt);
}

#[tokio::test]
async fn lite_search_overrides_clientver() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/v2/search/song",
        json!({"status": 1, "error_code": 0, "data": {"lists": []}}),
    )
    .await;

    let config = test_lite_config(server.uri(), None);
    let platform = build_platform(&server, config);
    let hits = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .unwrap();
    assert!(hits.is_empty());

    let requests = server.received_requests().await.unwrap();
    let params = query_map(&requests[0]);
    assert_eq!(params.get("clientver").map(String::as_str), Some("201"));
}

#[tokio::test]
async fn search_other_categories_map_entities() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/v1/search/album",
        json!({"status": 1, "error_code": 0, "data": {"lists": [{
            "AlbumID": 1,
            "AlbumName": "叶惠美",
            "singer": "周杰伦",
            "songcount": 11,
            "img": "https://example.invalid/{size}.jpg"
        }]}}),
    )
    .await;
    mount_get(
        &server,
        "/v1/search/author",
        json!({"status": 1, "error_code": 0, "data": {"lists": [{
            "AuthorId": 3520,
            "AuthorName": "周杰伦",
            "Avatar": "https://example.invalid/artist.jpg"
        }]}}),
    )
    .await;
    mount_get(
        &server,
        "/v1/search/special",
        json!({"status": 1, "error_code": 0, "data": {"lists": [{
            "specialid": 672342,
            "specialname": "华语经典老歌",
            "nickname": "酷狗用户",
            "songcount": 100,
            "imgurl": "https://example.invalid/playlist.jpg"
        }]}}),
    )
    .await;
    mount_get(
        &server,
        "/v1/search/mv",
        json!({"status": 1, "error_code": 0, "data": {"lists": [{
            "MvID": "mv-1",
            "hash": "file-hash",
            "MvName": "晴天",
            "SingerName": "周杰伦",
            "Duration": 269,
            "Pic": "https://example.invalid/mv.jpg"
        }]}}),
    )
    .await;
    mount_get(
        &server,
        "/v1/search/lyric",
        json!({"status": 1, "error_code": 0, "data": {"lists": [{
            "FileHash": "a1",
            "SongName": "晴天",
            "SingerName": "周杰伦"
        }]}}),
    )
    .await;

    let platform = build_platform(&server, test_config(server.uri(), Some("user-token")));

    let albums = platform
        .search(&SearchQuery::new("叶惠美", SearchCategory::Album, 5))
        .await
        .unwrap();
    let SearchHit::Album(album) = &albums[0] else {
        panic!("应映射为 Album");
    };
    assert_eq!(album.album_id, "1");
    assert_eq!(album.title, "叶惠美");
    assert_eq!(album.song_count, Some(11));
    assert_eq!(album.artists[0].name, "周杰伦");
    assert_eq!(
        album.cover_url.as_deref(),
        Some("https://example.invalid/400.jpg")
    );

    let artists = platform
        .search(&SearchQuery::new("周杰伦", SearchCategory::Artist, 5))
        .await
        .unwrap();
    let SearchHit::Artist(artist) = &artists[0] else {
        panic!("应映射为 Artist");
    };
    assert_eq!(artist.artist_id, "3520");
    assert_eq!(artist.name, "周杰伦");
    assert_eq!(
        artist.cover_url.as_deref(),
        Some("https://example.invalid/artist.jpg")
    );

    let playlists = platform
        .search(&SearchQuery::new("华语", SearchCategory::Playlist, 5))
        .await
        .unwrap();
    let SearchHit::Playlist(playlist) = &playlists[0] else {
        panic!("应映射为 Playlist");
    };
    assert_eq!(playlist.playlist_id, "672342");
    assert_eq!(playlist.creator.as_deref(), Some("酷狗用户"));
    assert_eq!(playlist.track_count, Some(100));

    let mvs = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Mv, 5))
        .await
        .unwrap();
    let SearchHit::Mv(mv) = &mvs[0] else {
        panic!("应映射为 Mv");
    };
    assert_eq!(mv.mv_id, "mv-1");
    assert_eq!(mv.artists[0].name, "周杰伦");
    assert_eq!(mv.duration_secs, 269);
    assert_eq!(
        mv.cover_url.as_deref(),
        Some("https://example.invalid/mv.jpg")
    );

    let lyrics = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Lyric, 5))
        .await
        .unwrap();
    let SearchHit::Lyric(lyric) = &lyrics[0] else {
        panic!("应映射为 Lyric");
    };
    assert_eq!(lyric.song_id, "a1");
    assert_eq!(lyric.title, "晴天");
    assert_eq!(lyric.artists[0].name, "周杰伦");
}

#[tokio::test]
async fn search_artist_supports_grouped_info_shape() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/v1/search/author",
        json!({"status": 1, "error_code": 0, "data": {"info": [{
            "singer": [
                {"author_id": 3520, "author_name": "周杰伦"},
                {"author_id": 6073, "author_name": "Beyond"}
            ]
        }]}}),
    )
    .await;

    let platform = build_platform(&server, test_config(server.uri(), Some("user-token")));
    let artists = platform
        .search(&SearchQuery::new("周杰伦", SearchCategory::Artist, 5))
        .await
        .unwrap();
    assert_eq!(artists.len(), 2);
    let SearchHit::Artist(artist) = &artists[0] else {
        panic!("应映射为 Artist");
    };
    assert_eq!(artist.artist_id, "3520");
    assert_eq!(artist.name, "周杰伦");
}

#[tokio::test]
async fn search_error_codes_are_mapped() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/v2/search/song",
        json!({"status": 0, "error_code": 152, "error": "需要登录"}),
    )
    .await;
    let platform = build_platform(&server, test_config(server.uri(), None));
    let error = platform
        .search_signed(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .unwrap_err();
    assert!(matches!(error, PlatformError::Unauthorized { .. }));

    let server = MockServer::start().await;
    mount_get(
        &server,
        "/v2/search/song",
        json!({"status": 0, "error_code": 20028, "error": "请先通过验证"}),
    )
    .await;
    let platform = build_platform(&server, test_config(server.uri(), None));
    let error = platform
        .search_signed(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .unwrap_err();
    assert!(matches!(error, PlatformError::RiskControl { .. }));
}

#[tokio::test]
async fn signature_error_uses_config_error_and_keeps_server_message() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/v2/search/song",
        json!({
            "status": 0,
            "error_code": 20006,
            "error_msg": "err signature",
            "data": {"total": 0, "lists": []}
        }),
    )
    .await;
    let platform = build_platform(&server, test_config(server.uri(), None));
    let error = platform
        .search_signed(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .unwrap_err();

    match &error {
        PlatformError::Config { message, .. } => {
            assert!(message.contains("KUGOU_SIGN_SALT"));
            assert!(message.contains("KUGOU_DFID"));
            assert!(message.contains("err signature"));
        }
        other => panic!("签名错误应映射为 Config，实际 {other:?}"),
    }
    assert!(error.to_string().contains("配置错误"));

    let server = MockServer::start().await;
    mount_get(
        &server,
        "/v2/search/song",
        json!({
            "status": 0,
            "error_code": 20006,
            "error_msg": "need verify",
            "data": {"total": 0, "lists": []}
        }),
    )
    .await;
    let platform = build_platform(&server, test_config(server.uri(), None));
    let error = platform
        .search_signed(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .unwrap_err();
    match error {
        PlatformError::RiskControl { message, .. } => {
            assert!(message.contains("need verify"));
        }
        other => panic!("非签名 20006 应保持 RiskControl，实际 {other:?}"),
    }
}

#[tokio::test]
async fn ssa_header_or_body_maps_to_risk_control() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/search/song"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("ssa-code", "1")
                .set_body_json(json!({"status": 1, "error_code": 0, "data": {"lists": []}})),
        )
        .mount(&server)
        .await;
    let platform = build_platform(&server, test_config(server.uri(), None));
    let error = platform
        .search_signed(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .unwrap_err();
    assert!(matches!(error, PlatformError::RiskControl { .. }));

    let server = MockServer::start().await;
    mount_get(
        &server,
        "/v2/search/song",
        json!({"status": 1, "error_code": 0, "data": {"ssaCode": "abc", "lists": []}}),
    )
    .await;
    let platform = build_platform(&server, test_config(server.uri(), None));
    let error = platform
        .search_signed(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .unwrap_err();
    assert!(matches!(error, PlatformError::RiskControl { .. }));
}

#[tokio::test]
async fn probe_maps_free_vip_and_unavailable() {
    let server = MockServer::start().await;
    mount_post(
        &server,
        ENDPOINT_PRIVILEGE,
        json!({"status": 1, "error_code": 0, "data": [{
            "hash": "a1",
            "relate_goods": [{"quality": "128", "level": 2, "privilege": 0, "status": 1}]
        }]}),
    )
    .await;
    let config = test_config(server.uri(), Some("user-token"));
    let platform = build_platform(&server, config.clone());
    assert_eq!(
        platform.probe(&track("a1")).await.unwrap(),
        Availability::Playable
    );

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        header_value(&requests[0], "x-router").as_deref(),
        Some("media.store.kugou.com")
    );
    let body: Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(body["behavior"], "play");
    assert_eq!(body["resource"][0]["hash"], "a1");
    assert!(body["qualities"]
        .as_array()
        .unwrap()
        .iter()
        .any(|quality| quality.as_str() == Some("flac")));
    assert_signature(&requests[0], &config.sign_salt);

    let server = MockServer::start().await;
    mount_post(
        &server,
        ENDPOINT_PRIVILEGE,
        json!({"status": 1, "error_code": 0, "data": [{
            "relate_goods": [{"quality": "320", "privilege": 10, "status": 1}]
        }]}),
    )
    .await;
    mount_get(
        &server,
        ENDPOINT_URL,
        json!({"status": 1, "error_code": 0, "data": {"url": ""}}),
    )
    .await;
    let platform = build_platform(&server, test_config(server.uri(), Some("user-token")));
    assert!(matches!(
        platform.probe(&track("a1")).await.unwrap(),
        Availability::NeedsAccount { .. }
    ));

    let server = MockServer::start().await;
    mount_post(
        &server,
        ENDPOINT_PRIVILEGE,
        json!({"status": 1, "error_code": 0, "data": [{
            "relate_goods": [{"quality": "128", "privilege": 10, "status": 0, "fail_process": 31205}]
        }]}),
    )
    .await;
    let platform = build_platform(&server, test_config(server.uri(), None));
    let availability = platform.probe(&track("a1")).await.unwrap();
    assert!(matches!(availability, Availability::Unavailable { .. }));
}

#[tokio::test]
async fn probe_detects_preview_from_free_part_url() {
    let server = MockServer::start().await;
    mount_post(
        &server,
        ENDPOINT_PRIVILEGE,
        json!({"status": 1, "error_code": 0, "data": [{
            "relate_goods": [{"quality": "320", "privilege": 10, "status": 1}]
        }]}),
    )
    .await;
    Mock::given(method("GET"))
        .and(path(ENDPOINT_URL))
        .and(query_param("IsFreePart", "0"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"status": 1, "error_code": 0, "data": null})),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(ENDPOINT_URL))
        .and(query_param("IsFreePart", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": 1,
            "error_code": 0,
            "data": {
                "url": "https://example.invalid/preview.mp3",
                "timeLength": 30
            }
        })))
        .mount(&server)
        .await;

    let platform = build_platform(&server, test_config(server.uri(), Some("user-token")));
    assert_eq!(
        platform.probe(&track("a1")).await.unwrap(),
        Availability::Preview { seconds: 30 }
    );

    let requests = server.received_requests().await.unwrap();
    let url_request = requests
        .iter()
        .find(|request| {
            request.url.path() == ENDPOINT_URL
                && query_map(request).get("IsFreePart").map(String::as_str) == Some("1")
        })
        .expect("应请求试听取流接口");
    assert_eq!(
        query_map(url_request).get("IsFreePart").map(String::as_str),
        Some("1")
    );
}

#[tokio::test]
async fn probe_lite_free_listen_is_playable() {
    let server = MockServer::start().await;
    mount_post(
        &server,
        ENDPOINT_PRIVILEGE,
        json!({"status": 1, "error_code": 0, "data": [{
            "relate_goods": [{"quality": 128, "privilege": 10, "status": 1}]
        }]}),
    )
    .await;
    let platform = build_platform(&server, test_lite_config(server.uri(), Some("user-token")));
    assert_eq!(
        platform.probe(&track("a1")).await.unwrap(),
        Availability::Playable
    );
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
}

#[tokio::test]
async fn play_url_maps_url_and_signing_key() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        ENDPOINT_URL,
        json!({"status": 1, "error_code": 0, "data": {
            "url": ["https://example.invalid/a.flac", "https://example.invalid/b.flac"],
            "backup_url": "https://example.invalid/backup.flac",
            "ext": "flac",
            "bitrate": 999000
        }}),
    )
    .await;

    let config = test_config(server.uri(), Some("user-token"));
    let platform = build_platform(&server, config.clone());
    let play = platform
        .play_url(&track("A1B2"), Quality::Flac)
        .await
        .unwrap();
    assert_eq!(play.url, "https://example.invalid/a.flac");
    assert_eq!(play.quality, Quality::Flac);
    assert_eq!(play.expires_in, None);
    assert_eq!(play.referer.as_deref(), Some("https://www.kugou.com/"));
    assert_eq!(play.user_agent.as_deref(), Some("test-agent"));

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(
        header_value(request, "x-router").as_deref(),
        Some("trackercdn.kugou.com")
    );
    let params = query_map(request);
    assert_eq!(params.get("hash").map(String::as_str), Some("a1b2"));
    assert_eq!(params.get("quality").map(String::as_str), Some("flac"));
    assert_eq!(params.get("IsFreePart").map(String::as_str), Some("0"));
    assert_eq!(params.get("page_id").map(String::as_str), Some("151369488"));
    assert_eq!(params.get("pid").map(String::as_str), Some("2"));
    assert_eq!(
        params.get("ppage_id").map(String::as_str),
        Some("463467626,350369493,788954147")
    );
    assert_eq!(params.get("clientver").map(String::as_str), Some("11430"));
    let expected_key = sign_key(
        "a1b2",
        &config.appid,
        &config.device.mid,
        "42",
        &config.url_key_salt,
    );
    assert_eq!(
        params.get("key").map(String::as_str),
        Some(expected_key.as_str())
    );
    assert_signature(request, &config.sign_salt);
}

#[tokio::test]
async fn play_url_reports_actual_quality_instead_of_requested() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        ENDPOINT_URL,
        json!({"status": 1, "error_code": 0, "data": {
            "url": "https://example.invalid/actual.mp3",
            "ext": "mp3",
            "bitrate": 128000
        }}),
    )
    .await;

    let platform = build_platform(&server, test_config(server.uri(), Some("user-token")));
    let play = platform
        .play_url(&track("a1"), Quality::Flac)
        .await
        .unwrap();
    assert_eq!(play.quality, Quality::Low128);
}

#[tokio::test]
async fn play_url_empty_response_retries_free_part_and_fails() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        ENDPOINT_URL,
        json!({"status": 1, "error_code": 0, "data": {"url": ""}}),
    )
    .await;
    let platform = build_platform(&server, test_config(server.uri(), Some("user-token")));
    let error = platform
        .play_url_signed(&track("a1"), Quality::High320)
        .await
        .unwrap_err();
    assert!(matches!(error, PlatformError::Unavailable { .. }));

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        query_map(&requests[0])
            .get("IsFreePart")
            .map(String::as_str),
        Some("0")
    );
    assert_eq!(
        query_map(&requests[1])
            .get("IsFreePart")
            .map(String::as_str),
        Some("1")
    );
}

#[tokio::test]
async fn url_error_codes_and_http_status_are_mapped() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        ENDPOINT_URL,
        json!({"status": 0, "error_code": 20030, "error": "play limite count"}),
    )
    .await;
    let platform = build_platform(&server, test_config(server.uri(), None));
    let error = platform
        .play_url_signed(&track("a1"), Quality::Low128)
        .await
        .unwrap_err();
    assert!(matches!(error, PlatformError::Unavailable { .. }));

    let server = MockServer::start().await;
    mount_get(
        &server,
        ENDPOINT_URL,
        json!({"status": 0, "error_code": 20006, "error": "need verify"}),
    )
    .await;
    let platform = build_platform(&server, test_config(server.uri(), None));
    let error = platform
        .play_url_signed(&track("a1"), Quality::Low128)
        .await
        .unwrap_err();
    assert!(matches!(error, PlatformError::RiskControl { .. }));

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(ENDPOINT_URL))
        .respond_with(ResponseTemplate::new(403))
        .mount(&server)
        .await;
    let platform = build_platform(&server, test_config(server.uri(), None));
    let error = platform
        .play_url_signed(&track("a1"), Quality::Low128)
        .await
        .unwrap_err();
    assert!(matches!(error, PlatformError::RiskControl { .. }));
}

#[test]
fn quality_mapping_avoids_unsupported_tiers() {
    assert_eq!(quality_param(Quality::Low128), "128");
    assert_eq!(quality_param(Quality::High320), "320");
    assert_eq!(quality_param(Quality::Flac), "flac");
    assert_eq!(quality_param(Quality::Flac24Bit), "flac");
    assert_eq!(quality_param(Quality::HiRes), "high");
}

#[test]
fn config_debug_redacts_secrets() {
    let mut config = test_config("https://example.invalid", Some("access-token"));
    config.vip_token = Some("vip-token".into());
    let debug = format!("{config:?}");
    assert!(!debug.contains("access-token"));
    assert!(!debug.contains("vip-token"));
    assert!(!debug.contains("test-sign-salt"));
    assert!(!debug.contains("test-url-key-salt"));
    assert!(!debug.contains("test-dfid"));
    assert!(debug.contains("<redacted>"));
}

#[tokio::test]
async fn status_is_local_and_reports_vip() {
    let platform = build_platform(
        &MockServer::start().await,
        test_config("https://example.invalid", None),
    );
    assert_eq!(platform.status().await.unwrap(), PlatformStatus::LoggedOut);

    let mut config = test_config("https://example.invalid", Some("token"));
    config.vip_type = Some("1".into());
    let platform = build_platform(&MockServer::start().await, config);
    assert_eq!(
        platform.status().await.unwrap(),
        PlatformStatus::LoggedIn {
            account: "测试用户".into(),
            vip: true
        }
    );
}
