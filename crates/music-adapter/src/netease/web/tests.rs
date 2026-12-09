//! 网页版接入的本地 wiremock 测试。

use super::cookie::CookieJar;
use super::login::{self, QrPoll, QrSession};
use super::{NeteaseWebConfig, NeteaseWebPlatform};
use music_core::{
    Availability, CommentSort, Platform, PlatformStatus, Quality, SearchCategory, SearchHit,
    SearchQuery,
};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use wiremock::matchers::{body_string_contains, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

static TEMP_ID: AtomicU64 = AtomicU64::new(0);

fn config(server: &MockServer, cookie_file: Option<PathBuf>) -> NeteaseWebConfig {
    NeteaseWebConfig::new(server.uri(), cookie_file).with_login_api_base_url(server.uri())
}

fn temp_cookie_file(tag: &str) -> PathBuf {
    let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir()
        .join(format!("music-player-{tag}-{}-{id}", std::process::id()))
        .join("cookie.json")
}

#[tokio::test]
async fn anonymous_search_returns_web_results() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/cloudsearch/pc"))
        .and(header("referer", "https://music.163.com/"))
        .and(header("origin", "https://music.163.com"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "result": {
                "songs": [{
                    "id": 422104138,
                    "name": "后来的我们",
                    "ar": [{"name": "五月天"}],
                    "al": {"name": "自传", "picUrl": "https://example.invalid/cover.jpg"},
                    "dt": 346282
                }],
                "songCount": 1
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let hits = platform
        .search(&SearchQuery::new("五月天", SearchCategory::Song, 3))
        .await
        .unwrap();

    match &hits[0] {
        SearchHit::Track(track) => {
            assert_eq!(track.source_id, "422104138");
            assert_eq!(track.artist_names(), "五月天");
            assert_eq!(track.album.as_deref(), Some("自传"));
            assert_eq!(track.duration_secs, 346);
        }
        other => panic!("应为单曲结果，实际: {other:?}"),
    }
}

#[tokio::test]
async fn anonymous_suggestions_flatten_grouped_web_result() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/search/suggest/web"))
        .and(header("referer", "https://music.163.com/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "result": {
                "order": ["songs", "artists", "albums", "playlists"],
                "songs": [{
                    "name": "晴天",
                    "artists": [{"name": "周杰伦"}]
                }],
                "artists": [{"name": "晴天"}],
                "albums": [{"name": "叶惠美"}],
                "playlists": [{"name": "周杰伦精选"}]
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let suggestions = platform.search_suggestions("晴天", 6).await.unwrap();
    assert_eq!(
        suggestions,
        vec!["晴天 周杰伦", "晴天", "叶惠美", "周杰伦精选"]
    );
}

#[tokio::test]
async fn search_retries_after_rate_limit() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/cloudsearch/pc"))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/cloudsearch/pc"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "result": {
                "songs": [{
                    "id": 1,
                    "name": "晴天",
                    "ar": [{"name": "周杰伦"}],
                    "al": {"name": "叶惠美"},
                    "dt": 269000
                }],
                "songCount": 1
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let hits = platform
        .search(&SearchQuery::new("晴天", SearchCategory::Song, 3))
        .await
        .expect("限流退避后应返回结果");
    assert_eq!(hits.len(), 1);
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn playlist_search_uses_type_1000_and_offset() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/cloudsearch/pc"))
        .and(body_string_contains("s=Mayday"))
        .and(body_string_contains("type=1000"))
        .and(body_string_contains("limit=3"))
        .and(body_string_contains("offset=10"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "result": {
                "playlists": [{
                    "id": 3778678,
                    "name": "五月天精选",
                    "coverImgUrl": "https://example.invalid/list.jpg",
                    "creator": {"nickname": "测试用户"},
                    "trackCount": 30
                }],
                "playlistCount": 1
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let playlists = platform.search_playlists("Mayday", 3, 10).await.unwrap();
    assert_eq!(playlists.len(), 1);
    assert_eq!(playlists[0].playlist_id, "3778678");
    assert_eq!(playlists[0].title, "五月天精选");
    assert_eq!(playlists[0].creator.as_deref(), Some("测试用户"));
    assert_eq!(playlists[0].track_count, Some(30));
}

#[tokio::test]
async fn status_maps_account_and_missing_cookie() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/nuser/account/get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "account": {"id": 123, "nickname": "测试用户", "vipType": 11},
            "profile": {"nickname": "测试用户", "vipType": 11}
        })))
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    assert_eq!(
        platform.status().await.unwrap(),
        PlatformStatus::LoggedIn {
            account: "测试用户".into(),
            vip: true
        }
    );

    let server2 = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/nuser/account/get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "account": null,
            "profile": null
        })))
        .mount(&server2)
        .await;
    let stale =
        NeteaseWebPlatform::new(config(&server2, None).with_initial_cookie("MUSIC_U=x")).unwrap();
    assert_eq!(stale.status().await.unwrap(), PlatformStatus::Expired);
    let _ = stale;
}

