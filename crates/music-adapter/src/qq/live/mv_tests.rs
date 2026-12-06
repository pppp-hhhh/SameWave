//! QQ MV 详情与取流的离线 fixture 测试。所有请求发往 wiremock。

use super::config::QqLiveConfig;
use super::mv;
use super::QqLivePlatform;
use crate::qq::auth::QqAuth;
use music_core::{Platform, PlatformError};
use serde_json::{json, Value};
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const API_PATH: &str = "/cgi-bin/musicu.fcg";
const VID: &str = "t0032kwa29w";

fn auth(logged_in: bool) -> QqAuth {
    if logged_in {
        QqAuth::from_cookie("uin=o123456; qm_keyst=fake-key; skey=fake-skey; guid=test-guid")
    } else {
        QqAuth::default()
    }
}

fn platform(server: &MockServer, logged_in: bool) -> QqLivePlatform {
    let endpoint = format!("{}{}", server.uri(), API_PATH);
    QqLivePlatform::new(QqLiveConfig::new(endpoint, auth(logged_in), false))
        .expect("QQ live 平台应可初始化")
}

fn detail_body() -> Value {
    json!({
        "code": 0,
        "mvinfo": {
            "code": 0,
            "data": {
                (VID): {
                    "vid": VID,
                    "sid": 1568937,
                    "name": "晴天",
                    "cover_pic": "http://y.gtimg.cn/music/photo/mv.jpg",
                    "duration": 231,
                    "playcnt": 75_377_739,
                    "pubdate": 1_568_563_200,
                    "desc": "周杰伦经典 MV",
                    "singers": [
                        { "mid": "singer-mid", "name": "周杰伦" },
                        { "mid": "singer-mid-2", "name": "五月天阿信" }
                    ]
                }
            }
        }
    })
}

fn stream(filetype: u32, code: u32, size: u64) -> Value {
    let freeflow = if code == 0 {
        json!([format!(
            "https://cdn.example/mv/{filetype}.mp4?fname=f{filetype}.mp4"
        )])
    } else {
        json!([])
    };
    let url = if code == 0 {
        json!(["https://cdn.example/"])
    } else {
        json!([])
    };
    json!({
        "filetype": filetype,
        "format": 264,
        "code": code,
        "fileSize": size,
        "expire": 86_400,
        "freeflow_url": freeflow,
        "comm_url": [],
        "url": url,
        "vkey": ""
    })
}

fn url_body(streams: Vec<Value>) -> Value {
    json!({
        "code": 0,
        "getMvUrl": {
            "code": 0,
            "data": {
                (VID): {
                    "duration": 231,
                    "mp4": streams
                }
            }
        }
    })
}

