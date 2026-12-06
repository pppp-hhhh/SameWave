//! 酷狗歌单与账号的本地 wiremock 测试，不访问真实酷狗。

use super::test_support::test_config;
use super::KugouLivePlatform;
use music_core::{Platform, PlatformError, VipStatus};
use serde_json::{json, Value};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn mount_get(server: &MockServer, endpoint: &str, body: Value) {
    Mock::given(method("GET"))
        .and(path(endpoint))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_post(server: &MockServer, endpoint: &str, router: &str, body: Value) {
    Mock::given(method("POST"))
        .and(path(endpoint))
        .and(header("x-router", router))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn mount_track_page(server: &MockServer, begin_idx: usize, rows: Value) {
    Mock::given(method("GET"))
        .and(path("/pubsongs/v2/get_other_list_file_nofilt"))
        .and(query_param("begin_idx", begin_idx.to_string()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": 1,
            "error_code": 0,
            "data": { "info": rows }
        })))
        .mount(server)
        .await;
}

fn song_row(index: usize) -> Value {
    json!({
        "FileHash": format!("{index:032X}"),
        "SongName": format!("曲目{index}"),
        "SingerName": "测试歌手",
        "Duration": 200
    })
}

fn song_rows(range: std::ops::Range<usize>) -> Value {
    Value::Array(range.map(song_row).collect())
}

#[tokio::test]
async fn playlist_detail_maps_public_metadata_and_preview() {
    let server = MockServer::start().await;
    mount_post(
        &server,
        "/v3/get_list_info",
        "pubsongs.kugou.com",
        json!({
            "status": 1,
            "error_code": 0,
            "data": {
                "info": {
                    "global_collection_id": "gid-1",
                    "special_name": "华语经典",
                    "nickname": "酷狗用户",
                    "song_count": 2,
                    "intro": "测试歌单",
                    "tags": ["华语", "流行"],
                    "is_collect": 1,
                    "is_pri": 0,
                    "userid": 42,
                    "play_count": 123,
                    "songs": [{
                        "FileHash": "A1B2C3D4E5F6A1B2C3D4E5F6A1B2C3D4",
                        "SongName": "晴天",
                        "SingerName": "周杰伦",
                        "Duration": 269
                    }]
                }
            }
        }),
    )
    .await;

    let platform = KugouLivePlatform::new(test_config(server.uri(), Some("user-token"))).unwrap();
    let detail = platform
        .playlist_detail("gid-1")
        .await
        .expect("歌单详情应成功");
    assert_eq!(detail.playlist.playlist_id, "gid-1");
    assert_eq!(detail.playlist.title, "华语经典");
    assert_eq!(detail.playlist.creator.as_deref(), Some("酷狗用户"));
    assert_eq!(detail.playlist.track_count, Some(2));
    assert_eq!(detail.description.as_deref(), Some("测试歌单"));
    assert_eq!(detail.tags, vec!["华语", "流行"]);
    assert!(detail.subscribed);
    assert_eq!(detail.play_count, Some(123));
    assert_eq!(detail.tracks.len(), 1);
    assert_eq!(detail.tracks[0].title, "晴天");
    assert_eq!(detail.track_ids, vec!["a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4"]);
}

#[tokio::test]
async fn my_playlists_maps_user_list_shape() {
    let server = MockServer::start().await;
    mount_post(
        &server,
        "/v7/get_all_list",
        "cloudlist.service.kugou.com",
        json!({
            "status": 1,
            "error_code": 0,
            "data": {
                "info": [{
                    "listid": "list-1",
                    "listname": "我的通勤",
                    "list_create_username": "测试用户",
                    "song_count": 12,
                    "cover": "https://example.invalid/list.jpg"
                }, {
                    "listid": "list-2",
                    "listname": "深夜",
                    "song_count": 3
                }]
            }
        }),
    )
    .await;

    let platform = KugouLivePlatform::new(test_config(server.uri(), Some("user-token"))).unwrap();
    let playlists = platform.my_playlists(Some(2), 0).await.expect("应返回歌单");
    assert_eq!(playlists.len(), 2);
    assert_eq!(playlists[0].playlist_id, "list-1");
    assert_eq!(playlists[0].title, "我的通勤");
    assert_eq!(playlists[0].creator.as_deref(), Some("测试用户"));
    assert_eq!(playlists[0].track_count, Some(12));
    assert_eq!(playlists[1].title, "深夜");
}

