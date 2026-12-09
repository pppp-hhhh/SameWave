//! 详情、评论、榜单、推荐、账号与歌单写操作的离线 fixture 测试。
//!
//! 所有请求都发往 wiremock；token、盐值与设备标识均为假值。

use super::test_support::test_config;
use super::{
    comment, detail, mv, playlist, playlist_write, radio, rank, recommend, similar, suggest, user,
};
use music_core::{CommentSort, Quality, Track};
use serde_json::{json, Value};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn ok(data: Value) -> Value {
    json!({ "status": 1, "error_code": 0, "data": data })
}

async fn mount(server: &MockServer, method_name: &str, endpoint: &str, data: Value) {
    Mock::given(method(method_name))
        .and(path(endpoint))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok(data)))
        .mount(server)
        .await;
}

fn track(hash: &str) -> Track {
    Track {
        source: music_core::PlatformId::Kugou,
        source_id: hash.into(),
        title: "晴天".into(),
        artists: vec![music_core::Artist::new("周杰伦")],
        album: Some("叶惠美".into()),
        album_id: Some("album-1".into()),
        duration_secs: 269,
        cover_url: None,
        credits: Default::default(),
    }
}

#[tokio::test]
async fn song_detail_maps_real_case_fields() {
    let server = MockServer::start().await;
    mount(
        &server,
        "POST",
        detail::ENDPOINT_SONG,
        json!([{
            "Hash": "A1B2",
            "SongName": "晴天",
            "Authors": [{ "AuthorName": "周杰伦" }],
            "AlbumID": 123,
            "AlbumAudioID": 456,
            "MixSongID": 456,
            "Duration": 269,
            "Image": "https://img.example/cover.jpg",
            "Lyricist": "方文山",
            "Composer": "周杰伦"
        }]),
    )
    .await;
    let config = test_config(server.uri(), Some("token"));
    let client = super::client::KugouClient::new(&config).unwrap();
    let meta = detail::song(&client, &config, &track("a1b2"))
        .await
        .unwrap();
    assert_eq!(meta.track.source_id, "a1b2");
    assert_eq!(meta.track.duration_secs, 269);
    assert_eq!(meta.album_id.as_deref(), Some("123"));
    assert_eq!(meta.track.credits.lyricists, vec!["方文山"]);
    assert!(server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .all(|request| request.url.query_pairs().any(|(key, _)| key == "signature")));
}

#[tokio::test]
async fn song_detail_falls_back_to_search_metadata() {
    let server = MockServer::start().await;
    mount(
        &server,
        "POST",
        detail::ENDPOINT_SONG,
        json!([{
            "Hash": "A1B2",
            "audio_name": "周杰伦 - 晴天",
            "timelength": "269000"
        }]),
    )
    .await;
    let config = test_config(server.uri(), Some("token"));
    let client = super::client::KugouClient::new(&config).unwrap();
    let source = Track {
        cover_url: Some("https://img.example/cover.jpg".into()),
        ..track("a1b2")
    };
    let meta = detail::song(&client, &config, &source).await.unwrap();
    assert_eq!(meta.track.title, "晴天");
    assert_eq!(meta.track.album.as_deref(), Some("叶惠美"));
    assert_eq!(meta.track.artists[0].name, "周杰伦");
    assert_eq!(
        meta.track.cover_url.as_deref(),
        Some("https://img.example/cover.jpg")
    );
}

