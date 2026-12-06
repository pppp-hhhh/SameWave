//! 歌单写操作、红心、收藏与票据续期的离线测试。

use super::config::QqLiveConfig;
use super::{detail, favorite, playlist, playlist_write, QqLivePlatform};
use crate::qq::auth::QqAuth;
use music_core::PlatformError;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const API_PATH: &str = "/cgi-bin/musicu.fcg";
const PUBLIC_PLAYLIST_PATH: &str = "/public-playlist";
const SUBSCRIBE_PATH: &str = "/subscribe";
const SONGMID: &str = "0039MnYb0qxYhV";
const TID: i64 = 9_001;
const DIRID: i64 = 501;

fn auth() -> QqAuth {
    QqAuth::from_cookie(
        "uin=o123456; qm_keyst=old-key; skey=fake-skey; musicid=123456; \
         openid=fake-openid; refresh_token=fake-refresh; refresh_key=fake-refresh-key",
    )
}

fn platform(server: &MockServer, auth: QqAuth) -> QqLivePlatform {
    let mut config = QqLiveConfig::new(format!("{}{API_PATH}", server.uri()), auth, false);
    config.public_playlist_endpoint = format!("{}{PUBLIC_PLAYLIST_PATH}", server.uri());
    config.subscribe_endpoint = format!("{}{SUBSCRIBE_PATH}", server.uri());
    QqLivePlatform::new(config).expect("QQ live 平台应可初始化")
}

async fn mount_rpc(server: &MockServer, key: &str, module: &str, rpc_method: &str, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            (key): { "module": module, "method": rpc_method }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_user_playlists(server: &MockServer, records: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": playlist::USER_MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": { "total": records.as_array().map_or(0, Vec::len), "v_playlist": records }
            }
        })))
        .mount(server)
        .await;
}

async fn mount_playlist_page(server: &MockServer, tid: i64, info: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": {
                "module": playlist::MODULE,
                "param": { "disstid": tid }
            }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "dirinfo": info,
                    "songlist": [],
                    "total_song_num": 0,
                    "hasmore": 0
                }
            }
        })))
        .mount(server)
        .await;
}

async fn mount_detail(server: &MockServer) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": {
                "module": detail::MODULE,
                "param": { "song_mid": SONGMID }
            }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "track_info": {
                        "id": 123456,
                        "mid": SONGMID,
                        "name": "测试歌曲",
                        "type": 5,
                        "interval": 200,
                        "singer": [{ "mid": "singer-mid", "name": "测试歌手" }],
                        "album": { "mid": "album-mid", "name": "测试专辑" }
                    }
                }
            }
        })))
        .mount(server)
        .await;
}

async fn requests(server: &MockServer) -> Vec<Value> {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|request| serde_json::from_slice(&request.body).ok())
        .collect()
}

fn find_write(requests: &[Value], rpc_method: &str) -> Value {
    requests
        .iter()
        .find(|body| body["req"]["method"] == rpc_method)
        .cloned()
        .unwrap_or_else(|| panic!("没有找到写请求 {rpc_method}"))
}

#[tokio::test]
async fn create_playlist_returns_public_tid() {
    let server = MockServer::start().await;
    mount_rpc(
        &server,
        "req",
        playlist_write::BASE_MODULE,
        "AddPlaylist",
        json!({
            "code": 0,
            "req": { "code": 0, "data": { "tid": TID, "dirId": DIRID } }
        }),
    )
    .await;
    let platform = platform(&server, auth());

    let playlist = playlist_write::create(&platform.client, "新歌单", true)
        .await
        .expect("新建歌单应成功");
    assert_eq!(playlist.playlist_id, TID.to_string());
    let body = find_write(&requests(&server).await, "AddPlaylist");
    assert_eq!(body["req"]["param"]["dirShow"], 2);
    assert_eq!(body["req"]["param"]["dirName"], "新歌单");
}