#[tokio::test]
async fn playlist_tracks_falls_back_from_public_to_user_list() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/pubsongs/v2/get_other_list_file_nofilt",
        json!({
            "status": 0,
            "error_code": 0,
            "error": "公开歌单不存在"
        }),
    )
    .await;
    mount_post(
        &server,
        "/v4/get_list_all_file_v3",
        "cloudlist.service.kugou.com",
        json!({
            "status": 1,
            "error_code": 0,
            "data": {
                "info": [{
                    "FileHash": "A1B2C3D4E5F6A1B2C3D4E5F6A1B2C3D4",
                    "SongName": "夜曲",
                    "SingerName": "周杰伦",
                    "Duration": 226
                }]
            }
        }),
    )
    .await;

    let platform = KugouLivePlatform::new(test_config(server.uri(), Some("user-token"))).unwrap();
    let tracks = platform
        .playlist_tracks("list-1", 0, Some(10))
        .await
        .expect("应回退到用户歌单接口");
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].title, "夜曲");
    assert_eq!(tracks[0].artists[0].name, "周杰伦");
    assert_eq!(tracks[0].duration_secs, 226);
}

#[tokio::test]
async fn playlist_tracks_maps_real_public_song_shape() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/pubsongs/v2/get_other_list_file_nofilt",
        json!({
            "status": 1,
            "error_code": 0,
            "data": {
                "info": [{
                    "name": "张信哲 - 别怕我伤心",
                    "hash": "4FF6A1B2C3D4E5F6A1B2C3D4E5F6A1B2",
                    "timelen": 291866,
                    "singerinfo": [{ "name": "张信哲" }],
                    "albuminfo": { "name": "等待" },
                    "cover": "http://imge.kugou.com/stdmusic/20200101/cover.jpg"
                }]
            }
        }),
    )
    .await;

    let platform = KugouLivePlatform::new(test_config(server.uri(), Some("user-token"))).unwrap();
    let tracks = platform
        .playlist_tracks("list-1", 0, Some(10))
        .await
        .expect("公开歌单曲目应成功");
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].title, "别怕我伤心");
    assert_eq!(tracks[0].artists[0].name, "张信哲");
    assert_eq!(tracks[0].album.as_deref(), Some("等待"));
    assert_eq!(tracks[0].duration_secs, 291);
    assert_eq!(
        tracks[0].cover_url.as_deref(),
        Some("http://imge.kugou.com/stdmusic/20200101/cover.jpg")
    );
}

#[tokio::test]
async fn account_reads_vip_without_exposing_token() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/v1/get_union_vip",
        json!({
            "status": 1,
            "error_code": 0,
            "data": { "vip_type": 1 }
        }),
    )
    .await;
    mount_post(
        &server,
        "/v7/get_all_list",
        "cloudlist.service.kugou.com",
        json!({
            "status": 1,
            "error_code": 0,
            "data": {
                "info": [{
                    "listid": "liked",
                    "listname": "我喜欢",
                    "song_count": 36
                }, {
                    "listid": "list-1",
                    "listname": "通勤",
                    "song_count": 12
                }]
            }
        }),
    )
    .await;

    let platform = KugouLivePlatform::new(test_config(server.uri(), Some("user-token"))).unwrap();
    let account = platform.account().await.expect("账号信息应成功");
    assert_eq!(account.source, music_core::PlatformId::Kugou);
    assert_eq!(account.user_id, "42");
    assert_eq!(account.nickname, "测试用户");
    assert_eq!(account.vip, VipStatus::Vip);
    assert_eq!(account.playlist_count, Some(2));
    assert_eq!(account.liked_count, Some(36));
    assert!(!format!("{account:?}").contains("user-token"));
}

#[tokio::test]
async fn account_survives_expired_vip_token() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/v1/get_union_vip",
        json!({
            "status": 0,
            "error_code": 20017,
            "error_msg": "登录信息失效"
        }),
    )
    .await;
    mount_post(
        &server,
        "/v7/get_all_list",
        "cloudlist.service.kugou.com",
        json!({
            "status": 0,
            "error_code": 20017,
            "error_msg": "登录信息失效"
        }),
    )
    .await;

    let platform = KugouLivePlatform::new(test_config(server.uri(), Some("user-token"))).unwrap();
    let account = platform.account().await.expect("本地账号信息仍应可用");
    assert_eq!(account.user_id, "42");
    assert_eq!(account.nickname, "测试用户");
    assert_eq!(account.vip, VipStatus::Unknown);
    assert_eq!(account.playlist_count, None);
    assert_eq!(account.liked_count, None);
}