#[tokio::test]
async fn album_detail_and_artist_detail_include_tracks() {
    let server = MockServer::start().await;
    mount(
        &server,
        "POST",
        detail::ENDPOINT_ALBUM,
        json!([{
            "album_id": "123",
            "album_name": "叶惠美",
            "authors": [{ "author_name": "周杰伦" }],
            "sizable_cover": "https://img.example/a.jpg",
            "publish_date": "2003-07-31",
            "intro": "第四张专辑"
        }]),
    )
    .await;
    mount(
        &server,
        "POST",
        detail::ENDPOINT_ALBUM_TRACKS,
        json!({
            "total": 1,
            "songs": [{
                "base": { "audio_name": "以父之名", "author_name": "周杰伦" },
                "audio_info": { "hash": "a1", "duration": 342047 },
                "album_info": {
                    "album_name": "叶惠美",
                    "cover": "https://img.example/a.jpg"
                },
                "authors": [{ "author_name": "周杰伦" }]
            }]
        }),
    )
    .await;
    mount(
        &server,
        "POST",
        detail::ENDPOINT_ARTIST,
        json!({ "author_id": "88", "author_name": "周杰伦", "avatar": "https://img.example/u.jpg" }),
    )
    .await;
    mount(
        &server,
        "GET",
        detail::ENDPOINT_ARTIST_TRACKS,
        json!({ "songs": [{
            "audio_name": "夜曲",
            "audio_info": { "hash": "b2", "timelength": 226000 },
            "album_info": { "album_name": "十一月的萧邦" },
            "authors": [{ "base": { "author_name": "周杰伦" } }]
        }] }),
    )
    .await;
    mount(
        &server,
        "POST",
        detail::ENDPOINT_ARTIST_ALBUMS,
        json!({ "info": [{ "album_id": "9", "album_name": "十一月的萧邦" }] }),
    )
    .await;

    let config = test_config(server.uri(), Some("token"));
    let client = super::client::KugouClient::new(&config).unwrap();
    let album = detail::album(&client, &config, "123").await.unwrap();
    assert_eq!(album.album.title, "叶惠美");
    assert_eq!(album.tracks.len(), 1);
    assert_eq!(album.tracks[0].source_id, "a1");
    assert_eq!(album.tracks[0].duration_secs, 342);
    let artist = detail::artist(&client, &config, "88").await.unwrap();
    assert_eq!(artist.artist.name, "周杰伦");
    assert_eq!(artist.hot_songs.len(), 1);
    assert_eq!(artist.hot_songs[0].title, "夜曲");
    assert_eq!(artist.hot_songs[0].duration_secs, 226);
    assert_eq!(artist.albums.len(), 1);
    let requests = server.received_requests().await.unwrap();
    assert!(requests.iter().any(|request| {
        request.url.path() == detail::ENDPOINT_ALBUM_TRACKS
            && request
                .headers
                .get("kg-tid")
                .is_some_and(|value| value == "255")
    }));
    assert!(requests.iter().any(|request| {
        request.url.path() == detail::ENDPOINT_ARTIST_TRACKS
            && request
                .headers
                .get("kg-tid")
                .is_some_and(|value| value == "36")
    }));
}

#[tokio::test]
async fn mv_detail_and_play_url_choose_requested_quality() {
    let server = MockServer::start().await;
    mount(
        &server,
        "POST",
        mv::ENDPOINT_DETAIL,
        json!([{
            "video_name": "晴天",
            "singer_name": "周杰伦",
            "timelength": 317400,
            "pic": "20200620174316264397.jpg",
            "cover": "https://img.example/mv.jpg",
            "hd_hash": "hd-hash",
            "hd_height": "720",
            "hd_filesize": "2142405",
            "fhd_hash": "fhd-hash",
            "fhd_height": "1080",
            "fhd_filesize": "4133418"
        }]),
    )
    .await;
    mount(
        &server,
        "GET",
        mv::ENDPOINT_URL,
        json!({
            "hd-hash": {
                "downurl": "https://cdn.example/720.mp4",
                "filesize": "84999924"
            },
            "fhd-hash": {
                "backupdownurl": ["https://cdn.example/1080.mp4"]
            }
        }),
    )
    .await;
    let config = test_config(server.uri(), Some("token"));
    let client = super::client::KugouClient::new(&config).unwrap();
    let detail = mv::detail(&client, &config, "mv1").await.unwrap();
    assert_eq!(detail.mv.title, "晴天");
    assert_eq!(detail.qualities.len(), 2);
    let play = mv::play_url(&client, &config, "mv1", 720).await.unwrap();
    assert_eq!(play.br, 720);
    assert!(play.url.ends_with("720.mp4"));
    assert_eq!(play.size, Some(84_999_924));
    let requests = server.received_requests().await.unwrap();
    let url_request = requests
        .iter()
        .find(|request| request.url.path() == mv::ENDPOINT_URL)
        .unwrap();
    assert!(url_request
        .url
        .query_pairs()
        .any(|(key, value)| key == "hash" && value == "hd-hash"));
}

