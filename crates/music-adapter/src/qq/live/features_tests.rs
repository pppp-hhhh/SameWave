//! 广场、推荐、电台、搜索建议与热搜的离线测试。

use super::config::QqLiveConfig;
use super::playlist;
use super::radio;
use super::rank;
use super::recommend;
use super::suggest;
use super::QqLivePlatform;
use crate::qq::auth::QqAuth;
use music_core::{Platform, PlatformError};
use serde_json::{json, Value};
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const API_PATH: &str = "/cgi-bin/musicu.fcg";
const SONGMID: &str = "0039MnYb0qxYhV";

fn auth(logged_in: bool) -> QqAuth {
    if logged_in {
        QqAuth::from_cookie("uin=o123456; qm_keyst=fake-key; skey=fake-skey")
    } else {
        QqAuth::default()
    }
}

fn platform(server: &MockServer, logged_in: bool) -> QqLivePlatform {
    let endpoint = format!("{}{}", server.uri(), API_PATH);
    QqLivePlatform::new(QqLiveConfig::new(endpoint, auth(logged_in), false))
        .expect("QQ live 平台应可初始化")
}

fn song(name: &str) -> Value {
    json!({
        "id": 123456,
        "mid": SONGMID,
        "name": name,
        "interval": 269,
        "singer": [{ "mid": "singer-mid", "name": "周杰伦", "title": "周杰伦" }],
        "album": { "mid": "album-mid", "name": "叶惠美", "title": "叶惠美" }
    })
}

async fn mount(server: &MockServer, key: &str, module: &str, body: Value) {
    let matcher = json!({ key: { "module": module } });
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(matcher))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_method(server: &MockServer, module: &str, rpc_method: &str, body: Value) {
    let matcher = json!({ "req_0": { "module": module, "method": rpc_method } });
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(matcher))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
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

#[tokio::test]
async fn playlist_square_maps_basic_and_uses_offset_as_from() {
    let server = MockServer::start().await;
    mount(
        &server,
        "req_0",
        playlist::SQUARE_MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "List": [{
                        "Playlist": {
                            "basic": {
                                "tid": 1169459379,
                                "dirid": 0,
                                "title": "华语经典",
                                "cover": {
                                    "small_url": "https://example.invalid/s.jpg",
                                    "medium_url": "https://example.invalid/m.jpg",
                                    "big_url": "https://example.invalid/b.jpg"
                                },
                                "creator": { "nick": "狂人张三", "uin": "10001" },
                                "song_cnt": 42
                            }
                        }
                    }]
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, false);

    let playlists = platform
        .playlist_square(5, 10)
        .await
        .expect("歌单广场应成功");
    assert_eq!(playlists.len(), 1);
    assert_eq!(playlists[0].playlist_id, "1169459379");
    assert_eq!(playlists[0].title, "华语经典");
    assert_eq!(playlists[0].creator.as_deref(), Some("狂人张三"));
    assert_eq!(
        playlists[0].cover_url.as_deref(),
        Some("https://example.invalid/b.jpg")
    );
    assert_eq!(playlists[0].track_count, Some(42));

    let bodies = requests(&server).await;
    assert_eq!(bodies[0]["req_0"]["param"]["From"], 10);
    assert_eq!(bodies[0]["req_0"]["param"]["Size"], 5);
}