#[tokio::test]
async fn create_playlist_resolves_tid_when_response_only_has_dirid() {
    let server = MockServer::start().await;
    mount_rpc(
        &server,
        "req",
        playlist_write::BASE_MODULE,
        "AddPlaylist",
        json!({
            "code": 0,
            "req": { "code": 0, "data": { "dirId": DIRID } }
        }),
    )
    .await;
    mount_user_playlists(
        &server,
        json!([{ "tid": TID, "dirid": DIRID, "title": "新歌单" }]),
    )
    .await;
    let platform = platform(&server, auth());

    let playlist = playlist_write::create(&platform.client, "新歌单", false)
        .await
        .expect("应按 dirId 反查到 tid");
    assert_eq!(playlist.playlist_id, TID.to_string());
}

#[tokio::test]
async fn create_playlist_refuses_to_invent_tid() {
    let server = MockServer::start().await;
    mount_rpc(
        &server,
        "req",
        playlist_write::BASE_MODULE,
        "AddPlaylist",
        json!({
            "code": 0,
            "req": { "code": 0, "data": { "dirId": 999 } }
        }),
    )
    .await;
    mount_user_playlists(&server, json!([{ "tid": TID, "dirid": DIRID }])).await;
    let platform = platform(&server, auth());

    let error = playlist_write::create(&platform.client, "新歌单", false)
        .await
        .expect_err("查不到真实 tid 时应报错");
    assert!(matches!(error, PlatformError::BadResponse { .. }));
    assert!(error.to_string().contains("查不到真实 tid"));
}

#[tokio::test]
async fn edit_playlist_preserves_metadata_and_uses_numeric_tags() {
    let server = MockServer::start().await;
    mount_user_playlists(
        &server,
        json!([{ "tid": TID, "dirid": DIRID, "title": "旧名字" }]),
    )
    .await;
    mount_playlist_page(
        &server,
        TID,
        json!({
            "dirid": DIRID,
            "title": "旧名字",
            "desc": "旧描述",
            "picurl": "https://example.invalid/cover.jpg",
            "dir_show": 1,
            "vecTagId": [3, 4],
            "vecTagName": ["流行", "摇滚"]
        }),
    )
    .await;
    mount_rpc(
        &server,
        "req",
        playlist_write::BASE_MODULE,
        "EditPlaylist",
        json!({ "code": 0, "req": { "code": 0, "data": {} } }),
    )
    .await;
    let platform = platform(&server, auth());

    playlist_write::set_tags(
        &platform.client,
        &TID.to_string(),
        &["流行".to_string(), "7".to_string()],
    )
    .await
    .expect("修改标签应成功");

    let body = find_write(&requests(&server).await, "EditPlaylist");
    let param = &body["req"]["param"];
    assert_eq!(param["dirId"], DIRID);
    assert_eq!(param["mask"], 95);
    assert_eq!(param["dirNewName"], "旧名字");
    assert_eq!(param["dirNewDesc"], "旧描述");
    assert_eq!(param["dirNewPicUrl"], "https://example.invalid/cover.jpg");
    assert_eq!(param["dirShow"], 1);
    assert_eq!(param["dirNewtaglist"], "3,7");
}

#[tokio::test]
async fn add_and_del_tracks_use_numeric_song_id_and_song_type() {
    let server = MockServer::start().await;
    mount_user_playlists(
        &server,
        json!([{ "tid": TID, "dirid": DIRID, "title": "测试歌单" }]),
    )
    .await;
    mount_detail(&server).await;
    for method_name in ["AddSonglist", "DelSonglist"] {
        mount_rpc(
            &server,
            "req",
            playlist_write::DETAIL_MODULE,
            method_name,
            json!({ "code": 0, "req": { "code": 0, "data": {} } }),
        )
        .await;
    }
    let platform = platform(&server, auth());

    playlist_write::add_tracks(&platform.client, &TID.to_string(), &[SONGMID.to_string()])
        .await
        .expect("加曲应成功");
    playlist_write::del_tracks(&platform.client, &TID.to_string(), &[SONGMID.to_string()])
        .await
        .expect("删曲应成功");

    let requests = requests(&server).await;
    for method_name in ["AddSonglist", "DelSonglist"] {
        let body = find_write(&requests, method_name);
        let param = &body["req"]["param"];
        assert_eq!(param["dirId"], DIRID);
        assert_eq!(param["tid"], TID);
        assert_eq!(param["bFmtUtf8"], true);
        assert_eq!(param["v_songInfo"][0]["songId"], 123456);
        assert_eq!(param["v_songInfo"][0]["songType"], 5);
    }
}