#[tokio::test]
async fn comments_and_similar_songs_use_detail_ids() {
    let server = MockServer::start().await;
    mount(
        &server,
        "POST",
        detail::ENDPOINT_SONG,
        json!([{ "hash": "a1", "songname": "晴天", "mixsongid": 9001, "album_audio_id": 7007 }]),
    )
    .await;
    mount(
        &server,
        "POST",
        comment::ENDPOINT,
        json!({ "list": [{ "id": "c1", "content": "好听", "nickname": "小明", "like_count": 8, "addtime": 1700000000 }] }),
    )
    .await;
    mount(
        &server,
        "GET",
        similar::ENDPOINT,
        json!([{ "hash": "b1", "songname": "稻香", "duration": 223 }]),
    )
    .await;
    let config = test_config(server.uri(), Some("token"));
    let client = super::client::KugouClient::new(&config).unwrap();
    let comments = comment::fetch(&client, &config, &track("a1"), CommentSort::Hot, 5)
        .await
        .unwrap();
    assert_eq!(comments.len(), 1);
    assert_eq!(comments[0].content, "好听");
    assert_eq!(comments[0].target_id, "9001");
    let related = similar::fetch(&client, &config, &track("a1"), 5)
        .await
        .unwrap();
    assert_eq!(related.len(), 1);
    assert_eq!(related[0].title, "稻香");
}

#[tokio::test]
async fn comments_resolve_mixsongid_from_search_by_hash() {
    let server = MockServer::start().await;
    mount(
        &server,
        "POST",
        detail::ENDPOINT_SONG,
        json!([{
            "hash": "a1",
            "audio_name": "周杰伦 - 晴天",
            "audio_id": 20505418,
            "album_id": 123,
            "timelength": 269000
        }]),
    )
    .await;
    mount(
        &server,
        "GET",
        "/v2/search/song",
        json!({ "lists": [{
            "FileHash": "A1",
            "SongName": "晴天",
            "SingerName": "周杰伦",
            "MixSongID": 32100650
        }] }),
    )
    .await;
    mount(
        &server,
        "POST",
        comment::ENDPOINT,
        json!({ "list": [{
            "id": "c1",
            "content": "好听",
            "nickname": "小明",
            "like_count": 8,
            "addtime": 1700000000
        }] }),
    )
    .await;
    let config = test_config(server.uri(), Some("token"));
    let client = super::client::KugouClient::new(&config).unwrap();
    let comments = comment::fetch(&client, &config, &track("a1"), CommentSort::Hot, 5)
        .await
        .unwrap();
    assert_eq!(comments[0].target_id, "32100650");
    let search_request = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .find(|request| request.url.path() == "/v2/search/song")
        .unwrap();
    assert!(search_request
        .url
        .query_pairs()
        .any(|(key, value)| key == "keyword" && value.contains("晴天")));
}

#[tokio::test]
async fn rank_and_square_are_mapped_to_playlists() {
    let server = MockServer::start().await;
    mount(
        &server,
        "GET",
        rank::ENDPOINT_LIST,
        json!({ "data": { "info": [{
            "rankid": 1,
            "rankname": "酷狗飙升榜",
            "imgurl": "https://img.example/r.jpg",
            "extra": { "resp": { "all_total": 100 } }
        }] } }),
    )
    .await;
    mount(
        &server,
        "GET",
        rank::ENDPOINT_INFO,
        json!([{ "rankid": 1, "rankname": "酷狗飙升榜", "intro": "每小时更新" }]),
    )
    .await;
    mount(
        &server,
        "POST",
        rank::ENDPOINT_AUDIO,
        json!([{
            "name": "周杰伦 - 夜曲",
            "audio_info": { "hash_128": "r1", "duration_128": 226000 }
        }]),
    )
    .await;
    mount(
        &server,
        "POST",
        playlist::ENDPOINT_SQUARE,
        json!({
            "special_list": [{
                "specialid": 77,
                "specialname": "华语经典",
                "nickname": "酷狗用户",
                "songcount": 100
            }]
        }),
    )
    .await;
    let config = test_config(server.uri(), Some("token"));
    let client = super::client::KugouClient::new(&config).unwrap();
    let boards = rank::playlists(&client, 10).await.unwrap();
    assert_eq!(boards[0].title, "酷狗飙升榜");
    assert_eq!(boards[0].track_count, Some(100));
    let detail = rank::detail(&client, &config, "rank:1").await.unwrap();
    assert_eq!(detail.playlist.title, "酷狗飙升榜");
    assert_eq!(detail.tracks.len(), 1);
    assert_eq!(detail.tracks[0].title, "夜曲");
    assert_eq!(detail.tracks[0].artists[0].name, "周杰伦");
    assert_eq!(detail.tracks[0].duration_secs, 226);
    let square = playlist::square(&client, &config, "全部", "hot", 10, 0)
        .await
        .unwrap();
    assert_eq!(square[0].title, "华语经典");
}