#[tokio::test]
async fn qr_poll_state_machine_and_cookie_persistence() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/login/qrcode/unikey"))
        .and(body_string_contains("type=3"))
        .and(header("user-agent", "NeteaseMusicDesktop/3.0.18"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "unikey": "key-123"
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/login/qrcode/client/login"))
        .and(body_string_contains("key=wait"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 801,
            "message": "等待扫码"
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/login/qrcode/client/login"))
        .and(body_string_contains("key=scan"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 802,
            "message": "已扫码"
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/login/qrcode/client/login"))
        .and(body_string_contains("key=ok"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("Set-Cookie", "MUSIC_U=secret; Path=/; HttpOnly")
                .set_body_json(json!({
                    "code": 803,
                    "message": "授权成功",
                    "cookie": "__csrf=token"
                })),
        )
        .mount(&server)
        .await;

    let path = temp_cookie_file("qr");
    let _ = std::fs::remove_file(&path);
    let platform = NeteaseWebPlatform::new(config(&server, Some(path.clone()))).unwrap();
    let session = login::start(&platform.client).await.unwrap();
    assert_eq!(session.key, "key-123");
    assert!(session.qr_url.ends_with("codekey=key-123"));

    let waiting = QrSession {
        qr_url: String::new(),
        key: "wait".into(),
    };
    assert_eq!(
        login::poll(&platform.client, &waiting).await.unwrap(),
        QrPoll::Waiting
    );
    let scanned = QrSession {
        qr_url: String::new(),
        key: "scan".into(),
    };
    assert_eq!(
        login::poll(&platform.client, &scanned).await.unwrap(),
        QrPoll::Scanned
    );
    let confirmed = QrSession {
        qr_url: String::new(),
        key: "ok".into(),
    };
    assert_eq!(
        login::poll(&platform.client, &confirmed).await.unwrap(),
        QrPoll::Confirmed
    );
    assert!(platform.client.is_logged_in());
    platform.client.save_cookies().unwrap();

    let loaded = CookieJar::load(&path).unwrap();
    assert!(loaded.is_logged_in());
    assert_eq!(loaded.get("__csrf"), Some("token"));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[tokio::test]
async fn initial_cookie_is_authoritative_over_saved_file() {
    let server = MockServer::start().await;
    let path = temp_cookie_file("initial-cookie");
    let mut saved = CookieJar::default();
    saved.merge_header("MUSIC_U=old; __csrf=old; NMTID=old");
    saved.save(&path).expect("旧 Cookie 文件应可写入");

    let platform = NeteaseWebPlatform::new(
        config(&server, Some(path.clone())).with_initial_cookie("MUSIC_U=new"),
    )
    .expect("平台应可构造");
    assert_eq!(platform.cookie_count(), 1, "导入 Cookie 不应与旧文件合并");

    let _ = std::fs::remove_dir_all(path.parent().expect("应有父目录"));
}

#[tokio::test]
async fn confirmed_without_music_u_is_rejected() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/login/qrcode/client/login"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 803,
            "message": "授权成功"
        })))
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let session = QrSession {
        qr_url: String::new(),
        key: "ok".into(),
    };
    assert!(login::poll(&platform.client, &session).await.is_err());
}

#[tokio::test]
async fn cellphone_password_login_sends_md5_and_persists_web_cookie() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/nuser/account/get"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("Set-Cookie", "NMTID=seed; Path=/")
                .set_body_json(json!({
                    "code": 200,
                    "account": {"id": 100, "nickname": "测试账号", "vipType": 0},
                    "profile": {"nickname": "测试账号", "vipType": 0}
                })),
        )
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/w/login/cellphone"))
        .and(body_string_contains("type=1"))
        .and(body_string_contains("phone=13800000000"))
        .and(body_string_contains("countrycode=86"))
        .and(body_string_contains(
            "password=900150983cd24fb0d6963f7d28e17f72",
        ))
        .and(body_string_contains("remember=true"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("Set-Cookie", "MUSIC_U=secret; Path=/; HttpOnly")
                .set_body_json(json!({
                    "code": 200,
                    "cookie": "__csrf=csrf-token"
                })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let path = temp_cookie_file("cellphone-login");
    let platform = NeteaseWebPlatform::new(config(&server, Some(path.clone()))).unwrap();
    let status = platform
        .login_with_cellphone_password("13800000000", "86", "abc")
        .await
        .unwrap();
    assert!(status.is_logged_in());

    let cookies = CookieJar::load(&path).unwrap();
    assert!(cookies.is_logged_in());
    assert_eq!(cookies.get("__csrf"), Some("csrf-token"));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[tokio::test]
async fn email_login_sends_username_and_md5() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/nuser/account/get"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("Set-Cookie", "NMTID=seed; Path=/")
                .set_body_json(json!({
                    "code": 200,
                    "account": {"id": 100, "nickname": "邮箱账号", "vipType": 0},
                    "profile": {"nickname": "邮箱账号", "vipType": 0}
                })),
        )
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/w/login"))
        .and(body_string_contains("type=0"))
        .and(body_string_contains("username="))
        .and(body_string_contains(
            "password=900150983cd24fb0d6963f7d28e17f72",
        ))
        .and(body_string_contains("rememberLogin=true"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("Set-Cookie", "MUSIC_U=secret; Path=/; HttpOnly")
                .set_body_json(json!({
                    "code": 200,
                    "cookie": "__csrf=csrf-token"
                })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let status = platform
        .login_with_email_password("someone@163.com", "abc")
        .await
        .unwrap();
    assert!(status.is_logged_in());
}

#[tokio::test]
async fn cellphone_captcha_login_exchanges_code_for_web_cookie() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/nuser/account/get"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("Set-Cookie", "NMTID=seed; Path=/")
                .set_body_json(json!({
                    "code": 200,
                    "account": {"id": 100, "nickname": "验证码账号", "vipType": 0},
                    "profile": {"nickname": "验证码账号", "vipType": 0}
                })),
        )
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/w/login/cellphone"))
        .and(body_string_contains("type=1"))
        .and(body_string_contains("phone=13800000000"))
        .and(body_string_contains("countrycode=86"))
        .and(body_string_contains("captcha=123456"))
        .and(body_string_contains("remember=true"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("Set-Cookie", "MUSIC_U=secret; Path=/; HttpOnly")
                .set_body_json(json!({
                    "code": 200,
                    "cookie": "__csrf=csrf-token"
                })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let status = platform
        .login_with_cellphone_captcha("13800000000", "86", "123456")
        .await
        .unwrap();
    assert!(status.is_logged_in());
    assert!(platform.client.is_logged_in());

    let requests = server.received_requests().await.unwrap();
    let login_request = requests
        .iter()
        .find(|request| request.url.path() == "/api/w/login/cellphone")
        .expect("应发出手机验证码登录请求");
    let body = String::from_utf8_lossy(&login_request.body);
    assert!(body.contains("captcha=123456"));
    assert!(
        !body.contains("password="),
        "验证码登录不应发送 password 字段"
    );
}

#[tokio::test]
async fn login_captcha_send_uses_web_cellphone_fields() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/sms/captcha/sent"))
        .and(body_string_contains("ctcode=86"))
        .and(body_string_contains("cellphone=13800000000"))
        .and(body_string_contains("secrete=music_middleuser_pclogin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "data": true
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    platform
        .send_login_captcha("13800000000", "86")
        .await
        .unwrap();
}

#[tokio::test]
async fn login_failures_keep_credentials_and_risk_control_distinct() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/nuser/account/get"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("Set-Cookie", "NMTID=seed; Path=/")
                .set_body_json(json!({"code": 200, "account": null, "profile": null})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/w/login/cellphone"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 502,
            "cookie": "MUSIC_U=leaked; __csrf=leaked"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let error = platform
        .login_with_cellphone_password("13800000000", "86", "wrong")
        .await
        .unwrap_err();
    assert!(error.to_string().contains("账号或密码错误"));
    assert!(
        !platform.client.is_logged_in(),
        "失败响应里的 JSON Cookie 不应被合并"
    );
    assert_eq!(
        platform.cookie_count(),
        1,
        "失败响应不应写入任何登录 Cookie"
    );

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/nuser/account/get"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("Set-Cookie", "NMTID=seed; Path=/")
                .set_body_json(json!({"code": 200, "account": null, "profile": null})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/w/login"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": -460,
            "message": "检测到您的网络环境存在风险"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let error = platform
        .login_with_email_password("someone@163.com", "abc")
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        music_core::PlatformError::RiskControl { .. }
    ));
}

#[tokio::test]
async fn free_song_returns_play_url_and_actual_quality() {
    let server = MockServer::start().await;
    let body = json!({
        "code": 200,
        "data": [{
            "id": 1,
            "url": "https://cdn.example.invalid/song.mp3",
            "br": 320000,
            "code": 200,
            "fee": 8,
            "level": "exhigh",
            "expi": 1200
        }]
    });
    Mock::given(method("GET"))
        .and(path("/api/song/enhance/player/url/v1"))
        .and(query_param("level", "standard"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body.clone()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/song/enhance/player/url/v1"))
        .and(query_param("level", "exhigh"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let track = track("1");
    assert_eq!(
        platform.probe(&track).await.unwrap(),
        Availability::Playable
    );
    let play = platform.play_url(&track, Quality::High320).await.unwrap();
    assert_eq!(play.quality, Quality::High320);
    assert_eq!(play.expires_in, Some(1200));
}

#[tokio::test]
async fn empty_play_url_is_never_treated_as_success() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/song/enhance/player/url/v1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "data": [{
                "url": null,
                "code": -110,
                "fee": 1,
                "br": 0
            }]
        })))
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let track = track("1");
    assert!(matches!(
        platform.probe(&track).await.unwrap(),
        Availability::NeedsAccount { .. }
    ));
    assert!(platform.play_url(&track, Quality::Low128).await.is_err());

    let logged_in =
        NeteaseWebPlatform::new(config(&server, None).with_initial_cookie("MUSIC_U=secret"))
            .unwrap();
    assert!(matches!(
        logged_in.probe(&track).await.unwrap(),
        Availability::NeedsAccount { .. }
    ));
    assert!(logged_in.play_url(&track, Quality::Low128).await.is_err());
}

fn track(id: &str) -> music_core::Track {
    music_core::Track {
        source: music_core::PlatformId::Netease,
        source_id: id.into(),
        title: "测试".into(),
        artists: Vec::new(),
        album: None,
        album_id: None,
        duration_secs: 200,
        cover_url: None,
        credits: Default::default(),
    }
}

#[tokio::test]
async fn song_detail_returns_full_track() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v3/song/detail"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "songs": [{
                "id": 386538,
                "name": "温柔",
                "artists": [{"name": "五月天"}],
                "album": {"name": "我们是五月天", "picUrl": "https://example.invalid/wenrou.jpg"},
                "duration": 269800
            }]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let detail = platform.song_detail(&track("386538")).await.unwrap();
    assert_eq!(detail.title, "温柔");
    assert_eq!(detail.artist_names(), "五月天");
    assert_eq!(detail.album.as_deref(), Some("我们是五月天"));
    assert_eq!(detail.duration_secs, 269);
}

#[tokio::test]
async fn comments_split_hot_and_new_and_respect_limit() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/resource/comments/R_SO_4_386538"))
        .and(query_param("limit", "2"))
        .and(query_param("offset", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "hotComments": [{
                "commentId": 9001,
                "content": "热评一",
                "likedCount": 88,
                "time": 1700000000000i64,
                "user": {"nickname": "小明", "avatarUrl": "https://example.invalid/a.jpg"},
                "beReplied": []
            }, {
                "commentId": 9002,
                "content": "热评二",
                "likedCount": 7,
                "time": 1700000001000i64,
                "user": {"nickname": "小红"},
                "beReplied": [{"user": {"nickname": "原楼层用户"}}]
            }, {
                "commentId": 9003,
                "content": "热评三",
                "likedCount": 1,
                "user": {"nickname": "小刚"}
            }],
            "comments": [{
                "commentId": 9101,
                "content": "最新一",
                "likedCount": 2,
                "time": 1700000002000i64,
                "user": {"nickname": "小美"}
            }, {
                "commentId": 9102,
                "content": "   ",
                "likedCount": 0,
                "user": {"nickname": "空白"}
            }]
        })))
        .expect(2)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let hot = platform
        .comments(&track("386538"), CommentSort::Hot, 2)
        .await
        .unwrap();
    assert_eq!(hot.len(), 2);
    assert_eq!(hot[0].comment_id, "9001");
    assert_eq!(hot[0].target_id, "386538");
    assert_eq!(hot[0].liked_count, 88);
    assert_eq!(hot[0].time_ms, 1_700_000_000_000);
    assert_eq!(hot[1].reply_to.as_deref(), Some("原楼层用户"));

    let new = platform
        .comments(&track("386538"), CommentSort::New, 2)
        .await
        .unwrap();
    assert_eq!(new.len(), 1);
    assert_eq!(new[0].comment_id, "9101");
}

