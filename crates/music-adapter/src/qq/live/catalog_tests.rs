//! 专辑与歌手详情的离线测试。

use super::album;
use super::artist;
use super::config::QqLiveConfig;
use super::QqLivePlatform;
use crate::qq::auth::QqAuth;
use serde_json::{json, Value};
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const API_PATH: &str = "/cgi-bin/musicu.fcg";
const ALBUM_MID: &str = "000MkMni19ClKG";
const ARTIST_MID: &str = "0025NhlN2yWrP4";

fn platform(server: &MockServer) -> QqLivePlatform {
    let endpoint = format!("{}{}", server.uri(), API_PATH);
    let config = QqLiveConfig::new(endpoint, QqAuth::default(), false).with_desc_endpoint(format!(
        "{}/splcloud/fcgi-bin/fcg_get_singer_desc.fcg",
        server.uri()
    ));
    QqLivePlatform::new(config).expect("QQ live 平台应可初始化")
}

async fn mount_post(server: &MockServer, module: &str, body: Value) {
    Mock::given(method("POST"))
        .and(path(API_PATH))
        .and(body_partial_json(json!({
            "req_0": { "module": module }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

fn song(name: &str, mid: &str) -> Value {
    json!({
        "id": 97781,
        "mid": mid,
        "name": name,
        "interval": 291,
        "type": 0,
        "singer": [{ "mid": ARTIST_MID, "name": "周杰伦", "title": "周杰伦" }],
        "album": { "mid": ALBUM_MID, "name": "叶惠美", "title": "叶惠美" }
    })
}

#[tokio::test]
async fn album_detail_maps_metadata_and_tracks() {
    let server = MockServer::start().await;
    mount_post(
        &server,
        album::DETAIL_MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "basicInfo": {
                        "albumID": 8220,
                        "albumMid": ALBUM_MID,
                        "albumName": "叶惠美",
                        "desc": "周杰伦第四张专辑",
                        "publishDate": "2003-07-31",
                        "albumTranName": "Ye Hui Mei"
                    },
                    "singer": {
                        "singerList": [{ "mid": ARTIST_MID, "name": "周杰伦", "title": "周杰伦" }]
                    },
                    "company": { "name": "杰威尔音乐有限公司" }
                }
            }
        }),
    )
    .await;
    mount_post(
        &server,
        album::SONGS_MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "albumMid": ALBUM_MID,
                    "totalNum": 2,
                    "songList": [
                        { "songInfo": song("双刀", "003BkwkH0iS8Ko") },
                        { "songInfo": song("梯田", "000P0AxP15jei5") }
                    ]
                }
            }
        }),
    )
    .await;

    let detail = platform(&server)
        .album_detail(ALBUM_MID)
        .await
        .expect("专辑详情应成功");

    assert_eq!(detail.album.album_id, ALBUM_MID);
    assert_eq!(detail.album.title, "叶惠美");
    assert_eq!(detail.album.artists[0].name, "周杰伦");
    assert_eq!(detail.album.song_count, Some(2));
    assert_eq!(detail.aliases, vec!["Ye Hui Mei"]);
    assert_eq!(detail.description.as_deref(), Some("周杰伦第四张专辑"));
    assert_eq!(detail.publish_time_ms, Some(1_059_609_600_000));
    assert_eq!(detail.company.as_deref(), Some("杰威尔音乐有限公司"));
    assert_eq!(detail.tracks.len(), 2);
    assert_eq!(detail.tracks[0].title, "双刀");
    assert_eq!(detail.tracks[0].source_id, "003BkwkH0iS8Ko");
}

