//! QQ 评论写操作的离线测试。所有写请求都发往 wiremock，不触碰真实账号。

use super::comment;
use super::config::QqLiveConfig;
use super::QqLivePlatform;
use crate::qq::auth::QqAuth;
use music_core::PlatformError;
use serde_json::json;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const COMMENT_PATH: &str = "/comment";
const PRAISE_PATH: &str = "/praise";
const SONG_ID: i64 = 42;

fn auth(logged_in: bool) -> QqAuth {
    if logged_in {
        QqAuth::from_cookie("uin=o123456; qm_keyst=fake-key; skey=fake-skey")
    } else {
        QqAuth::default()
    }
}

fn platform(server: &MockServer, logged_in: bool) -> QqLivePlatform {
    let config = QqLiveConfig::new(
        format!("{}/cgi-bin/musicu.fcg", server.uri()),
        auth(logged_in),
        false,
    )
    .with_comment_endpoints(
        format!("{}{COMMENT_PATH}", server.uri()),
        format!("{}{PRAISE_PATH}", server.uri()),
    );
    QqLivePlatform::new(config).expect("QQ live 平台应可初始化")
}

#[tokio::test]
async fn add_requires_login_before_sending_request() {
    let server = MockServer::start().await;
    let platform = platform(&server, false);

    let error = comment::add(&platform.client, SONG_ID, "好听")
        .await
        .expect_err("匿名不应发起写请求");
    assert!(matches!(error, PlatformError::Unauthorized { .. }));
    assert!(server
        .received_requests()
        .await
        .unwrap_or_default()
        .is_empty());
}

#[tokio::test]
async fn add_posts_content_and_returns_new_comment_id() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(COMMENT_PATH))
        .and(query_param("cmd", comment::CMD_ADD))
        .and(query_param("biztype", "1"))
        .and(query_param("topid", SONG_ID.to_string()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "newcommentid": "90001"
        })))
        .mount(&server)
        .await;
    let platform = platform(&server, true);

    let id = comment::add(&platform.client, SONG_ID, "  好听  ")
        .await
        .expect("发表评论应成功");
    assert_eq!(id, "90001");

    let request = server
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .next()
        .expect("应发出一次评论请求");
    let query: Vec<(String, String)> = request.url.query_pairs().into_owned().collect();
    assert!(query
        .iter()
        .any(|(key, value)| key == "content" && value == "好听"));
    assert!(query.iter().any(|(key, _)| key == "g_tk"));
    assert!(query.iter().any(|(key, _)| key == "loginUin"));
}

#[tokio::test]
async fn add_maps_login_required_code_to_unauthorized() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(COMMENT_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 1000,
            "msg": "未登录"
        })))
        .mount(&server)
        .await;
    let platform = platform(&server, true);

    let error = comment::add(&platform.client, SONG_ID, "好听")
        .await
        .expect_err("code=1000 应映射为未登录");
    assert!(matches!(error, PlatformError::Unauthorized { .. }));
}

#[tokio::test]
async fn add_rejects_empty_or_oversized_content_without_request() {
    let server = MockServer::start().await;
    let platform = platform(&server, true);

    assert!(comment::add(&platform.client, SONG_ID, "   ")
        .await
        .is_err());
    let oversized = "好".repeat(comment::MAX_CONTENT_CHARS + 1);
    assert!(comment::add(&platform.client, SONG_ID, &oversized)
        .await
        .is_err());
    assert!(server
        .received_requests()
        .await
        .unwrap_or_default()
        .is_empty());
}

#[tokio::test]
async fn delete_uses_cmd_three_and_numeric_comment_id() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(COMMENT_PATH))
        .and(query_param("cmd", comment::CMD_DELETE))
        .and(query_param("commentid", "90001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "code": 0 })))
        .mount(&server)
        .await;
    let platform = platform(&server, true);

    comment::delete(&platform.client, "90001")
        .await
        .expect("删除评论应成功");
}

#[tokio::test]
async fn delete_maps_business_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(COMMENT_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 2001,
            "msg": "评论不存在"
        })))
        .mount(&server)
        .await;
    let platform = platform(&server, true);

    let error = comment::delete(&platform.client, "90001")
        .await
        .expect_err("业务错误应显式返回");
    assert!(matches!(error, PlatformError::RiskControl { .. }));
}

#[tokio::test]
async fn like_and_unlike_switch_cmd_and_use_praise_endpoint() {
    for (liked, cmd) in [(true, comment::CMD_LIKE), (false, comment::CMD_UNLIKE)] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(PRAISE_PATH))
            .and(query_param("cmd", cmd))
            .and(query_param("commentid", "90001"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "code": 0 })))
            .mount(&server)
            .await;
        let platform = platform(&server, true);
        comment::set_liked(&platform.client, "90001", liked)
            .await
            .expect("点赞/取消赞应成功");
    }
}