#[tokio::test]
async fn similar_songs_use_songid_and_truncate() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/discovery/simiSong"))
        .and(query_param("songid", "347230"))
        .and(query_param("limit", "3"))
        .and(query_param("offset", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "songs": [{
                "id": 347231,
                "name": "灰色轨迹",
                "artists": [{"name": "Beyond"}],
                "album": {"name": "犹豫"},
                "duration": 300000
            }, {
                "id": 347232,
                "name": "千千阙歌",
                "artists": [{"name": "陈慧娴"}],
                "album": {"name": "永远是你的朋友"},
                "duration": 290000
            }, {
                "id": 347233,
                "name": "广东爱情故事",
                "artists": [{"name": "广东雨神"}],
                "album": {"name": "广东爱情故事"},
                "duration": 280000
            }, {
                "id": 347234,
                "name": "红日",
                "artists": [{"name": "李克勤"}],
                "album": {"name": "红日"},
                "duration": 270000
            }, {
                "id": 347235,
                "name": "水手",
                "artists": [{"name": "郑智化"}],
                "album": {"name": "私房歌"},
                "duration": 260000
            }]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let similar = platform.similar_songs(&track("347230"), 3).await.unwrap();
    assert_eq!(similar.len(), 3);
    assert_eq!(similar[0].source_id, "347231");
    assert_eq!(similar[0].artist_names(), "Beyond");
    assert_eq!(similar[0].album.as_deref(), Some("犹豫"));
}

#[tokio::test]
async fn album_detail_maps_metadata_and_ordered_tracks() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/album/34720827"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "resourceState": true,
            "album": {
                "id": 34720827,
                "name": "周杰伦的床边故事",
                "picUrl": "https://example.invalid/album.jpg",
                "description": "  一张专辑简介  ",
                "publishTime": 1466697600007i64,
                "company": "杰威尔",
                "size": 2,
                "alias": ["Jay Chou's Bedtime Stories"],
                "artists": [{"name": "周杰伦"}]
            },
            "songs": [{
                "id": 415792916,
                "name": "床边故事",
                "ar": [{"name": "周杰伦"}],
                "al": {"name": "周杰伦的床边故事", "picUrl": "https://example.invalid/album.jpg"},
                "dt": 226213
            }, {
                "id": 417248292,
                "name": "说走就走",
                "ar": [{"name": "周杰伦"}],
                "al": {"name": "周杰伦的床边故事"},
                "dt": 265000
            }]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let detail = platform.album_detail("34720827").await.unwrap();
    assert_eq!(detail.album.album_id, "34720827");
    assert_eq!(detail.album.title, "周杰伦的床边故事");
    assert_eq!(detail.album.artists[0].name, "周杰伦");
    assert_eq!(detail.album.song_count, Some(2));
    assert_eq!(detail.aliases, vec!["Jay Chou's Bedtime Stories"]);
    assert_eq!(detail.description.as_deref(), Some("一张专辑简介"));
    assert_eq!(detail.publish_time_ms, Some(1_466_697_600_007));
    assert_eq!(detail.company.as_deref(), Some("杰威尔"));
    assert_eq!(
        detail
            .tracks
            .iter()
            .map(|track| track.source_id.as_str())
            .collect::<Vec<_>>(),
        vec!["415792916", "417248292"]
    );
}