#[tokio::test]
async fn duplicate_add_track_is_idempotent() {
    let server = MockServer::start().await;
    mount_user_playlists(&server, json!([{ "tid": TID, "dirid": DIRID }])).await;
    mount_detail(&server).await;
    mount_rpc(
        &server,
        "req",
        playlist_write::DETAIL_MODULE,
        "AddSonglist",
        json!({ "code": 0, "req": { "code": 80092 } }),
    )
    .await;
    let platform = platform(&server, auth());

    playlist_write::add_tracks(&platform.client, &TID.to_string(), &[SONGMID.to_string()])
        .await
        .expect("80092 表示歌曲已存在，应幂等成功");
}

#[tokio::test]
async fn like_writes_dirid_201_then_reads_back() {
    let server = MockServer::start().await;
    mount_detail(&server).await;
    mount_rpc(
        &server,
        "req",
        playlist_write::DETAIL_MODULE,
        "AddSonglist",
        json!({ "code": 0, "req": { "code": 0, "data": {} } }),
    )
    .await;
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": favorite::FAV_MODULE }
        })))
        .respond_with(move |_: &Request| {
            let index = counter.fetch_add(1, Ordering::SeqCst);
            ResponseTemplate::new(200).set_body_json(json!({
                "code": 0,
                "req_0": {
                    "code": 0,
                    "data": { "m_fan": { SONGMID: index > 0 } }
                }
            }))
        })
        .mount(&server)
        .await;
    let platform = platform(&server, auth());

    favorite::set_liked(&platform.client, SONGMID, true)
        .await
        .expect("红心写入并读回确认后应成功");
    let body = find_write(&requests(&server).await, "AddSonglist");
    assert_eq!(body["req"]["param"]["dirId"], playlist::LIKED_DIRID);
    assert_eq!(body["req"]["param"]["v_songInfo"][0]["songId"], 123456);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn like_reports_failure_when_readback_is_unchanged() {
    let server = MockServer::start().await;
    mount_detail(&server).await;
    mount_rpc(
        &server,
        "req",
        playlist_write::DETAIL_MODULE,
        "AddSonglist",
        json!({ "code": 0, "req": { "code": 0, "data": {} } }),
    )
    .await;
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": favorite::FAV_MODULE }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": { "m_fan": { SONGMID: false } }
            }
        })))
        .mount(&server)
        .await;
    let platform = platform(&server, auth());

    let error = favorite::set_liked(&platform.client, SONGMID, true)
        .await
        .expect_err("读回状态未变化时必须报错");
    assert!(matches!(error, PlatformError::BadResponse { .. }));
    assert!(error.to_string().contains("读回状态"));
}

#[tokio::test]
async fn subscribe_uses_old_endpoint_and_optype() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(SUBSCRIBE_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_string("callback({\"code\":0})"))
        .mount(&server)
        .await;
    let platform = platform(&server, auth());

    playlist_write::set_subscribed(&platform.client, &TID.to_string(), true)
        .await
        .expect("收藏歌单应成功");
    playlist_write::set_subscribed(&platform.client, &TID.to_string(), false)
        .await
        .expect("取消收藏应成功");

    let requests = server.received_requests().await.unwrap_or_default();
    let queries = requests
        .iter()
        .filter(|request| request.url.path() == SUBSCRIBE_PATH)
        .filter_map(|request| request.url.query())
        .collect::<Vec<_>>();
    assert_eq!(queries.len(), 2);
    assert!(queries[0].contains("optype=1"));
    assert!(
        queries[0].contains(&format!("dissid={TID}")),
        "queries: {queries:#?}"
    );
    assert!(queries[1].contains("optype=2"));
}