#[tokio::test]
async fn my_playlists_expired_token_is_unauthorized() {
    let server = MockServer::start().await;
    mount_post(
        &server,
        "/v7/get_all_list",
        "cloudlist.service.kugou.com",
        json!({
            "status": 0,
            "error_code": 20017,
            "error_msg": "登录信息失效"
        }),
    )
    .await;

    let platform = KugouLivePlatform::new(test_config(server.uri(), Some("user-token"))).unwrap();
    let error = platform
        .my_playlists(Some(1), 0)
        .await
        .expect_err("过期 token 应返回未登录");
    assert!(matches!(error, PlatformError::Unauthorized { .. }));
}

#[tokio::test]
async fn account_requires_login() {
    let server = MockServer::start().await;
    let platform = KugouLivePlatform::new(test_config(server.uri(), None)).unwrap();
    let error = platform.account().await.expect_err("匿名账号应失败");
    assert!(matches!(error, PlatformError::Unauthorized { .. }));
}

#[tokio::test]
async fn public_tracks_skip_shield_placeholders() {
    let server = MockServer::start().await;
    mount_get(
        &server,
        "/pubsongs/v2/get_other_list_file_nofilt",
        json!({
            "status": 1,
            "error_code": 0,
            "data": {
                "count": 3,
                "songs": [{
                    "FileHash": "A1B2C3D4E5F6A1B2C3D4E5F6A1B2C3D4",
                    "SongName": "可用曲目",
                    "SingerName": "测试歌手",
                    "Duration": 200
                }, {
                    "fileid": 56,
                    "shield": 1
                }, {
                    "FileHash": "B1B2C3D4E5F6A1B2C3D4E5F6A1B2C3D4",
                    "SongName": "另一首",
                    "SingerName": "测试歌手",
                    "Duration": 210
                }]
            }
        }),
    )
    .await;

    let platform = KugouLivePlatform::new(test_config(server.uri(), Some("user-token"))).unwrap();
    let tracks = platform
        .playlist_tracks("collection-test", 0, None)
        .await
        .expect("应返回可用曲目");
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].title, "可用曲目");
    assert_eq!(tracks[1].title, "另一首");
}

#[tokio::test]
async fn public_tracks_continue_after_short_page_and_shield_rows() {
    let server = MockServer::start().await;
    let mut short_page = song_rows(60..88);
    short_page
        .as_array_mut()
        .expect("测试页应为数组")
        .push(json!({ "fileid": 56, "shield": 1 }));

    mount_track_page(&server, 0, song_rows(0..30)).await;
    mount_track_page(&server, 30, song_rows(30..60)).await;
    mount_track_page(&server, 60, short_page).await;
    mount_track_page(&server, 89, song_rows(89..119)).await;
    mount_track_page(&server, 119, song_rows(119..147)).await;
    mount_track_page(&server, 118, song_rows(118..146)).await;
    mount_track_page(&server, 146, json!([])).await;
    mount_track_page(&server, 147, json!([])).await;

    let platform = KugouLivePlatform::new(test_config(server.uri(), Some("user-token"))).unwrap();
    let tracks = platform
        .playlist_tracks("collection-test", 0, None)
        .await
        .expect("应继续拉取短页之后的曲目");
    assert_eq!(tracks.len(), 146);
    assert_eq!(
        tracks.last().map(|track| track.title.as_str()),
        Some("曲目146")
    );

    let tail = platform
        .playlist_tracks("collection-test", 118, Some(40))
        .await
        .expect("偏移应继续读取尾部");
    assert_eq!(tail.len(), 28);
    assert_eq!(tail[0].title, "曲目118");
    assert_eq!(
        tail.last().map(|track| track.title.as_str()),
        Some("曲目145")
    );
}

#[test]
fn square_category_accepts_netease_names_and_category_ids() {
    use super::playlist::category_id;

    for (name, expected) in [
        ("华语", 84),
        ("国语", 84),
        ("流行", 9),
        ("古风", 574),
        ("民谣", 83),
        ("摇滚", 27),
        ("电子", 33),
        ("说唱", 31),
        ("轻音乐", 34),
        ("粤语", 19),
        ("日语", 21),
        ("韩语", 23),
        ("全部", 0),
    ] {
        assert_eq!(category_id(name).expect("分类别名应有效"), expected);
    }
    assert_eq!(category_id("84").expect("数字分类应有效"), 84);
    assert!(category_id("不存在的分类").is_err());
}