#[tokio::test]
async fn album_detail_rejects_missing_album() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/album/0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 404,
            "resourceState": false,
            "album": null,
            "songs": []
        })))
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let error = platform.album_detail("0").await.unwrap_err();
    assert!(error.to_string().contains("专辑 0 不存在"));
}

#[tokio::test]
async fn artist_detail_maps_profile_hot_songs_and_albums() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/artist/6452"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "artist": {
                "id": 6452,
                "name": "周杰伦",
                "picUrl": "https://example.invalid/artist.jpg",
                "briefDesc": "  华语歌手  ",
                "alias": ["Jay Chou", " 周董 "],
                "followed": true,
                "musicSize": 591,
                "albumSize": 49,
                "mvSize": 9
            },
            "hotSongs": [{
                "id": 186016,
                "name": "晴天",
                "ar": [{"name": "周杰伦"}],
                "al": {"name": "叶惠美", "picUrl": "https://example.invalid/qingtian.jpg"},
                "dt": 269000
            }],
            "more": true
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/artist/albums/6452"))
        .and(query_param("limit", "50"))
        .and(query_param("offset", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "hotAlbums": [{
                "id": 34720827,
                "name": "周杰伦的床边故事",
                "picUrl": "https://example.invalid/album.jpg",
                "size": 10,
                "artists": [{"name": "周杰伦"}]
            }],
            "more": false
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let detail = platform.artist_detail("6452").await.unwrap();
    assert_eq!(detail.artist.artist_id, "6452");
    assert_eq!(detail.artist.name, "周杰伦");
    assert_eq!(detail.aliases, vec!["Jay Chou", "周董"]);
    assert_eq!(detail.description.as_deref(), Some("华语歌手"));
    assert!(detail.followed);
    assert_eq!(detail.music_count, Some(591));
    assert_eq!(detail.album_count, Some(49));
    assert_eq!(detail.mv_count, Some(9));
    assert!(detail.hot_songs_more);
    assert_eq!(detail.hot_songs[0].source_id, "186016");
    assert_eq!(detail.hot_songs[0].title, "晴天");
    assert!(!detail.albums_more);
    assert_eq!(detail.albums[0].album_id, "34720827");
    assert_eq!(detail.albums[0].song_count, Some(10));
}

#[tokio::test]
async fn artist_detail_tolerates_duplicate_followed_field() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/artist/6452"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"{"code":200,"artist":{"id":6452,"name":"周杰伦","followed":false,"followed":true},"hotSongs":[],"more":false}"#,
        ))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/artist/albums/6452"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "hotAlbums": [],
            "more": false
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let detail = platform.artist_detail("6452").await.unwrap();
    assert_eq!(detail.artist.name, "周杰伦");
    assert!(detail.followed);
    assert!(detail.hot_songs.is_empty());
}