async fn mount_detail(server: &MockServer, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "mvinfo": { "module": mv::DETAIL_MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_url(server: &MockServer, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "getMvUrl": { "module": mv::URL_MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

fn request_json(request: &Request) -> Value {
    serde_json::from_slice(&request.body).expect("请求体应是 JSON")
}

#[tokio::test]
async fn mv_detail_maps_metadata_and_available_qualities() {
    let server = MockServer::start().await;
    mount_detail(&server, detail_body()).await;
    mount_url(
        &server,
        url_body(vec![
            stream(10, 10, 0),
            stream(10, 0, 9_907_393),
            stream(20, 0, 17_474_470),
            stream(30, 0, 27_079_994),
            stream(40, 1000, 0),
        ]),
    )
    .await;
    let platform = platform(&server, false);
    assert!(platform.capabilities().mv_detail);

    let detail = platform.mv_detail(VID).await.expect("MV 详情应成功");
    assert_eq!(detail.mv.source, crate::qq::ID);
    assert_eq!(detail.mv.mv_id, VID);
    assert_eq!(detail.mv.title, "晴天");
    assert_eq!(detail.mv.artists[0].name, "周杰伦");
    assert_eq!(detail.mv.artists[1].name, "五月天阿信");
    assert_eq!(
        detail.mv.cover_url.as_deref(),
        Some("https://y.gtimg.cn/music/photo/mv.jpg")
    );
    assert_eq!(detail.mv.duration_secs, 231);
    assert_eq!(detail.description.as_deref(), Some("周杰伦经典 MV"));
    assert_eq!(detail.publish_date.as_deref(), Some("2019-09-16"));
    assert_eq!(detail.play_count, Some(75_377_739));
    assert_eq!(detail.subscribed_count, None);
    assert_eq!(detail.share_count, None);
    assert_eq!(detail.comment_count, None);
    assert_eq!(
        detail
            .qualities
            .iter()
            .map(|quality| quality.br)
            .collect::<Vec<_>>(),
        vec![360, 480, 720]
    );
    assert_eq!(detail.qualities[2].size, Some(27_079_994));

    let requests = server.received_requests().await.unwrap();
    let detail_request = requests
        .iter()
        .map(request_json)
        .find(|body| body.get("mvinfo").is_some())
        .unwrap();
    assert_eq!(detail_request["mvinfo"]["param"]["vidlist"][0], VID);
    assert!(detail_request["mvinfo"]["param"]["required"]
        .as_array()
        .is_some_and(|fields| fields.iter().any(|field| field == "cover_pic")));
}

#[tokio::test]
async fn mv_play_url_selects_requested_quality_and_prefers_freeflow_url() {
    let server = MockServer::start().await;
    mount_url(
        &server,
        url_body(vec![
            stream(10, 0, 9_907_393),
            stream(20, 0, 17_474_470),
            stream(30, 0, 27_079_994),
        ]),
    )
    .await;
    let platform = platform(&server, false);

    let play = platform
        .mv_play_url(VID, 720)
        .await
        .expect("720P MV 应可取流");
    assert_eq!(play.br, 720);
    assert_eq!(play.size, Some(27_079_994));
    assert_eq!(play.expires_in, Some(86_400));
    assert_eq!(play.referer.as_deref(), Some("https://y.qq.com/"));
    assert!(play.user_agent.as_deref().is_some_and(|ua| !ua.is_empty()));
    assert!(play.url.contains("30.mp4"));
    assert!(!play.url.ends_with("cdn.example/"));

    let requests = server.received_requests().await.unwrap();
    let body = requests
        .iter()
        .map(request_json)
        .find(|body| body.get("getMvUrl").is_some())
        .unwrap();
    assert_eq!(body["getMvUrl"]["module"], "gosrf.Stream.MvUrlProxy");
    assert_eq!(body["getMvUrl"]["param"]["request_typet"], 10_001);
    assert_eq!(body["getMvUrl"]["param"]["addrtype"], 3);
    assert_eq!(body["getMvUrl"]["param"]["format"], 264);
}

#[tokio::test]
async fn mv_play_url_falls_back_to_highest_when_requested_tier_is_missing() {
    let server = MockServer::start().await;
    mount_url(
        &server,
        url_body(vec![stream(20, 0, 17_474_470), stream(30, 0, 27_079_994)]),
    )
    .await;
    let platform = platform(&server, false);
    let play = platform
        .mv_play_url(VID, 1080)
        .await
        .expect("缺少 1080P 时应回退最高可用档");
    assert_eq!(play.br, 720);
    assert!(play.url.contains("30.mp4"));
}

#[tokio::test]
async fn mv_play_url_falls_back_to_full_comm_url_when_url_is_only_a_base() {
    let server = MockServer::start().await;
    let mut item = stream(30, 0, 27_079_994);
    item["freeflow_url"] = json!([]);
    item["url"] = json!(["https://cdn.example/"]);
    item["comm_url"] = json!(["https://cdn.example/mv/720.mp4"]);
    mount_url(&server, url_body(vec![item])).await;
    let platform = platform(&server, false);
    let play = platform.mv_play_url(VID, 720).await.unwrap();
    assert_eq!(play.br, 720);
    assert!(play.url.ends_with("720.mp4"));
}

#[tokio::test]
async fn mv_play_url_requires_login_when_all_tiers_are_unauthorized() {
    let server = MockServer::start().await;
    mount_url(
        &server,
        url_body(vec![stream(40, 1000, 0), stream(60, 1000, 0)]),
    )
    .await;
    let platform = platform(&server, false);
    let error = platform.mv_play_url(VID, 1080).await.unwrap_err();
    assert!(matches!(error, PlatformError::Unauthorized { .. }));
}

#[tokio::test]
async fn mv_play_url_reports_unavailable_for_logged_in_account_without_tiers() {
    let server = MockServer::start().await;
    mount_url(
        &server,
        url_body(vec![stream(40, 1000, 0), stream(60, 1000, 0)]),
    )
    .await;
    let platform = platform(&server, true);
    let error = platform.mv_play_url(VID, 1080).await.unwrap_err();
    assert!(matches!(error, PlatformError::Unavailable { .. }));
}

#[tokio::test]
async fn mv_detail_rejects_unknown_vid() {
    let server = MockServer::start().await;
    mount_detail(
        &server,
        json!({
            "code": 0,
            "mvinfo": { "code": 0, "data": {} }
        }),
    )
    .await;
    let platform = platform(&server, false);
    let error = platform.mv_detail("missing-vid").await.unwrap_err();
    assert!(matches!(error, PlatformError::BadResponse { .. }));
}

#[tokio::test]
async fn mv_detail_keeps_metadata_when_all_stream_tiers_are_unavailable() {
    let server = MockServer::start().await;
    mount_detail(&server, detail_body()).await;
    mount_url(&server, url_body(vec![stream(40, 1000, 0)])).await;
    let platform = platform(&server, false);
    let detail = platform
        .mv_detail(VID)
        .await
        .expect("取流无权限时详情仍应可用");
    assert_eq!(detail.mv.title, "晴天");
    assert!(detail.qualities.is_empty());
}

#[tokio::test]
async fn mv_play_url_rejects_empty_response_data() {
    let server = MockServer::start().await;
    mount_url(
        &server,
        json!({
            "code": 0,
            "getMvUrl": { "code": 0, "data": {} }
        }),
    )
    .await;
    let platform = platform(&server, false);
    let error = platform.mv_play_url(VID, 0).await.unwrap_err();
    assert!(matches!(error, PlatformError::BadResponse { .. }));
}