fn rank_row(hash: &str) -> Value {
    json!({ "name": format!("歌曲 {hash}"), "hash": hash, "duration": 200 })
}

#[tokio::test]
async fn rank_tracks_keep_paging_after_a_page_with_placeholders() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(rank::ENDPOINT_AUDIO))
        .respond_with(|request: &wiremock::Request| {
            let body: Value = serde_json::from_slice(request.body.as_ref()).unwrap();
            let page = body.get("page").and_then(Value::as_u64).unwrap_or(1);
            let data = match page {
                1 => {
                    let mut rows = (0..28)
                        .map(|index| rank_row(&format!("p1-{index}")))
                        .collect::<Vec<_>>();
                    rows.push(json!({ "shield": 1 }));
                    rows.push(json!({ "name": "占位", "shield": 1 }));
                    Value::Array(rows)
                }
                2 => {
                    let mut rows = (0..4)
                        .map(|index| rank_row(&format!("p2-{index}")))
                        .collect::<Vec<_>>();
                    rows.push(json!({ "shield": 1 }));
                    Value::Array(rows)
                }
                _ => Value::Array(Vec::new()),
            };
            ResponseTemplate::new(200).set_body_json(ok(data))
        })
        .mount(&server)
        .await;
    let config = test_config(server.uri(), Some("token"));
    let client = super::client::KugouClient::new(&config).unwrap();
    let tracks = rank::playlist_tracks(&client, &config, "rank:1", 0, None)
        .await
        .unwrap();
    assert_eq!(tracks.len(), 32);
    let pages = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|request| request.url.path() == rank::ENDPOINT_AUDIO)
        .filter_map(|request| {
            let body: Value = serde_json::from_slice(request.body.as_ref()).ok()?;
            body.get("page").and_then(Value::as_u64)
        })
        .collect::<Vec<_>>();
    assert_eq!(pages, vec![1, 2]);
}

#[tokio::test]
async fn recommendations_and_search_helpers_parse_fixtures() {
    let server = MockServer::start().await;
    mount(
        &server,
        "POST",
        recommend::ENDPOINT_DAILY,
        json!([{ "hash": "d1", "songname": "每日推荐", "duration": 200 }]),
    )
    .await;
    mount(
        &server,
        "POST",
        recommend::ENDPOINT_FM,
        json!({ "data": [{ "rcmdlist": [{
            "hash": "F1",
            "name": "尚士达 - 预谋",
            "time": 134000,
            "trans_param": { "union_cover": "https://img.example/fm.jpg" }
        }] }] }),
    )
    .await;
    mount(
        &server,
        "GET",
        suggest::ENDPOINT_SUGGEST,
        json!([{
            "RecordDatas": [
                { "HintInfo": "晴天" },
                { "HintInfo": "晴天 周杰伦" },
            ],
        }]),
    )
    .await;
    mount(
        &server,
        "GET",
        suggest::ENDPOINT_HOT,
        json!([{ "keyword": "热搜一" }, { "keyword": "热搜二" }]),
    )
    .await;
    mount(
        &server,
        "POST",
        suggest::ENDPOINT_DEFAULT,
        json!({ "fallback": { "word": "默认搜索词" } }),
    )
    .await;
    let config = test_config(server.uri(), Some("token"));
    let client = super::client::KugouClient::new(&config).unwrap();
    let daily = recommend::daily(&client, &config, 5).await.unwrap();
    assert_eq!(daily.len(), 1);
    let fm = recommend::personal_fm(&client, &config, 5).await.unwrap();
    assert_eq!(fm.len(), 1);
    assert_eq!(fm[0].title, "预谋");
    assert_eq!(fm[0].artists[0].name, "尚士达");
    assert_eq!(fm[0].duration_secs, 134);
    assert_eq!(
        fm[0].cover_url.as_deref(),
        Some("https://img.example/fm.jpg")
    );
    let hints = suggest::suggestions(&client, "晴天", 5).await.unwrap();
    assert!(hints.contains(&"晴天".to_string()));
    let hot = suggest::hot_searches(&client, 5).await.unwrap();
    assert_eq!(hot.len(), 2);
    let default = suggest::default_keyword(&client, &config).await.unwrap();
    assert_eq!(default.as_deref(), Some("默认搜索词"));
}