#[tokio::test]
async fn mv_detail_maps_metadata_and_qualities() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/mv/detail"))
        .and(query_param("id", "14590065"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "data": {
                "id": 14590065,
                "name": "突然好想你",
                "artistName": "五月天",
                "cover": "http://p1.music.126.net/cover.jpg",
                "briefDesc": "",
                "desc": "  一支 MV 简介  ",
                "duration": 287000,
                "publishTime": "2008-10-23",
                "playCount": 907477,
                "subCount": 3943,
                "shareCount": 992,
                "commentCount": 176,
                "brs": [
                    {"size": 19440528.0, "br": 240, "point": 0},
                    {"size": 48409152.0, "br": 1080, "point": 0}
                ]
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let detail = platform.mv_detail("14590065").await.unwrap();
    assert_eq!(detail.mv.mv_id, "14590065");
    assert_eq!(detail.mv.title, "突然好想你");
    assert_eq!(detail.mv.artists[0].name, "五月天");
    assert_eq!(detail.mv.duration_secs, 287);
    assert_eq!(
        detail.mv.cover_url.as_deref(),
        Some("http://p1.music.126.net/cover.jpg")
    );
    assert_eq!(detail.description.as_deref(), Some("一支 MV 简介"));
    assert_eq!(detail.publish_date.as_deref(), Some("2008-10-23"));
    assert_eq!(detail.play_count, Some(907_477));
    assert_eq!(detail.subscribed_count, Some(3_943));
    assert_eq!(detail.share_count, Some(992));
    assert_eq!(detail.comment_count, Some(176));
    assert_eq!(
        detail
            .qualities
            .iter()
            .map(|quality| quality.br)
            .collect::<Vec<_>>(),
        vec![240, 1080]
    );
}

#[tokio::test]
async fn mv_detail_rejects_missing_data() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/mv/detail"))
        .and(query_param("id", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 404,
            "data": null
        })))
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let error = platform.mv_detail("0").await.unwrap_err();
    assert!(error.to_string().contains("MV 0 不存在"));
}

#[tokio::test]
async fn mv_play_url_returns_signed_mp4_and_referer() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/song/enhance/play/mv/url"))
        .and(query_param("id", "14590065"))
        .and(query_param("r", "1080"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "data": {
                "id": 14590065,
                "url": "https://vod.example.invalid/14590065.mp4?wsSecret=x&wsTime=y",
                "r": 1080,
                "size": 182523291.0,
                "code": 200,
                "expi": 3600,
                "fee": 0,
                "mvFee": 0,
                "msg": ""
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let play = platform.mv_play_url("14590065", 1080).await.unwrap();
    assert!(play.url.contains("14590065.mp4"));
    assert_eq!(play.br, 1080);
    assert_eq!(play.size, Some(182_523_291));
    assert_eq!(play.expires_in, Some(3600));
    assert_eq!(play.referer.as_deref(), Some("https://music.163.com/"));
    assert!(!play.user_agent.unwrap_or_default().is_empty());
}

#[tokio::test]
async fn mv_play_url_reports_empty_url_as_unavailable() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/song/enhance/play/mv/url"))
        .and(query_param("id", "14590065"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "data": {
                "id": 14590065,
                "url": null,
                "r": 1080,
                "code": 404,
                "msg": "MV 不存在"
            }
        })))
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let error = platform.mv_play_url("14590065", 1080).await.unwrap_err();
    assert!(matches!(
        error,
        music_core::PlatformError::Unavailable { .. }
    ));
    assert!(error.to_string().contains("MV 不存在"));
}

fn playlist_song(id: i64, title: &str) -> serde_json::Value {
    json!({
        "id": id,
        "name": title,
        "ar": [{"name": "测试歌手"}],
        "al": {"name": "测试专辑", "picUrl": "https://example.invalid/cover.jpg"},
        "dt": 180000
    })
}