#[tokio::test]
async fn unauthorized_request_refreshes_once_and_retries() {
    let server = MockServer::start().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": "test.module" }
        })))
        .respond_with(move |_: &Request| {
            let index = counter.fetch_add(1, Ordering::SeqCst);
            if index == 0 {
                ResponseTemplate::new(200).set_body_json(json!({
                    "code": 0,
                    "req_0": { "code": 11109 }
                }))
            } else {
                ResponseTemplate::new(200).set_body_json(json!({
                    "code": 0,
                    "req_0": { "code": 0, "data": { "ok": true } }
                }))
            }
        })
        .mount(&server)
        .await;
    mount_rpc(
        &server,
        "req",
        super::auth_refresh::QQ_MODULE,
        super::auth_refresh::QQ_METHOD,
        json!({
            "code": 0,
            "req": { "code": 0, "data": { "musickey": "new-key" } }
        }),
    )
    .await;
    let platform = platform(&server, auth());

    let result = platform
        .client
        .post(&json!({
            "comm": {},
            "req_0": { "module": "test.module", "method": "ping" }
        }))
        .await
        .expect("刷新票据后重试应成功");
    assert_eq!(result["req_0"]["data"]["ok"], true);
    assert_eq!(
        platform.client.config().auth.authst().as_deref(),
        Some("new-key")
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn refresh_failure_does_not_retry_forever() {
    let server = MockServer::start().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": "test.module" }
        })))
        .respond_with(move |_: &Request| {
            counter.fetch_add(1, Ordering::SeqCst);
            ResponseTemplate::new(200).set_body_json(json!({
                "code": 0,
                "req_0": { "code": 11109 }
            }))
        })
        .mount(&server)
        .await;
    mount_rpc(
        &server,
        "req",
        super::auth_refresh::QQ_MODULE,
        super::auth_refresh::QQ_METHOD,
        json!({
            "code": 0,
            "req": { "code": 0, "data": { "musickey": "old-key" } }
        }),
    )
    .await;
    let platform = platform(&server, auth());

    let error = platform
        .client
        .post(&json!({
            "comm": {},
            "req_0": { "module": "test.module", "method": "ping" }
        }))
        .await
        .expect_err("续期失败必须返回 Unauthorized");
    assert!(matches!(error, PlatformError::Unauthorized { .. }));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn mobile_refresh_uses_musicid_and_refresh_material() {
    let server = MockServer::start().await;
    mount_rpc(
        &server,
        "req_1",
        super::auth_refresh::LOGIN_MODULE,
        super::auth_refresh::LOGIN_METHOD,
        json!({
            "code": 0,
            "req_1": { "code": 0, "data": { "musickey": "W_X_refreshed" } }
        }),
    )
    .await;
    let wechat_auth = QqAuth::from_cookie(
        "uin=o123456; qm_keyst=W_X_old; skey=fake-skey; musicid=9876543210123; \
         openid=fake-openid; refresh_token=fake-refresh; refresh_key=fake-refresh-key; \
         login_type=1",
    );
    let platform = platform(&server, wechat_auth);

    platform
        .client
        .refresh_auth()
        .await
        .expect("微信登录态应可用 refresh token 续期");
    assert_eq!(
        platform.client.config().auth.authst().as_deref(),
        Some("W_X_refreshed")
    );
    let body = requests(&server)
        .await
        .into_iter()
        .find(|body| body["req_1"]["method"] == super::auth_refresh::LOGIN_METHOD)
        .expect("应发出微信续期请求");
    let param = &body["req_1"]["param"];
    assert_eq!(param["str_musicid"], "9876543210123");
    assert_eq!(param["refresh_token"], "fake-refresh");
    assert_eq!(param["refresh_key"], "fake-refresh-key");
    assert_eq!(param["openid"], "fake-openid");
    assert_eq!(body["comm"]["tmeLoginType"], 1);
}