#[tokio::test]
async fn scene_tracks_resolve_module_and_tag_from_scene_list() {
    let server = MockServer::start().await;
    mount(
        &server,
        "GET",
        "/scene/v1/scene/list",
        json!({ "data": { "list": [{
            "scene_id": 1,
            "title": "助眠专区",
            "music_tag": {
                "module_id": 595,
                "module_extra": [
                    { "tag_id": 42907, "tag_name": "快速入睡" },
                    { "tag_id": 42923, "tag_name": "纯音乐" }
                ]
            }
        }] } }),
    )
    .await;
    mount(
        &server,
        "POST",
        "/scene/v1/scene/audio_list",
        json!({ "data": { "list": [{
            "hash": "S1",
            "name": "Relax α Wave - Sound Asleep",
            "time": 131000
        }] } }),
    )
    .await;
    let config = test_config(server.uri(), Some("token"));
    let client = super::client::KugouClient::new(&config).unwrap();
    let tracks = recommend::scene_tracks(&client, &config, "1", None, None, 5)
        .await
        .unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].title, "Sound Asleep");
    assert_eq!(tracks[0].artists[0].name, "Relax α Wave");
    assert_eq!(tracks[0].duration_secs, 131);
    let request = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .find(|request| request.url.path() == "/scene/v1/scene/audio_list")
        .unwrap();
    assert!(request
        .url
        .query_pairs()
        .any(|(key, value)| key == "module_id" && value == "595"));
    assert!(request
        .url
        .query_pairs()
        .any(|(key, value)| key == "tag" && value == "42907"));
}

#[tokio::test]
async fn radio_and_long_audio_fixtures_are_mapped() {
    let server = MockServer::start().await;
    mount(
        &server,
        "POST",
        radio::ENDPOINT_FM_CLASS,
        json!({ "data": { "class_list": [{
            "classid": 1,
            "fmlist": [{
                "fmid": "12",
                "fmname": "晚安电台",
                "imgurl": "https://img.example/fm.jpg"
            }]
        }] } }),
    )
    .await;
    mount(
        &server,
        "POST",
        radio::ENDPOINT_FM_TRACKS,
        json!({ "data": [{
            "fmid": "12",
            "songs": [{
                "hash": "FM1",
                "name": "赵雷 - 晚安",
                "time": 180000,
                "trans_param": { "union_cover": "https://img.example/fm-song.jpg" }
            }]
        }] }),
    )
    .await;
    mount(
        &server,
        "GET",
        radio::ENDPOINT_LONG_LIST,
        json!({ "data": { "data_list": [{
            "album_id": "l1",
            "album_name": "三体",
            "audio_total": 42
        }] } }),
    )
    .await;
    mount(
        &server,
        "POST",
        radio::ENDPOINT_LONG_TRACKS,
        json!([{
            "hash": "LA1",
            "name": "三声文化 - 第一集",
            "time": 1200000
        }]),
    )
    .await;
    let config = test_config(server.uri(), Some("token"));
    let client = super::client::KugouClient::new(&config).unwrap();
    let radios = radio::radios(&client, &config, 5).await.unwrap();
    assert_eq!(radios[0].name, "晚安电台");
    let tracks = radio::tracks(&client, &config, "12", 5).await.unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].title, "晚安");
    assert_eq!(tracks[0].artists[0].name, "赵雷");
    assert_eq!(tracks[0].duration_secs, 180);
    assert_eq!(
        tracks[0].cover_url.as_deref(),
        Some("https://img.example/fm-song.jpg")
    );
    let long = radio::long_audio_playlists(&client, 5).await.unwrap();
    assert_eq!(long[0].playlist_id, "longaudio:l1");
    assert_eq!(long[0].track_count, Some(42));
    let episodes = radio::tracks(&client, &config, "longaudio:l1", 5)
        .await
        .unwrap();
    assert_eq!(episodes.len(), 1);
    assert_eq!(episodes[0].title, "第一集");
    assert_eq!(episodes[0].artists[0].name, "三声文化");
    assert_eq!(episodes[0].duration_secs, 1200);
}