#[tokio::test]
async fn playlist_detail_and_tracks_follow_complete_track_ids() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v6/playlist/detail"))
        .and(query_param("id", "42"))
        .and(query_param("n", "10"))
        .and(query_param("s", "8"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "playlist": {
                "id": 42,
                "name": "测试歌单",
                "coverImgUrl": "https://example.invalid/list.jpg",
                "trackCount": 3,
                "userId": 7,
                "creator": {"id": 7, "nickname": "小明"},
                "description": "  一段描述  ",
                "tags": ["流行", " 华语 "],
                "subscribed": true,
                "privacy": 0,
                "playCount": 123,
                "trackIds": [{"id": 101}, {"id": 102}, {"id": 103}],
                "tracks": [playlist_song(101, "第一首")]
            }
        })))
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v3/song/detail"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "songs": [
                playlist_song(103, "第三首"),
                playlist_song(101, "第一首"),
                playlist_song(102, "第二首")
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let detail = platform.playlist_detail("42").await.unwrap();
    assert_eq!(detail.playlist.title, "测试歌单");
    assert_eq!(detail.playlist.creator.as_deref(), Some("小明"));
    assert_eq!(detail.playlist.track_count, Some(3));
    assert_eq!(detail.description.as_deref(), Some("一段描述"));
    assert_eq!(detail.tags, vec!["流行", "华语"]);
    assert!(detail.subscribed);
    assert!(!detail.is_private);
    assert_eq!(detail.creator_id.as_deref(), Some("7"));
    assert_eq!(detail.play_count, Some(123));
    assert_eq!(detail.track_ids, vec!["101", "102", "103"]);
    assert_eq!(detail.tracks.len(), 1);

    let tracks = platform.playlist_tracks("42", 0, None).await.unwrap();
    assert_eq!(
        tracks
            .iter()
            .map(|track| track.source_id.as_str())
            .collect::<Vec<_>>(),
        vec!["101", "102", "103"]
    );
    assert_eq!(tracks[1].title, "第二首");
}

#[tokio::test]
async fn large_playlist_track_ids_are_split_below_web_limit() {
    let server = MockServer::start().await;
    let ids: Vec<i64> = (1..=232).collect();
    let track_ids: Vec<serde_json::Value> = ids.iter().map(|id| json!({"id": id})).collect();

    Mock::given(method("GET"))
        .and(path("/api/v6/playlist/detail"))
        .and(query_param("id", "99"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "playlist": {
                "id": 99,
                "name": "大歌单",
                "trackCount": ids.len(),
                "trackIds": track_ids
            }
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v3/song/detail"))
        .respond_with(|request: &wiremock::Request| {
            let payload = request
                .url
                .query_pairs()
                .find(|(key, _)| key == "c")
                .map(|(_, value)| value.into_owned())
                .unwrap_or_default();
            let requested: Vec<serde_json::Value> =
                serde_json::from_str(&payload).expect("c 参数应是 JSON 数组");
            let songs: Vec<serde_json::Value> = requested
                .iter()
                .map(|item| {
                    let id = item["id"]
                        .as_str()
                        .and_then(|value| value.parse::<i64>().ok())
                        .or_else(|| item["id"].as_i64())
                        .expect("曲目应带数字 id");
                    playlist_song(id, &format!("曲目{id}"))
                })
                .collect();
            ResponseTemplate::new(200).set_body_json(json!({"code": 200, "songs": songs}))
        })
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let tracks = platform.playlist_tracks("99", 0, None).await.unwrap();
    assert_eq!(tracks.len(), 232);
    assert_eq!(tracks[0].source_id, "1");
    assert_eq!(tracks[231].source_id, "232");

    let batches = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request| request.url.path() == "/api/v3/song/detail")
        .map(|request| {
            let payload = request
                .url
                .query_pairs()
                .find(|(key, _)| key == "c")
                .map(|(_, value)| value.into_owned())
                .unwrap_or_default();
            serde_json::from_str::<Vec<serde_json::Value>>(&payload)
                .unwrap()
                .len()
        })
        .collect::<Vec<_>>();
    assert_eq!(batches, vec![200, 32]);
}

#[tokio::test]
async fn my_playlists_uses_account_uid_and_paginates() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/nuser/account/get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "profile": {"userId": 99, "nickname": "测试账号"}
        })))
        .mount(&server)
        .await;

    let first_page: Vec<_> = (0..100)
        .map(|id| json!({"id": id, "name": format!("歌单 {id}"), "trackCount": 1}))
        .collect();
    Mock::given(method("GET"))
        .and(path("/api/user/playlist"))
        .and(query_param("uid", "99"))
        .and(query_param("limit", "100"))
        .and(query_param("offset", "0"))
        .and(query_param("includeVideo", "true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "more": true,
            "playlist": first_page
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/user/playlist"))
        .and(query_param("uid", "99"))
        .and(query_param("limit", "100"))
        .and(query_param("offset", "100"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "more": false,
            "playlist": [{"id": 100, "name": "最后一页", "trackCount": 2}]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(
        config(&server, None).with_initial_cookie("MUSIC_U=secret; __csrf=csrf-token"),
    )
    .unwrap();
    let playlists = platform.my_playlists(None, 0).await.unwrap();
    assert_eq!(playlists.len(), 101);
    assert_eq!(playlists[100].playlist_id, "100");
}

#[tokio::test]
async fn playlist_square_and_toplist_accept_null_fields() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/playlist/list"))
        .and(query_param("cat", "华语"))
        .and(query_param("order", "hot"))
        .and(query_param("limit", "2"))
        .and(query_param("offset", "0"))
        .and(query_param("total", "true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "playlists": [{
                "id": 88,
                "name": "广场歌单",
                "trackCount": 12,
                "creator": {"nickname": "广场用户"},
                "subscribed": null,
                "tags": null,
                "trackIds": null,
                "tracks": null
            }]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/toplist"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "list": [{
                "id": 19723756,
                "name": "飙升榜",
                "trackCount": 100,
                "subscribed": null,
                "tags": null
            }]
        })))
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let square = platform.playlist_square("华语", "hot", 2, 0).await.unwrap();
    assert_eq!(square[0].playlist_id, "88");
    assert_eq!(square[0].title, "广场歌单");
    let toplist = platform.toplist().await.unwrap();
    assert_eq!(toplist[0].playlist_id, "19723756");
    assert_eq!(toplist[0].title, "飙升榜");
    assert_eq!(toplist[0].creator.as_deref(), Some("网易云音乐"));
}

