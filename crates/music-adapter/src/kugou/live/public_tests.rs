//! 酷狗公开接口的本地 wiremock 测试。不会访问真实酷狗。

use super::test_support::{public_test_config, test_config};
use super::KugouLivePlatform;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use music_core::{
    Artist, Availability, Platform, PlatformError, Quality, SearchCategory, SearchHit, SearchQuery,
    Track,
};
use serde_json::{json, Value};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn mount_get(server: &MockServer, endpoint: &str, body: Value) {
    Mock::given(method("GET"))
        .and(path(endpoint))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

fn build_platform(server: &MockServer) -> KugouLivePlatform {
    let config = public_test_config(server.uri(), None);
    assert!(!config.signed_gateway_ready());
    KugouLivePlatform::new(config).expect("公开接口平台应可初始化")
}

fn track(hash: &str, duration_secs: u32) -> Track {
    Track {
        source: music_core::PlatformId::Kugou,
        source_id: hash.into(),
        title: "晴天".into(),
        artists: vec![Artist::new("周杰伦")],
        album: Some("叶惠美".into()),
        album_id: None,
        duration_secs,
        cover_url: None,
        credits: Default::default(),
    }
}

#[tokio::test]
async fn public_search_maps_song_and_accepts_artist_array() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/api/v3/search/song",
        json!({
            "status": 1,
            "errcode": 0,
            "data": {
                "total": 1,
                "info": [{
                    "hash": "A1B2C3D4",
                    "songname": "晴天",
                    "singername": "周杰伦",
                    "album_name": "叶惠美",
                    "duration": 269,
                    "trans_param": {
                        "union_cover": "http://example.invalid/{size}.jpg"
                    }
                }]
            }
        }),
    )
    .await;
    mount_get(
        &server,
        "/api/v3/search/singer",
        json!({
            "status": 1,
            "errcode": 0,
            "data": [{"singerid": 3520, "singername": "周杰伦"}]
        }),
    )
    .await;

    let platform = build_platform(&server);
    let hits = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .expect("公开单曲搜索应成功");
    let SearchHit::Track(track) = &hits[0] else {
        panic!("应映射为 Track");
    };
    assert_eq!(track.source_id, "a1b2c3d4");
    assert_eq!(track.title, "晴天");
    assert_eq!(track.artists[0].name, "周杰伦");
    assert_eq!(track.duration_secs, 269);
    assert_eq!(
        track.cover_url.as_deref(),
        Some("http://example.invalid/400.jpg")
    );

    let artists = platform
        .search(&SearchQuery::new("周杰伦", SearchCategory::Artist, 5))
        .await
        .expect("公开歌手搜索应成功");
    let SearchHit::Artist(artist) = &artists[0] else {
        panic!("应映射为 Artist");
    };
    assert_eq!(artist.artist_id, "3520");
    assert_eq!(artist.name, "周杰伦");

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    let params = requests[0]
        .url
        .query_pairs()
        .into_owned()
        .collect::<std::collections::HashMap<_, _>>();
    assert_eq!(params.get("format").map(String::as_str), Some("json"));
    assert_eq!(params.get("keyword").map(String::as_str), Some("晴天"));
    assert_eq!(params.get("pagesize").map(String::as_str), Some("5"));
    assert!(requests[0].headers.get("cookie").is_none());
}

#[tokio::test]
async fn public_lyric_search_and_download_decode_lrc() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/search",
        json!({
            "status": 200,
            "errcode": 200,
            "errmsg": "OK",
            "candidates": [{
                "id": "829295110",
                "accesskey": "test-access-key",
                "singer": "周杰伦",
                "song": "晴天",
                "duration": 269000
            }]
        }),
    )
    .await;
    let lrc = "[00:01.00]开始\n[00:02.50]结束";
    mount_get(
        &server,
        "/download",
        json!({
            "status": 200,
            "error_code": 0,
            "content": STANDARD.encode(lrc)
        }),
    )
    .await;

    let platform = build_platform(&server);
    let hits = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Lyric, 5))
        .await
        .expect("歌词分类搜索应成功");
    let SearchHit::Lyric(hit) = &hits[0] else {
        panic!("应映射为 LyricHit");
    };
    assert_eq!(hit.song_id, "829295110");
    assert_eq!(hit.artists[0].name, "周杰伦");

    let lyric = platform
        .lyric(&track("a1", 269))
        .await
        .expect("歌词正文应成功");
    assert_eq!(lyric.lines.len(), 2);
    assert_eq!(lyric.lines[0].time_ms, 1000);
    assert_eq!(lyric.lines[1].text, "结束");
}