#[tokio::test]
async fn album_numeric_id_uses_album_id_parameter() {
    let server = MockServer::start().await;
    mount_post(
        &server,
        album::DETAIL_MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "basicInfo": {
                        "albumID": 8220,
                        "albumMid": ALBUM_MID,
                        "albumName": "叶惠美"
                    },
                    "singer": { "singerList": [] }
                }
            }
        }),
    )
    .await;
    mount_post(
        &server,
        album::SONGS_MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": { "totalNum": 0, "songList": [] }
            }
        }),
    )
    .await;

    platform(&server)
        .album_detail("8220")
        .await
        .expect("数字专辑 ID 应成功");

    let bodies: Vec<Value> = server
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|request| serde_json::from_slice(&request.body).ok())
        .collect();
    let detail = bodies
        .iter()
        .find(|body| body["req_0"]["module"] == album::DETAIL_MODULE)
        .expect("应发出专辑详情请求");
    assert_eq!(detail["req_0"]["param"]["albumId"], 8220);
    assert!(detail["req_0"]["param"].get("albumMid").is_none());
}

#[tokio::test]
async fn artist_detail_maps_profile_hot_songs_albums_and_description() {
    let server = MockServer::start().await;
    mount_post(
        &server,
        artist::DETAIL_MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "singer_list": [{
                        "basic_info": {
                            "singer_mid": ARTIST_MID,
                            "name": "周杰伦"
                        },
                        "ex_info": {
                            "desc": "",
                            "foreign_name": "Jay Chou"
                        }
                    }]
                }
            }
        }),
    )
    .await;
    mount_post(
        &server,
        artist::SONGS_MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "singerMid": ARTIST_MID,
                    "totalNum": 1012,
                    "songList": [
                        { "songInfo": song("晴天", "0039MnYb0qxYhV") },
                        { "songInfo": song("夜曲", "001zMQr71F1Qo8") }
                    ]
                }
            }
        }),
    )
    .await;
    mount_post(
        &server,
        artist::ALBUMS_MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "singerMid": ARTIST_MID,
                    "total": 43,
                    "albumList": [{
                        "albumID": 87495226,
                        "albumMid": "0041WVfh2vtlJE",
                        "albumName": "周杰伦的床边故事",
                        "totalNum": 10
                    }]
                }
            }
        }),
    )
    .await;
    Mock::given(method("GET"))
        .and(path("/splcloud/fcgi-bin/fcg_get_singer_desc.fcg"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"<?xml version="1.0" encoding="utf-8"?>
<result><data><info>
<desc><![CDATA[周杰伦，华语流行男歌手。]]></desc>
<basic>
<item><key><![CDATA[外文名]]></key><value><![CDATA[Jay Chou]]></value></item>
<item><key><![CDATA[别名]]></key><value><![CDATA[周董]]></value></item>
</basic>
</info></data></result>"#,
        ))
        .mount(&server)
        .await;

    let detail = platform(&server)
        .artist_detail(ARTIST_MID)
        .await
        .expect("歌手详情应成功");

    assert_eq!(detail.artist.artist_id, ARTIST_MID);
    assert_eq!(detail.artist.name, "周杰伦");
    assert_eq!(detail.aliases, vec!["Jay Chou", "周董"]);
    assert_eq!(
        detail.description.as_deref(),
        Some("周杰伦，华语流行男歌手。")
    );
    assert_eq!(detail.music_count, Some(1012));
    assert_eq!(detail.album_count, Some(43));
    assert_eq!(detail.hot_songs.len(), 2);
    assert!(detail.hot_songs_more);
    assert_eq!(detail.hot_songs[0].title, "晴天");
    assert_eq!(detail.albums.len(), 1);
    assert_eq!(detail.albums[0].title, "周杰伦的床边故事");
    assert_eq!(detail.albums[0].artists[0].name, "周杰伦");
    assert!(detail.albums_more);
}

#[tokio::test]
async fn artist_missing_profile_is_a_clear_error() {
    let server = MockServer::start().await;
    mount_post(
        &server,
        artist::DETAIL_MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": { "singer_list": [] }
            }
        }),
    )
    .await;

    let error = platform(&server)
        .artist_detail(ARTIST_MID)
        .await
        .expect_err("缺少歌手资料应报错");
    assert!(error.to_string().contains("歌手"));
}