#[tokio::test]
async fn user_profile_history_cloud_and_relations_parse_fixtures() {
    let server = MockServer::start().await;
    mount(
        &server,
        "POST",
        user::ENDPOINT_PROFILE,
        json!({
            "userid": 42, "nickname": "测试用户", "pic": "https://img.example/u.jpg",
            "signature": "hello", "level": 9, "follow_count": 3, "fans_count": 4,
            "follow_artist_count": 5
        }),
    )
    .await;
    mount(
        &server,
        "POST",
        user::ENDPOINT_HISTORY,
        json!({ "data": { "songs": [{
            "mxid": 42,
            "info": {
                "hash": "H1",
                "name": "晴天",
                "singername": "周杰伦",
                "timelen": 200000,
                "cover": "https://img.example/history.jpg"
            }
        }] } }),
    )
    .await;
    Mock::given(method("POST"))
        .and(path(user::ENDPOINT_CLOUD))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": 1,
            "data": [{ "hash": "c1", "songname": "云盘", "duration": 180 }]
        })))
        .mount(&server)
        .await;
    mount(
        &server,
        "POST",
        user::ENDPOINT_FOLLOWS,
        json!({ "total": 1, "list": [{ "singerid": 9, "singer_name": "周杰伦" }] }),
    )
    .await;
    Mock::given(method("POST"))
        .and(path(user::ENDPOINT_FANS))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": 1,
            "data": [{ "userid": 8, "nickname": "粉丝甲" }]
        })))
        .mount(&server)
        .await;
    let config = test_config(server.uri(), Some("token"));
    let client = super::client::KugouClient::new(&config).unwrap();
    let profile = user::fetch_profile(&client, &config).await.unwrap();
    assert_eq!(profile.nickname, "测试用户");
    assert_eq!(profile.followed_artist_count, Some(5));
    let history = user::history(&client, &config, 5).await.unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].title, "晴天");
    assert_eq!(history[0].artists[0].name, "周杰伦");
    assert_eq!(history[0].duration_secs, 200);
    assert_eq!(
        history[0].cover_url.as_deref(),
        Some("https://img.example/history.jpg")
    );
    let cloud = user::cloud_tracks(&client, &config, 5).await.unwrap();
    assert_eq!(cloud[0].title, "云盘");
    let (artists, _) = user::fetch_followed_artists(&client, &config, 1)
        .await
        .unwrap();
    assert_eq!(artists[0].name, "周杰伦");
    let fans = user::fans(&client, &config, 5).await.unwrap();
    assert_eq!(fans[0].nickname, "粉丝甲");
}

#[tokio::test]
async fn playlist_writes_use_expected_endpoints() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(playlist_write::ENDPOINT_ADD_LIST))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok(json!({ "listid": 321 }))))
        .mount(&server)
        .await;
    mount(
        &server,
        "POST",
        detail::ENDPOINT_SONG,
        json!([{
            "hash": "a1", "songname": "晴天", "album_id": 123,
            "album_audio_id": 456, "mixsongid": 456, "duration": 269
        }]),
    )
    .await;
    Mock::given(method("POST"))
        .and(path(playlist_write::ENDPOINT_ADD_SONG))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok(json!({}))))
        .mount(&server)
        .await;
    let config = test_config(server.uri(), Some("token"));
    let client = super::client::KugouClient::new(&config).unwrap();
    let created = playlist_write::create(&client, &config, "新歌单", true)
        .await
        .unwrap();
    assert_eq!(created.playlist_id, "321");
    playlist_write::add_tracks(&client, &config, "321", &["a1".to_string()])
        .await
        .unwrap();
    let requests = server.received_requests().await.unwrap();
    let add_song = requests
        .iter()
        .find(|request| request.url.path() == playlist_write::ENDPOINT_ADD_SONG)
        .unwrap();
    let body: Value = serde_json::from_slice(&add_song.body).unwrap();
    assert_eq!(body["data"][0]["hash"], "a1");
    assert_eq!(body["data"][0]["album_id"], 123);
    assert_eq!(body["data"][0]["mixsongid"], 456);
}

#[test]
fn quality_params_cover_viper_and_dsd() {
    assert_eq!(
        super::load::quality_param(Quality::ViperAtmos),
        "viper_atmos"
    );
    assert_eq!(
        super::load::quality_param(Quality::ViperClear),
        "viper_clear"
    );
    assert_eq!(super::load::quality_param(Quality::ViperTape), "viper_tape");
    assert_eq!(super::load::quality_param(Quality::Dsd), "super");
    assert_eq!(Quality::parse("viper_atmos"), Some(Quality::ViperAtmos));
    assert_eq!(Quality::parse("dsd"), Some(Quality::Dsd));
}