#[tokio::test]
async fn toplist_lists_groups_and_reads_detail_with_top_prefix() {
    let server = MockServer::start().await;
    mount_method(
        &server,
        rank::MODULE,
        rank::METHOD_ALL,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "group": [{
                        "groupName": "巅峰榜",
                        "toplist": [{
                            "topId": 26,
                            "title": "热歌榜",
                            "intro": "1. 榜单定义：<br>2. 更新频率：每日",
                            "listenNum": 20000000,
                            "totalNum": 300,
                            "headPicUrl": "https://example.invalid/top.jpg"
                        }]
                    }]
                }
            }
        }),
    )
    .await;
    mount_method(
        &server,
        rank::MODULE,
        rank::METHOD_DETAIL,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "data": {
                        "topId": 26,
                        "title": "热歌榜",
                        "intro": "1. 榜单定义：<br>2. 更新频率：每日",
                        "listenNum": 20000000,
                        "totalNum": 1
                    },
                    "songInfoList": [song("晴天")]
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, false);

    let playlists = platform.toplist().await.expect("榜单列表应成功");
    assert_eq!(playlists.len(), 1);
    assert_eq!(playlists[0].playlist_id, "top:26");
    assert_eq!(playlists[0].title, "热歌榜");
    assert_eq!(playlists[0].creator.as_deref(), Some("QQ音乐 · 巅峰榜"));
    assert_eq!(playlists[0].track_count, Some(300));

    let (detail, tracks) = platform
        .playlist_detail_with_tracks("top:26")
        .await
        .expect("榜单详情应成功");
    assert_eq!(detail.playlist.playlist_id, "top:26");
    assert_eq!(
        detail.description.as_deref(),
        Some("1. 榜单定义： 2. 更新频率：每日")
    );
    assert_eq!(detail.play_count, Some(20_000_000));
    assert_eq!(detail.track_ids, vec![SONGMID]);
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].title, "晴天");

    let bodies = requests(&server).await;
    assert_eq!(bodies[0]["req_0"]["method"], rank::METHOD_ALL);
    assert_eq!(bodies[1]["req_0"]["param"]["topId"], 26);
    assert_eq!(bodies[1]["req_0"]["param"]["offset"], 0);
}

#[tokio::test]
async fn daily_recommendation_follows_feed_card() {
    let server = MockServer::start().await;
    mount(
        &server,
        "req_1",
        recommend::FEED_MODULE,
        json!({
            "code": 0,
            "req_1": {
                "code": 0,
                "data": {
                    "v_shelf": [{
                        "v_niche": [{
                            "v_card": [{
                                "type": 500,
                                "subtype": 510,
                                "id": "7591636901",
                                "title": "每日30首"
                            }]
                        }]
                    }]
                }
            }
        }),
    )
    .await;
    mount(
        &server,
        "req_0",
        playlist::MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "dirinfo": {
                        "id": 7591636901i64,
                        "title": "每日30首",
                        "songnum": 1
                    },
                    "songlist": [song("晴天")],
                    "total_song_num": 1,
                    "hasmore": 0
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, true);

    let tracks = platform
        .daily_recommendations(10)
        .await
        .expect("每日推荐应成功");
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].source_id, SONGMID);
    assert_eq!(tracks[0].title, "晴天");

    let bodies = requests(&server).await;
    assert_eq!(bodies.len(), 2);
    assert_eq!(bodies[0]["req_1"]["module"], recommend::FEED_MODULE);
    assert_eq!(bodies[1]["req_0"]["module"], playlist::MODULE);
    assert_eq!(bodies[1]["req_0"]["param"]["disstid"], 7591636901i64);
}

#[tokio::test]
async fn daily_recommendation_requires_login() {
    let server = MockServer::start().await;
    let platform = platform(&server, false);

    let error = platform
        .daily_recommendations(10)
        .await
        .expect_err("匿名不应拿到每日推荐");
    assert!(matches!(error, PlatformError::Unauthorized { .. }));
    assert!(requests(&server).await.is_empty());
}

#[tokio::test]
async fn personal_fm_maps_tracks() {
    let server = MockServer::start().await;
    mount(
        &server,
        "req_0",
        recommend::FM_MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "tracks": [song("稻香"), song("七里香")]
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, true);

    let tracks = platform.personal_fm(5).await.expect("私人 FM 应成功");
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].title, "稻香");
    assert_eq!(tracks[1].title, "七里香");

    let bodies = requests(&server).await;
    assert_eq!(bodies[0]["req_0"]["param"]["id"], 99);
    assert_eq!(bodies[0]["req_0"]["param"]["num"], 5);
}