#[tokio::test]
async fn public_song_info_maps_free_paid_and_preview() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/app/i/getSongInfo.php",
        json!({
            "status": 1,
            "errcode": 0,
            "url": "https://example.invalid/free.mp3",
            "backup_url": ["https://example.invalid/backup.mp3"],
            "extName": "mp3",
            "bitRate": 128,
            "timeLength": 269,
            "privilege": 0,
            "pay_type": 0
        }),
    )
    .await;
    let platform = build_platform(&server);
    let play = platform
        .play_url(&track("a1", 269), Quality::Flac)
        .await
        .expect("免费曲应可取得直链");
    assert_eq!(play.url, "https://example.invalid/free.mp3");
    assert_eq!(play.quality, Quality::Low128);
    assert_eq!(
        platform.probe(&track("a1", 269)).await.unwrap(),
        Availability::Playable
    );

    let server = MockServer::start().await;
    mount_get(
        &server,
        "/app/i/getSongInfo.php",
        json!({
            "status": 0,
            "errcode": 0,
            "error": "需要付费",
            "url": "",
            "backup_url": {},
            "privilege": 10,
            "pay_type": 3,
            "fail_process": 12
        }),
    )
    .await;
    let platform = build_platform(&server);
    assert!(matches!(
        platform.probe(&track("a1", 269)).await.unwrap(),
        Availability::NeedsAccount { .. }
    ));
    let error = platform
        .play_url(&track("a1", 269), Quality::Flac)
        .await
        .unwrap_err();
    assert!(matches!(error, PlatformError::Unauthorized { .. }));

    let server = MockServer::start().await;
    mount_get(
        &server,
        "/app/i/getSongInfo.php",
        json!({
            "status": 1,
            "errcode": 0,
            "url": "https://example.invalid/preview.mp3",
            "extName": "mp3",
            "bitRate": 128,
            "timeLength": 30,
            "privilege": 0,
            "pay_type": 0
        }),
    )
    .await;
    let platform = build_platform(&server);
    assert_eq!(
        platform.probe(&track("a1", 269)).await.unwrap(),
        Availability::Preview { seconds: 30 }
    );
}

#[tokio::test]
async fn public_search_limit_zero_returns_empty_without_request() {
    let server = MockServer::start().await;
    let platform = build_platform(&server);
    let hits = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Song, 0))
        .await
        .expect("limit=0 应直接返回空结果");
    assert!(hits.is_empty());
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn public_empty_url_without_payment_is_unavailable() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/app/i/getSongInfo.php",
        json!({
            "status": 0,
            "errcode": 0,
            "error": "歌曲不存在",
            "url": "",
            "privilege": 0,
            "pay_type": 0
        }),
    )
    .await;
    let platform = build_platform(&server);
    assert!(matches!(
        platform.probe(&track("a1", 269)).await.unwrap(),
        Availability::Unavailable { .. }
    ));
    let error = platform
        .play_url(&track("a1", 269), Quality::Low128)
        .await
        .unwrap_err();
    assert!(matches!(error, PlatformError::Unavailable { .. }));
}

#[tokio::test]
async fn signed_ssa_search_falls_back_to_public() {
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
    mount_get(
        &server,
        "/api/v3/search/song",
        json!({
            "status": 1,
            "errcode": 0,
            "data": {
                "total": 1,
                "info": [{
                    "hash": "A1B2C3D4",
                    "songname": "晴天",
                    "singername": "周杰伦",
                    "duration": 269
                }]
            }
        }),
    )
    .await;

    let platform = KugouLivePlatform::new(test_config(server.uri(), None)).unwrap();
    let hits = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Song, 5))
        .await
        .expect("签名通道触发 SSA 后应回退公开接口");
    assert_eq!(hits.len(), 1);
    let SearchHit::Track(track) = &hits[0] else {
        panic!("应映射为 Track");
    };
    assert_eq!(track.source_id, "a1b2c3d4");
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn signed_ssa_probe_and_play_fall_back_to_public() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v2/get_res_privilege/lite"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("ssa-code", "1")
                .set_body_json(json!({"status": 1, "error_code": 0, "data": []})),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v5/url"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("ssa-code", "1")
                .set_body_json(json!({"status": 1, "error_code": 0, "data": {}})),
        )
        .mount(&server)
        .await;
    mount_get(
        &server,
        "/app/i/getSongInfo.php",
        json!({
            "status": 1,
            "errcode": 0,
            "url": "https://example.invalid/free.mp3",
            "extName": "mp3",
            "bitRate": 128,
            "timeLength": 269,
            "privilege": 0,
            "pay_type": 0
        }),
    )
    .await;

    let platform = KugouLivePlatform::new(test_config(server.uri(), None)).unwrap();
    assert_eq!(
        platform.probe(&track("a1", 269)).await.unwrap(),
        Availability::Playable
    );
    let play = platform
        .play_url(&track("a1", 269), Quality::Low128)
        .await
        .expect("签名通道触发 SSA 后应回退公开取流");
    assert_eq!(play.url, "https://example.invalid/free.mp3");
}