#[tokio::test]
async fn playlist_writes_send_csrf_and_verified_web_params() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/playlist/create"))
        .and(body_string_contains("name=Smoke+List"))
        .and(body_string_contains("privacy=10"))
        .and(body_string_contains("type=NORMAL"))
        .and(body_string_contains("csrf_token=csrf-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "id": 555,
            "playlist": {
                "id": 555,
                "name": "Smoke List",
                "privacy": 10,
                "trackCount": 0,
                "subscribed": false,
                "tags": [],
                "trackIds": [],
                "tracks": []
            }
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/playlist/update/name"))
        .and(body_string_contains("id=555"))
        .and(body_string_contains("name=Renamed"))
        .and(body_string_contains("csrf_token=csrf-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"code": 200})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/playlist/desc/update"))
        .and(body_string_contains("id=555"))
        .and(body_string_contains("desc=hello"))
        .and(body_string_contains("csrf_token=csrf-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"code": 200})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/playlist/tags/update"))
        .and(body_string_contains("id=555"))
        .and(body_string_contains("tags=rock%3Bpop"))
        .and(body_string_contains("csrf_token=csrf-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"code": 200})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/playlist/manipulate/tracks"))
        .and(body_string_contains("op=add"))
        .and(body_string_contains("pid=555"))
        .and(body_string_contains("trackIds=%5B101%2C102%5D"))
        .and(body_string_contains("imme=true"))
        .and(body_string_contains("csrf_token=csrf-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"code": 200})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/playlist/manipulate/tracks"))
        .and(body_string_contains("op=del"))
        .and(body_string_contains("pid=555"))
        .and(body_string_contains("trackIds=%5B101%5D"))
        .and(body_string_contains("imme=true"))
        .and(body_string_contains("csrf_token=csrf-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"code": 200})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/playlist/remove"))
        .and(body_string_contains("ids=%5B555%5D"))
        .and(body_string_contains("csrf_token=csrf-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"code": 200})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/playlist/subscribe"))
        .and(body_string_contains("id=3778678"))
        .and(body_string_contains("csrf_token=csrf-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"code": 200})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/playlist/unsubscribe"))
        .and(body_string_contains("id=3778678"))
        .and(body_string_contains("csrf_token=csrf-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"code": 200})))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(
        config(&server, None).with_initial_cookie("MUSIC_U=secret; __csrf=csrf-token"),
    )
    .unwrap();
    let created = platform.create_playlist("Smoke List", true).await.unwrap();
    assert_eq!(created.playlist_id, "555");
    assert_eq!(created.creator.as_deref(), Some("我"));
    platform.rename_playlist("555", "Renamed").await.unwrap();
    platform.set_playlist_desc("555", "hello").await.unwrap();
    platform
        .set_playlist_tags("555", &["rock,pop".into()])
        .await
        .unwrap();
    platform
        .add_playlist_tracks("555", &["101".into(), "102".into()])
        .await
        .unwrap();
    platform
        .del_playlist_tracks("555", &["101".into()])
        .await
        .unwrap();
    platform.remove_playlist("555").await.unwrap();
    platform
        .set_playlist_subscribed("3778678", true)
        .await
        .unwrap();
    platform
        .set_playlist_subscribed("3778678", false)
        .await
        .unwrap();
}

#[tokio::test]
async fn playlist_writes_require_login_and_csrf() {
    let server = MockServer::start().await;
    let anonymous = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    assert!(matches!(
        anonymous.create_playlist("x", true).await.unwrap_err(),
        music_core::PlatformError::Unauthorized { .. }
    ));

    let no_csrf =
        NeteaseWebPlatform::new(config(&server, None).with_initial_cookie("MUSIC_U=secret"))
            .unwrap();
    let error = no_csrf
        .create_playlist("x", true)
        .await
        .expect_err("缺少 __csrf 应报错");
    assert!(error.to_string().contains("__csrf"));

    let ready = NeteaseWebPlatform::new(
        config(&server, None).with_initial_cookie("MUSIC_U=secret; __csrf=csrf-token"),
    )
    .unwrap();
    let error = ready
        .add_playlist_tracks("555", &[])
        .await
        .expect_err("空歌曲 id 应报错");
    assert!(error.to_string().contains("至少需要一个歌曲 id"));
}

#[tokio::test]
async fn account_aggregates_profile_vip_and_optional_stats() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/nuser/account/get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "account": {
                "id": 99,
                "nickname": "账号昵称",
                "avatarUrl": "https://example.invalid/avatar.jpg",
                "vipType": 11
            },
            "profile": {
                "userId": 99,
                "nickname": "资料昵称",
                "avatarUrl": "https://example.invalid/avatar.jpg",
                "vipType": 11
            }
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/user/detail/99"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "profile": {"userId": 99, "playlistCount": 30}
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/song/like/get"))
        .and(query_param("uid", "99"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "ids": [101, 102, 103]
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/artist/sublist"))
        .and(query_param("limit", "1"))
        .and(query_param("offset", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "count": 24
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(
        config(&server, None).with_initial_cookie("MUSIC_U=secret; __csrf=csrf-token"),
    )
    .unwrap();
    let account = platform.account().await.unwrap();
    assert_eq!(account.user_id, "99");
    assert_eq!(account.nickname, "资料昵称");
    assert_eq!(account.vip, music_core::VipStatus::Vip);
    assert_eq!(account.playlist_count, Some(30));
    assert_eq!(account.liked_count, Some(3));
    assert_eq!(account.followed_artist_count, Some(24));
    assert_eq!(
        account.avatar_url.as_deref(),
        Some("https://example.invalid/avatar.jpg")
    );
}

#[tokio::test]
async fn account_tolerates_optional_stats_failures() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/nuser/account/get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "account": {"id": 7, "nickname": "只有身份", "vipType": 0}
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/user/detail/7"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/song/like/get"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/artist/sublist"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(
        config(&server, None).with_initial_cookie("MUSIC_U=secret; __csrf=csrf-token"),
    )
    .unwrap();
    let account = platform.account().await.unwrap();
    assert_eq!(account.nickname, "只有身份");
    assert_eq!(account.vip, music_core::VipStatus::None);
    assert_eq!(account.playlist_count, None);
    assert_eq!(account.liked_count, None);
    assert_eq!(account.followed_artist_count, None);
}

#[tokio::test]
async fn account_requires_login_without_requesting_upstream() {
    let server = MockServer::start().await;
    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let error = platform.account().await.unwrap_err();
    assert!(matches!(
        error,
        music_core::PlatformError::Unauthorized { .. }
    ));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn liked_songs_resolve_ids_in_order_and_paginate() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/nuser/account/get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "profile": {"userId": 99}
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/user/playlist"))
        .and(query_param("uid", "99"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "playlist": [{
                "id": 9001,
                "name": "我喜欢的音乐",
                "specialType": 5,
                "trackCount": 3
            }]
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v6/playlist/detail"))
        .and(query_param("id", "9001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "playlist": {
                "id": 9001,
                "name": "我喜欢的音乐",
                "specialType": 5,
                "trackIds": [{"id": 103}, {"id": 101}, {"id": 102}]
            }
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v3/song/detail"))
        .respond_with(|request: &wiremock::Request| {
            let payload = request
                .url
                .query_pairs()
                .find(|(key, _)| key == "c")
                .map(|(_, value)| value.into_owned())
                .unwrap_or_default();
            let requested: Vec<serde_json::Value> =
                serde_json::from_str(&payload).expect("c 参数应是 JSON 数组");
            let songs: Vec<serde_json::Value> = requested
                .iter()
                .map(|item| {
                    let id = item["id"]
                        .as_i64()
                        .or_else(|| item["id"].as_str().and_then(|id| id.parse().ok()))
                        .expect("曲目应带数字 id");
                    playlist_song(id, &format!("喜欢曲目{id}"))
                })
                .collect();
            ResponseTemplate::new(200).set_body_json(json!({"code": 200, "songs": songs}))
        })
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(
        config(&server, None).with_initial_cookie("MUSIC_U=secret; __csrf=csrf-token"),
    )
    .unwrap();
    let tracks = platform.liked_songs(1, 2).await.unwrap();
    assert_eq!(
        tracks
            .iter()
            .map(|track| track.source_id.as_str())
            .collect::<Vec<_>>(),
        vec!["101", "102"]
    );
    assert_eq!(tracks[0].title, "喜欢曲目101");
}

#[tokio::test]
async fn liked_song_ids_fall_back_to_like_endpoint_without_special_playlist() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/nuser/account/get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "profile": {"userId": 99}
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/user/playlist"))
        .and(query_param("uid", "99"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "playlist": []
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/song/like/get"))
        .and(query_param("uid", "99"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "ids": [101, 102, 103]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(
        config(&server, None).with_initial_cookie("MUSIC_U=secret; __csrf=csrf-token"),
    )
    .unwrap();
    let ids = platform.liked_song_ids().await.unwrap();
    assert_eq!(ids, vec!["101", "102", "103"]);
}

#[tokio::test]
async fn liked_ids_and_write_use_web_routes_and_csrf() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/nuser/account/get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "profile": {"userId": 99}
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/song/like/get"))
        .and(query_param("uid", "99"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "ids": [186016]
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/song/like"))
        .and(body_string_contains("trackId=186016"))
        .and(body_string_contains("userid=99"))
        .and(body_string_contains("like=true"))
        .and(body_string_contains("csrf_token=csrf-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"code": 200})))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(
        config(&server, None).with_initial_cookie("MUSIC_U=secret; __csrf=csrf-token"),
    )
    .unwrap();
    let ids = platform.liked_song_ids().await.unwrap();
    assert_eq!(ids, vec!["186016"]);
    platform.set_track_liked("186016", true).await.unwrap();
}

#[tokio::test]
async fn daily_recommendations_map_songs_and_truncate() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/discovery/recommend/songs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 200,
            "data": {
                "dailySongs": [
                    playlist_song(1, "每日一"),
                    playlist_song(2, "每日二"),
                    playlist_song(3, "每日三")
                ]
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let platform = NeteaseWebPlatform::new(
        config(&server, None).with_initial_cookie("MUSIC_U=secret; __csrf=csrf-token"),
    )
    .unwrap();
    let tracks = platform.daily_recommendations(2).await.unwrap();
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].title, "每日一");
    assert_eq!(tracks[1].source_id, "2");
}

#[tokio::test]
async fn daily_recommendations_require_login_without_requesting_upstream() {
    let server = MockServer::start().await;
    let platform = NeteaseWebPlatform::new(config(&server, None)).unwrap();
    let error = platform.daily_recommendations(10).await.unwrap_err();
    assert!(matches!(
        error,
        music_core::PlatformError::Unauthorized { .. }
    ));
    assert!(server.received_requests().await.unwrap().is_empty());
}
