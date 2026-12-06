//! QQ 长音频 / 播客的离线 fixture 测试。

use super::album;
use super::config::QqLiveConfig;
use super::podcast;
use super::QqLivePlatform;
use crate::qq::auth::QqAuth;
use serde_json::{json, Value};
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const API_PATH: &str = "/cgi-bin/musicu.fcg";
const PODCAST_ID: &str = "17314215";
const PODCAST_MID: &str = "003SxDb736otbp";
const EPISODE_MID: &str = "001icSoh3hyO6w";

fn platform(server: &MockServer) -> QqLivePlatform {
    QqLivePlatform::new(QqLiveConfig::new(
        format!("{}{API_PATH}", server.uri()),
        QqAuth::default(),
        false,
    ))
    .expect("QQ live 平台应可初始化")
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

async fn requests(server: &MockServer) -> Vec<(Request, Value)> {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|request| {
            serde_json::from_slice(&request.body)
                .ok()
                .map(|body| (request, body))
        })
        .collect()
}

#[tokio::test]
async fn long_audio_list_maps_anchor_description_and_cover() {
    let server = MockServer::start().await;
    mount_post(
        &server,
        podcast::LIST_MODULE,
        json!({
            "code": 0,
            "req_0": {
                "code": 0,
                "data": {
                    "radioList": [{
                        "id": PODCAST_ID,
                        "title": "Traveler Sound Walk 声音漫步",
                        "subtitle": "悦游原声带",
                        "cover": "https://y.gtimg.cn/cover.jpg",
                        "cnt": 5125355,
                        "miscellany": {
                            "anchor": "悦游原声带",
                            "recommend": "带您慢慢走，在旅行中听见城市的声音。"
                        }
                    }, {
                        "id": "",
                        "title": "跳过空 ID"
                    }]
                }
            }
        }),
    )
    .await;

    let radios = platform(&server)
        .podcasts(2)
        .await
        .expect("长音频列表应成功");
    assert_eq!(radios.len(), 1);
    assert_eq!(radios[0].radio_id, PODCAST_ID);
    assert_eq!(radios[0].name, "Traveler Sound Walk 声音漫步");
    assert_eq!(radios[0].host.as_deref(), Some("悦游原声带"));
    assert_eq!(
        radios[0].cover_url.as_deref(),
        Some("https://y.gtimg.cn/cover.jpg")
    );
    assert_eq!(
        radios[0].description.as_deref(),
        Some("带您慢慢走，在旅行中听见城市的声音。")
    );
    assert_eq!(radios[0].program_count, None);

    let bodies = requests(&server).await;
    let list_request = bodies
        .iter()
        .find(|(_, body)| body["req_0"]["module"] == podcast::LIST_MODULE)
        .expect("应发出长音频列表请求");
    assert_eq!(list_request.1["req_0"]["param"]["pos"], 6);
}

#[tokio::test]
async fn podcast_tracks_reuse_album_endpoints_and_trim_to_limit() {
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
                        "albumID": 17_314_215,
                        "albumMid": PODCAST_MID,
                        "albumName": "Traveler Sound Walk 声音漫步"
                    },
                    "singer": {
                        "singerList": [{ "mid": "004X3CcO21W2ko", "name": "悦游原声带" }]
                    }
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
                    "albumMid": PODCAST_MID,
                    "totalNum": 2,
                    "songList": [
                        { "songInfo": {
                            "id": 296327663,
                            "mid": EPISODE_MID,
                            "name": "阮经天·厦门声音漫步",
                            "interval": 448,
                            "singer": [{ "mid": "004X3CcO21W2ko", "name": "悦游原声带" }],
                            "album": { "mid": PODCAST_MID, "name": "Traveler Sound Walk 声音漫步" }
                        } },
                        { "songInfo": {
                            "id": 300213647,
                            "mid": "001qAyaJ1aZXSw",
                            "name": "白敬亭·北京声音漫步",
                            "interval": 410,
                            "singer": [{ "mid": "004X3CcO21W2ko", "name": "悦游原声带" }],
                            "album": { "mid": PODCAST_MID, "name": "Traveler Sound Walk 声音漫步" }
                        } }
                    ]
                }
            }
        }),
    )
    .await;

    let tracks = platform(&server)
        .podcast_tracks(PODCAST_ID, 1)
        .await
        .expect("播客节目应成功");
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].source_id, EPISODE_MID);
    assert_eq!(tracks[0].title, "阮经天·厦门声音漫步");
    assert_eq!(tracks[0].duration_secs, 448);

    let bodies = requests(&server).await;
    let album_request = bodies
        .iter()
        .find(|(_, body)| body["req_0"]["module"] == album::DETAIL_MODULE)
        .expect("应把长音频 ID 当专辑 ID 查询");
    assert_eq!(album_request.1["req_0"]["param"]["albumId"], 17_314_215);
}