#[tokio::test]
async fn personal_fm_requires_login() {
    let server = MockServer::start().await;
    let platform = platform(&server, false);

    let error = platform
        .personal_fm(5)
        .await
        .expect_err("匿名不应拿到私人 FM");
    assert!(matches!(error, PlatformError::Unauthorized { .. }));
}

#[tokio::test]
async fn radio_list_flattens_groups() {
    let server = MockServer::start().await;
    mount(
        &server,
        "req_0",
        radio::MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "radio_list": [{
                        "id": 1,
                        "title": "推荐",
                        "group_type": 1,
                        "list": [{
                            "id": 99,
                            "title": "猜你喜欢",
                            "listenNum": 1234,
                            "listenDesc": "根据你的口味生成",
                            "pic_url": "https://example.invalid/radio.jpg"
                        }]
                    }]
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, true);

    let radios = platform.radios(10).await.expect("电台列表应成功");
    assert_eq!(radios.len(), 1);
    assert_eq!(radios[0].radio_id, "99");
    assert_eq!(radios[0].name, "猜你喜欢");
    assert_eq!(radios[0].description.as_deref(), Some("根据你的口味生成"));
    assert_eq!(
        radios[0].cover_url.as_deref(),
        Some("https://example.invalid/radio.jpg")
    );
}

#[tokio::test]
async fn radio_tracks_maps_track_list() {
    let server = MockServer::start().await;
    mount(
        &server,
        "req_0",
        radio::MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "id": 199,
                    "track_list": [song("晴天")]
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, true);

    let tracks = platform
        .radio_tracks("199", 10)
        .await
        .expect("电台曲目应成功");
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].source_id, SONGMID);
    assert_eq!(tracks[0].title, "晴天");

    let bodies = requests(&server).await;
    assert_eq!(bodies[0]["req_0"]["param"]["id"], 199);
}

#[tokio::test]
async fn suggestions_dedup_and_limit() {
    let server = MockServer::start().await;
    mount(
        &server,
        "req_0",
        suggest::SMARTBOX_MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "items": [
                        { "hint": "晴天" },
                        { "hint": "晴天" },
                        { "hint": "晴天 - 周杰伦" }
                    ]
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, false);

    let hints = platform
        .search_suggestions("晴天", 10)
        .await
        .expect("搜索建议应成功");
    assert_eq!(hints, vec!["晴天", "晴天 - 周杰伦"]);
}

#[tokio::test]
async fn hot_searches_reads_vec_hotkey() {
    let server = MockServer::start().await;
    mount(
        &server,
        "req_0",
        suggest::HOTKEY_MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "vec_hotkey": [
                        { "query": "晴天" },
                        { "query": "青花瓷" }
                    ]
                }
            }
        }),
    )
    .await;
    let platform = platform(&server, false);

    let words = platform.hot_searches(10).await.expect("热搜应成功");
    assert_eq!(words, vec!["晴天", "青花瓷"]);
}

#[tokio::test]
async fn square_business_error_is_not_silently_empty() {
    let server = MockServer::start().await;
    mount(
        &server,
        "req_0",
        playlist::SQUARE_MODULE,
        json!({
            "code": 0,
            "req_0": { "code": 1000, "msg": "login required" }
        }),
    )
    .await;
    let platform = platform(&server, false);

    let error = platform
        .playlist_square(5, 0)
        .await
        .expect_err("业务错误应向上返回");
    assert!(matches!(error, PlatformError::Unauthorized { .. }));
}

#[tokio::test]
async fn square_null_list_is_empty_not_parse_error() {
    let server = MockServer::start().await;
    mount(
        &server,
        "req_0",
        playlist::SQUARE_MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": { "List": null }
            }
        }),
    )
    .await;
    let platform = platform(&server, false);

    let playlists = platform
        .playlist_square(5, 0)
        .await
        .expect("空列表不应解析失败");
    assert!(playlists.is_empty());
}
