//! TUI 交互与状态机测试。

use super::*;
use async_trait::async_trait;
use music_core::{Album, ArtistItem, Lyric, MvItem, Platform, PlatformCategorySupport, PlayUrl};

struct TestPlatform {
    track: Track,
    playable: bool,
    lyric: Option<Lyric>,
    album_detail: Option<AlbumDetail>,
    artist_detail: Option<ArtistDetail>,
    mv_detail: Option<MvDetail>,
}

#[async_trait]
impl Platform for TestPlatform {
    fn id(&self) -> PlatformId {
        self.track.source
    }

    fn category_support(&self) -> Vec<PlatformCategorySupport> {
        Vec::new()
    }

    fn capabilities(&self) -> music_core::PlatformCapabilities {
        if matches!(self.id(), PlatformId::Netease | PlatformId::QQ) {
            music_core::PlatformCapabilities {
                playlist_search: true,
                my_playlists: true,
                playlist_square: true,
                toplist: true,
                playlist_write: true,
                album_detail: true,
                artist_detail: true,
                mv_detail: true,
                daily_recommendations: true,
                liked_songs: true,
                liked_write: true,
                listening_history: false,
                cloud_tracks: false,
                followed_artists: false,
            }
        } else {
            music_core::PlatformCapabilities::read_only_playlists()
        }
    }

    fn login_methods(&self) -> Vec<music_core::LoginMethod> {
        match self.id() {
            PlatformId::Netease => music_adapter::netease::auth::login_methods(),
            PlatformId::Kugou => music_adapter::kugou::auth::login_methods(),
            PlatformId::QQ => music_adapter::qq::auth::login_methods(),
            PlatformId::Local => Vec::new(),
        }
    }

    async fn status(&self) -> Result<PlatformStatus, PlatformError> {
        Ok(PlatformStatus::LoggedOut)
    }

    async fn search(&self, query: &SearchQuery) -> Result<Vec<SearchHit>, PlatformError> {
        let haystack = format!("{} {}", self.track.title, self.track.artist_names());
        if haystack.contains(&query.keyword) {
            Ok(vec![SearchHit::Track(self.track.clone())])
        } else {
            Ok(Vec::new())
        }
    }

    async fn album_detail(&self, album_id: &str) -> Result<AlbumDetail, PlatformError> {
        self.album_detail
            .as_ref()
            .filter(|detail| detail.album.album_id == album_id)
            .cloned()
            .ok_or(PlatformError::Unavailable {
                platform: self.id(),
                reason: format!("测试未提供专辑 {album_id}"),
            })
    }

    async fn artist_detail(&self, artist_id: &str) -> Result<ArtistDetail, PlatformError> {
        self.artist_detail
            .as_ref()
            .filter(|detail| detail.artist.artist_id == artist_id)
            .cloned()
            .ok_or(PlatformError::Unavailable {
                platform: self.id(),
                reason: format!("测试未提供歌手 {artist_id}"),
            })
    }

    async fn mv_detail(&self, mv_id: &str) -> Result<MvDetail, PlatformError> {
        self.mv_detail
            .as_ref()
            .filter(|detail| detail.mv.mv_id == mv_id)
            .cloned()
            .ok_or(PlatformError::Unavailable {
                platform: self.id(),
                reason: format!("测试未提供 MV {mv_id}"),
            })
    }

    async fn mv_play_url(
        &self,
        mv_id: &str,
        br: u32,
    ) -> Result<music_core::MvPlayUrl, PlatformError> {
        Ok(music_core::MvPlayUrl {
            url: format!("https://cdn.example.com/{mv_id}.mp4"),
            br,
            size: Some(18_252_329),
            expires_in: Some(3600),
            referer: Some("https://music.163.com/".into()),
            user_agent: Some("SameWave-test".into()),
        })
    }

    async fn probe(&self, _track: &Track) -> Result<Availability, PlatformError> {
        Ok(if self.playable {
            Availability::Playable
        } else {
            Availability::Unavailable {
                reason: "测试不可用".into(),
            }
        })
    }

    async fn play_url(&self, _track: &Track, quality: Quality) -> Result<PlayUrl, PlatformError> {
        Ok(PlayUrl {
            url: "https://cdn.example.com/test.flac".into(),
            quality,
            expires_in: Some(300),
            referer: None,
            user_agent: None,
        })
    }

    async fn lyric(&self, _track: &Track) -> Result<Lyric, PlatformError> {
        self.lyric.clone().ok_or(PlatformError::NotImplemented {
            platform: self.id(),
            feature: "歌词",
        })
    }

    async fn daily_recommendations(&self, _limit: usize) -> Result<Vec<Track>, PlatformError> {
        Ok(vec![self.track.clone()])
    }

    async fn liked_song_ids(&self) -> Result<Vec<String>, PlatformError> {
        Ok(vec![self.track.source_id.clone()])
    }

    async fn liked_songs(
        &self,
        _offset: usize,
        _limit: usize,
    ) -> Result<Vec<Track>, PlatformError> {
        Ok(vec![self.track.clone()])
    }

    async fn set_track_liked(&self, _track_id: &str, _liked: bool) -> Result<(), PlatformError> {
        Ok(())
    }
}

fn test_track(source: PlatformId, id: &str) -> Track {
    Track {
        source,
        source_id: id.into(),
        title: "晴天".into(),
        artists: vec![music_core::Artist::new("周杰伦")],
        album: Some("叶惠美".into()),
        album_id: None,
        duration_secs: 269,
        cover_url: None,
        credits: Default::default(),
    }
}

fn test_playlist(id: &str, title: &str) -> Playlist {
    Playlist {
        source: PlatformId::Netease,
        playlist_id: id.into(),
        title: title.into(),
        creator: Some("测试用户".into()),
        cover_url: None,
        track_count: Some(2),
    }
}

fn test_album(id: &str, title: &str) -> Album {
    Album {
        source: PlatformId::Netease,
        album_id: id.into(),
        title: title.into(),
        artists: vec![music_core::Artist::new("周杰伦")],
        cover_url: None,
        song_count: Some(10),
    }
}

fn test_artist_item(id: &str, name: &str) -> ArtistItem {
    ArtistItem {
        source: PlatformId::Netease,
        artist_id: id.into(),
        name: name.into(),
        cover_url: None,
    }
}

fn test_catalog_track(id: &str, title: &str) -> Track {
    let mut track = test_track(PlatformId::Netease, id);
    track.title = title.into();
    track
}

fn test_album_detail(id: &str, title: &str, tracks: Vec<Track>) -> AlbumDetail {
    AlbumDetail {
        album: test_album(id, title),
        aliases: vec!["测试别名".into()],
        description: Some("测试专辑简介".into()),
        publish_time_ms: Some(1_466_707_200_000),
        company: Some("测试唱片".into()),
        tracks,
    }
}

fn test_artist_detail(id: &str, name: &str, tracks: Vec<Track>) -> ArtistDetail {
    ArtistDetail {
        artist: test_artist_item(id, name),
        aliases: vec!["测试歌手别名".into()],
        description: Some("测试歌手简介".into()),
        followed: true,
        music_count: Some(591),
        album_count: Some(49),
        mv_count: Some(9),
        hot_songs: tracks,
        hot_songs_more: false,
        albums: vec![test_album("34720827", "周杰伦的床边故事")],
        albums_more: false,
    }
}

fn test_mv_detail(id: &str, title: &str) -> MvDetail {
    MvDetail {
        mv: MvItem {
            source: PlatformId::Netease,
            mv_id: id.into(),
            title: title.into(),
            artists: vec![music_core::Artist::new("五月天")],
            cover_url: Some("https://example.invalid/mv.jpg".into()),
            duration_secs: 287,
        },
        description: Some("测试 MV 简介".into()),
        publish_date: Some("2008-10-23".into()),
        play_count: Some(907_477),
        subscribed_count: Some(3_943),
        share_count: Some(992),
        comment_count: Some(176),
        qualities: vec![
            music_core::MvQuality {
                br: 240,
                size: Some(19_440_528),
            },
            music_core::MvQuality {
                br: 720,
                size: Some(48_409_152),
            },
            music_core::MvQuality {
                br: 1080,
                size: Some(182_523_296),
            },
        ],
    }
}

fn test_options() -> TuiOptions {
    TuiOptions {
        initial_query: None,
        quality: Quality::High320,
        order: vec![PlatformId::Netease],
        only: None,
        kugou_live: false,
    }
}

fn write_test_wav(path: &std::path::Path) {
    let mut data = Vec::new();
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(36u32 + 8000).to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&16u32.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&8000u32.to_le_bytes());
    data.extend_from_slice(&8000u32.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&8u16.to_le_bytes());
    data.extend_from_slice(b"data");
    data.extend_from_slice(&8000u32.to_le_bytes());
    data.extend_from_slice(&[128u8; 8000]);
    std::fs::write(path, data).expect("写入测试 WAV");
}

fn local_test_library(name: &str) -> (PathBuf, PathBuf) {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("系统时间应有效")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "music-cli-local-{}-{nonce}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("创建测试目录");
    let file = root.join("周杰伦 - 晴天.wav");
    write_test_wav(&file);

    let mut library = music_local::LocalLibrary::new();
    library.scan(&[root.clone()]).expect("扫描测试目录");
    let index = root.join("local-library.json");
    library.save_to(&index).expect("保存测试索引");
    (root, index)
}

#[test]
fn local_browser_loads_index_and_filters_tracks() {
    let (root, index) = local_test_library("browser");
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.local_index_path = Some(index);
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

    app.handle_key(KeyEvent::new(KeyCode::Char('F'), KeyModifiers::NONE), &tx);
    assert_eq!(app.local_browser, LocalBrowser::Browse);
    assert_eq!(app.local_tracks.len(), 1);
    assert_eq!(app.local_tracks[0].title(), "晴天");
    assert_eq!(app.local_tracks[0].display_artist(), "周杰伦");

    app.local_query = "不存在".into();
    app.apply_local_query();
    assert!(app.local_tracks.is_empty());

    app.local_query = "周杰伦".into();
    app.apply_local_query();
    assert_eq!(app.local_tracks.len(), 1);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn local_track_enter_plays_without_network_resolution() {
    let (root, index) = local_test_library("play");
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.local_index_path = Some(index);
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

    app.handle_key(KeyEvent::new(KeyCode::Char('F'), KeyModifiers::NONE), &tx);
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &tx);

    assert!(!app.preparing);
    assert_eq!(app.queue.len(), 1);
    assert_eq!(
        app.queue.current().map(|track| track.source),
        Some(PlatformId::Local)
    );
    assert_eq!(
        app.now_playing.as_ref().map(|now| now.track.title.as_str()),
        Some("晴天")
    );
    assert!(matches!(app.lyrics, LyricsState::Unsupported));
    assert_eq!(
        app.now_playing.as_ref().and_then(|now| now.note.as_deref()),
        Some("本地文件 · 直接读盘")
    );
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn local_directory_picker_navigates_and_scans_in_background() {
    let (root, index) = local_test_library("directory-scan");
    let album = root.join("专辑");
    std::fs::create_dir_all(&album).expect("创建专辑目录");
    write_test_wav(&album.join("陈奕迅 - 富士山下.wav"));

    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.local_index_path = Some(index);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();

    app.handle_key(KeyEvent::new(KeyCode::Char('F'), KeyModifiers::NONE), &tx);
    app.handle_key(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE), &tx);

    assert_eq!(app.local_browser, LocalBrowser::DirectoryPicker);
    let picker = app.local_directory.as_ref().expect("应打开目录选择器");
    assert_eq!(picker.path, root.canonicalize().expect("规范化测试目录"));
    assert!(picker.entries.iter().any(|path| path.ends_with("专辑")));

    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &tx);
    assert_eq!(
        app.local_directory.as_ref().map(|picker| &picker.path),
        Some(&album.canonicalize().expect("规范化专辑目录"))
    );

    app.handle_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE), &tx);
    assert!(app.local_scanning);
    assert_eq!(app.local_browser, LocalBrowser::Browse);

    let event = tokio::time::timeout(std::time::Duration::from_secs(3), rx.recv())
        .await
        .expect("扫描任务应完成")
        .expect("应收到扫描结果");
    app.handle_event(event, &tx);

    assert!(!app.local_scanning);
    assert_eq!(
        app.local_library.as_ref().map(|library| library.len()),
        Some(2)
    );
    assert_eq!(app.local_tracks.len(), 2);
    assert_eq!(
        app.local_last_scan
            .as_ref()
            .map(|summary| summary.report.added),
        Some(1)
    );
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn local_scan_refreshes_results_and_keeps_filter() {
    let (root, index) = local_test_library("directory-filter");
    let album = root.join("新专辑");
    std::fs::create_dir_all(&album).expect("创建专辑目录");
    write_test_wav(&album.join("陈奕迅 - 富士山下.wav"));

    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.local_index_path = Some(index);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();

    app.handle_key(KeyEvent::new(KeyCode::Char('F'), KeyModifiers::NONE), &tx);
    app.local_query = "周杰伦".into();
    app.apply_local_query();
    assert_eq!(app.local_tracks.len(), 1);

    app.start_local_scan(album, &tx);
    let event = tokio::time::timeout(std::time::Duration::from_secs(3), rx.recv())
        .await
        .expect("扫描任务应完成")
        .expect("应收到扫描结果");
    app.handle_event(event, &tx);

    assert_eq!(app.local_query, "周杰伦");
    assert_eq!(
        app.local_library.as_ref().map(|library| library.len()),
        Some(2)
    );
    assert_eq!(app.local_tracks.len(), 1);
    assert_eq!(app.local_tracks[0].title(), "晴天");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn local_scan_rejects_missing_directory_with_clear_error() {
    let (root, index) = local_test_library("directory-missing");
    let missing = root.join("不存在");
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.local_index_path = Some(index);
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

    app.start_local_scan(missing, &tx);

    assert!(!app.local_scanning);
    assert!(app
        .error
        .as_deref()
        .is_some_and(|error| error.contains("扫描路径不可读")));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn missing_local_file_is_reported_before_queueing() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let missing = std::env::temp_dir().join(format!(
        "music-cli-missing-{}-{}.flac",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("系统时间应有效")
            .as_nanos()
    ));
    let mut track = test_track(PlatformId::Local, &missing.to_string_lossy());
    track.title = "不存在的本地曲目".into();

    app.play_track_at(track, None, &tx);

    assert!(app.queue.is_empty());
    assert!(app
        .error
        .as_deref()
        .is_some_and(|error| error.contains("本地文件不存在")));
}

fn test_platforms() -> Arc<Platforms> {
    test_platforms_with(None, None, None)
}

fn test_platforms_with(
    album_detail: Option<AlbumDetail>,
    artist_detail: Option<ArtistDetail>,
    mv_detail: Option<MvDetail>,
) -> Arc<Platforms> {
    let netease_lyric = Lyric {
        kind: music_core::LyricKind::Line,
        lines: vec![music_core::LyricLine {
            time_ms: 1_000,
            duration_ms: None,
            text: "故事的小黄花".into(),
            syllables: Vec::new(),
        }],
        translated: Vec::new(),
        romanized: Vec::new(),
    };
    let mut platforms: Platforms = HashMap::new();
    platforms.insert(
        PlatformId::Netease,
        Box::new(TestPlatform {
            track: test_track(PlatformId::Netease, "ne-1"),
            playable: false,
            lyric: Some(netease_lyric.clone()),
            album_detail,
            artist_detail,
            mv_detail,
        }) as Box<dyn Platform>,
    );
    platforms.insert(
        PlatformId::Kugou,
        Box::new(TestPlatform {
            track: test_track(PlatformId::Kugou, "kg-1"),
            playable: true,
            lyric: None,
            album_detail: None,
            artist_detail: None,
            mv_detail: None,
        }) as Box<dyn Platform>,
    );
    platforms.insert(
        PlatformId::QQ,
        Box::new(TestPlatform {
            track: test_track(PlatformId::QQ, "qq-1"),
            playable: true,
            lyric: Some(netease_lyric.clone()),
            album_detail: None,
            artist_detail: None,
            mv_detail: None,
        }) as Box<dyn Platform>,
    );
    Arc::new(platforms)
}

#[test]
fn app_uses_platform_order_from_options() {
    let options = TuiOptions {
        initial_query: None,
        quality: Quality::High320,
        order: vec![PlatformId::QQ],
        only: None,
        kugou_live: false,
    };
    let app = App::new(test_platforms(), AudioPlayer::new(), options);

    assert_eq!(app.order, vec![PlatformId::QQ]);
}

#[test]
fn playlist_browser_opens_and_closes_without_touching_song_search() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.playlist_browser = PlaylistBrowser::Search;
    app.playlist_origin = PlaylistBrowser::Search;
    app.playlist_results = vec![test_playlist("1", "歌单一"), test_playlist("2", "歌单二")];

    app.handle_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE), &tx);
    assert_eq!(app.mode, Mode::PlaylistSearchInput);

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &tx);
    assert_eq!(app.mode, Mode::Normal);
    assert_eq!(app.playlist_browser, PlaylistBrowser::Search);

    app.handle_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE), &tx);
    assert_eq!(app.playlist_index, 1);

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &tx);
    assert_eq!(app.playlist_browser, PlaylistBrowser::Hidden);
}

#[tokio::test]
async fn qq_playlist_views_and_write_actions_are_available() {
    let mut options = test_options();
    options.order = vec![PlatformId::QQ];
    let mut app = App::new(test_platforms(), AudioPlayer::new(), options);
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

    app.handle_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE), &tx);
    assert_eq!(app.mode, Mode::PlaylistSearchInput);

    app.mode = Mode::Normal;
    app.playlist_browser = PlaylistBrowser::Hidden;
    app.handle_key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::NONE), &tx);
    assert_eq!(app.mode, Mode::Normal);
    assert_eq!(app.playlist_browser, PlaylistBrowser::Square);
    assert!(app.error.is_none());

    app.error = None;
    app.playlist_browser = PlaylistBrowser::Detail;
    let detail = PlaylistDetail {
        playlist: test_playlist("201", "我喜欢"),
        description: None,
        tags: Vec::new(),
        subscribed: true,
        is_private: false,
        creator_id: None,
        play_count: None,
        track_ids: Vec::new(),
        tracks: Vec::new(),
    };
    app.selected_playlist = Some(detail);
    app.handle_key(KeyEvent::new(KeyCode::Char('N'), KeyModifiers::NONE), &tx);
    assert_eq!(app.mode, Mode::PlaylistManageInput);
    assert!(matches!(
        app.playlist_prompt,
        Some(PlaylistPromptKind::Create { private: false })
    ));
    app.mode = Mode::Normal;
    app.playlist_prompt = None;
    app.handle_key(KeyEvent::new(KeyCode::Char('S'), KeyModifiers::NONE), &tx);
    assert!(app.playlist_action_running);
    assert!(app.error.is_none());
}

#[test]
fn playlist_detail_selection_and_back_are_independent() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.focus = Focus::Results;
    app.playlist_origin = PlaylistBrowser::Square;
    app.playlist_browser = PlaylistBrowser::Detail;
    app.playlist_tracks = vec![
        test_track(PlatformId::Netease, "ne-1"),
        test_track(PlatformId::Netease, "ne-2"),
    ];

    app.handle_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE), &tx);
    assert_eq!(app.playlist_track_index, 1);
    assert!(app.search_items.is_empty());

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &tx);
    assert_eq!(app.playlist_browser, PlaylistBrowser::Square);
}

#[test]
fn ctrl_a_in_playlist_detail_queues_all_tracks() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.focus = Focus::Results;
    app.playlist_browser = PlaylistBrowser::Detail;
    app.playlist_origin = PlaylistBrowser::Mine;
    app.playlist_tracks = vec![
        test_track(PlatformId::Netease, "ne-1"),
        test_track(PlatformId::Netease, "ne-2"),
        test_track(PlatformId::Netease, "ne-3"),
    ];
    app.queue.push(test_track(PlatformId::Netease, "ne-0"));

    app.handle_key(
        KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
        &tx,
    );

    assert_eq!(app.queue.len(), 4);
    assert_eq!(app.queue_index, 1);
    assert_eq!(
        app.queue.items()[1].source_id.as_str(),
        "ne-1",
        "整单入队后应选中第一首新曲目"
    );
    assert_eq!(
        app.queue.items()[3].source_id.as_str(),
        "ne-3",
        "整单入队应保持歌单顺序"
    );
    assert!(app
        .logs
        .last()
        .is_some_and(|log| log.contains("3 首") && log.contains("播放队列")));
}

#[test]
fn plain_a_in_playlist_detail_still_queues_one_track() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.focus = Focus::Results;
    app.playlist_browser = PlaylistBrowser::Detail;
    app.playlist_tracks = vec![
        test_track(PlatformId::Netease, "ne-1"),
        test_track(PlatformId::Netease, "ne-2"),
    ];

    app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE), &tx);

    assert_eq!(app.queue.len(), 1);
    assert_eq!(app.queue.items()[0].source_id.as_str(), "ne-1");
}

#[test]
fn playlist_detail_queue_all_intent_queues_when_loaded() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let playlist = test_playlist("3778678", "热歌榜");
    let detail = PlaylistDetail {
        playlist,
        description: None,
        tags: Vec::new(),
        subscribed: false,
        is_private: false,
        creator_id: None,
        play_count: None,
        track_ids: vec!["ne-1".into(), "ne-2".into()],
        tracks: Vec::new(),
    };

    app.on_playlist_detail_done(
        0,
        PlaylistDetailIntent::QueueAll,
        Ok((
            detail,
            vec![
                test_track(PlatformId::Netease, "ne-1"),
                test_track(PlatformId::Netease, "ne-2"),
            ],
        )),
    );

    assert_eq!(app.playlist_browser, PlaylistBrowser::Detail);
    assert_eq!(app.queue.len(), 2);
    assert_eq!(app.queue_index, 0);
    assert!(app
        .logs
        .iter()
        .any(|log| log.contains("已把歌单「热歌榜」的 2 首加入播放队列")));
}

#[test]
fn ctrl_r_in_playlist_detail_replaces_queue() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.focus = Focus::Results;
    app.playlist_browser = PlaylistBrowser::Detail;
    app.playlist_origin = PlaylistBrowser::Mine;
    app.playlist_tracks = vec![
        test_track(PlatformId::Netease, "ne-8"),
        test_track(PlatformId::Netease, "ne-9"),
    ];
    app.queue.push(test_track(PlatformId::Netease, "ne-old"));
    app.queue.push(test_track(PlatformId::Netease, "ne-older"));

    app.handle_key(
        KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL),
        &tx,
    );

    assert_eq!(app.queue.len(), 2);
    assert_eq!(app.queue_index, 0);
    assert_eq!(app.queue.current_index(), Some(0));
    assert_eq!(
        app.queue
            .items()
            .iter()
            .map(|track| track.source_id.as_str())
            .collect::<Vec<_>>(),
        ["ne-8", "ne-9"]
    );
    assert!(app
        .logs
        .last()
        .is_some_and(|log| log.contains("替换播放队列") && log.contains("2 首")));
}

#[test]
fn tab_from_playlist_detail_shows_queue_and_returns_to_tracks() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.focus = Focus::Results;
    app.playlist_browser = PlaylistBrowser::Detail;
    app.playlist_tracks = vec![test_track(PlatformId::Netease, "ne-1")];
    app.queue.push(test_track(PlatformId::Netease, "ne-2"));

    let render = |app: &App| {
        let backend = ratatui::backend::TestBackend::new(100, 40);
        let mut terminal = ratatui::Terminal::new(backend).expect("创建测试终端");
        terminal
            .draw(|frame| super::super::ui::draw(frame, app))
            .expect("绘制 TUI");
        let buffer = terminal.backend().buffer();
        let mut screen = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                screen.push_str(buffer[(x, y)].symbol());
            }
            screen.push('\n');
        }
        screen
    };

    app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE), &tx);
    assert_eq!(app.focus, Focus::Queue);
    let screen = render(&app);
    let compact: String = screen.chars().filter(|ch| !ch.is_whitespace()).collect();
    assert!(compact.contains("播放队列"), "Tab 后应显示队列：\n{screen}");

    app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE), &tx);
    assert_eq!(app.focus, Focus::Results);
    let screen = render(&app);
    let compact: String = screen.chars().filter(|ch| !ch.is_whitespace()).collect();
    assert!(
        compact.contains("歌单曲目"),
        "再次 Tab 后应回到歌单曲目：\n{screen}"
    );
}

#[test]
fn queue_remove_key_removes_selected_track() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    for (source, id) in [
        (PlatformId::Netease, "ne-1"),
        (PlatformId::Kugou, "kg-1"),
        (PlatformId::QQ, "qq-1"),
        (PlatformId::QQ, "qq-2"),
    ] {
        app.queue.push(test_track(source, id));
    }
    app.focus = Focus::Queue;
    app.queue_index = 3;

    app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE), &tx);

    assert_eq!(app.queue.len(), 3);
    assert!(app
        .queue
        .items()
        .iter()
        .all(|track| track.source_id != "qq-2"));
    assert_eq!(app.queue_index, 2);
    assert!(app
        .logs
        .last()
        .is_some_and(|line| line.contains("已移出队列")));
}

#[test]
fn delete_key_removes_selected_queue_track() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.queue.push(test_track(PlatformId::Netease, "ne-1"));
    app.queue.push(test_track(PlatformId::QQ, "qq-1"));
    app.focus = Focus::Queue;
    app.queue_index = 1;

    app.handle_key(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE), &tx);

    assert_eq!(app.queue.len(), 1);
    assert!(app
        .logs
        .last()
        .is_some_and(|line| line.contains("已移出队列")));
}

#[test]
fn removing_current_queue_track_clears_playback() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let track = test_track(PlatformId::Netease, "ne-1");
    app.queue.push(track.clone());
    app.focus = Focus::Queue;
    app.queue_index = 0;
    app.now_playing = Some(NowPlaying {
        track: track.clone(),
        availability: None,
        switched_from: None,
        note: None,
    });
    app.snapshot.state = PlaybackState::Playing;
    app.snapshot.track_key = Some(track.key());

    app.handle_key(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE), &tx);

    assert!(app.queue.is_empty());
    assert!(app.now_playing.is_none());
    assert_eq!(app.snapshot.state, PlaybackState::Idle);
    assert!(app.snapshot.track_key.is_none());
}

#[tokio::test]
async fn removing_current_queue_track_advances_when_playing() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let current = test_track(PlatformId::Netease, "ne-1");
    let next = test_track(PlatformId::QQ, "qq-1");
    app.queue.push(current.clone());
    app.queue.push(next.clone());
    app.focus = Focus::Queue;
    app.queue_index = 0;
    app.now_playing = Some(NowPlaying {
        track: current,
        availability: None,
        switched_from: None,
        note: None,
    });
    app.snapshot.state = PlaybackState::Playing;

    app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE), &tx);

    assert_eq!(app.queue.len(), 1);
    assert_eq!(
        app.queue.current().map(|track| track.source_id.as_str()),
        Some("qq-1")
    );
    assert_eq!(
        app.now_playing
            .as_ref()
            .map(|now| now.track.source_id.as_str()),
        Some("qq-1")
    );
}

#[test]
fn playlist_tracks_are_playback_candidates() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.playlist_tracks = vec![
        test_track(PlatformId::Netease, "ne-1"),
        test_track(PlatformId::Netease, "ne-2"),
    ];

    let keys: Vec<_> = app
        .candidates()
        .into_iter()
        .map(|track| track.key())
        .collect();
    assert_eq!(keys.len(), 2);
    assert!(keys.contains(&"netease:ne-1".to_string()));
    assert!(keys.contains(&"netease:ne-2".to_string()));
}

#[test]
fn playlist_detail_result_updates_browser() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.playlist_browser = PlaylistBrowser::Detail;
    app.playlist_detail_loading = true;
    let playlist = test_playlist("3778678", "热歌榜");
    let detail = PlaylistDetail {
        playlist,
        description: Some("测试描述".into()),
        tags: vec!["华语".into()],
        subscribed: false,
        is_private: false,
        creator_id: None,
        play_count: Some(123_456),
        track_ids: vec!["ne-1".into()],
        tracks: Vec::new(),
    };
    let tracks = vec![test_track(PlatformId::Netease, "ne-1")];

    app.on_playlist_detail_done(0, PlaylistDetailIntent::View, Ok((detail, tracks)));

    assert!(!app.playlist_detail_loading);
    assert_eq!(app.playlist_tracks.len(), 1);
    assert_eq!(
        app.selected_playlist.as_ref().unwrap().playlist.title,
        "热歌榜"
    );
}

#[test]
fn playlist_detail_reports_unavailable_track_count() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let mut playlist = test_playlist("3778678", "大歌单");
    playlist.track_count = Some(3);
    let detail = PlaylistDetail {
        playlist,
        description: None,
        tags: Vec::new(),
        subscribed: false,
        is_private: false,
        creator_id: None,
        play_count: None,
        track_ids: vec!["ne-1".into(), "shield-1".into(), "shield-2".into()],
        tracks: Vec::new(),
    };

    app.on_playlist_detail_done(
        0,
        PlaylistDetailIntent::View,
        Ok((detail, vec![test_track(PlatformId::Netease, "ne-1")])),
    );

    let log = app.logs.last().expect("应写入状态日志");
    assert!(log.contains("详情标注 3 首"));
    assert!(log.contains("已加载 1 首"));
    assert!(log.contains("2 首未加载"));
    assert!(log.contains("可能下架、无音源或上游分页未返回"));
}

#[test]
fn playlist_list_result_switches_source_view() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let playlists = vec![test_playlist("1", "我的歌单一")];

    app.on_playlist_list_done(0, PlaylistBrowser::Mine, None, Ok(playlists));

    assert_eq!(app.playlist_browser, PlaylistBrowser::Mine);
    assert_eq!(app.playlist_results.len(), 1);
    assert!(!app.playlist_loading);
}

#[tokio::test]
async fn daily_and_liked_views_and_red_heart_work() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();

    app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE), &tx);
    assert_eq!(app.track_browser, TrackBrowser::Daily);
    assert!(app.track_list_loading);
    let event = tokio::time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("每日推荐任务应及时返回")
        .expect("应收到每日推荐事件");
    app.handle_event(event, &tx);
    assert!(!app.track_list_loading);
    assert_eq!(app.track_list.len(), 1);
    assert!(app.track_liked_ids.contains("ne-1"));

    app.handle_key(KeyEvent::new(KeyCode::Char('L'), KeyModifiers::NONE), &tx);
    assert!(app.track_like_running);
    let event = tokio::time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("红心任务应及时返回")
        .expect("应收到红心事件");
    let AppEvent::TrackLikeDone { liked, .. } = &event else {
        panic!("应为红心事件");
    };
    assert!(!*liked);
    app.handle_event(event, &tx);
    assert!(!app.track_liked_ids.contains("ne-1"));

    app.handle_key(KeyEvent::new(KeyCode::Char('H'), KeyModifiers::NONE), &tx);
    assert_eq!(app.track_browser, TrackBrowser::Liked);
    let _ = tokio::time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("喜欢列表任务应及时返回");

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &tx);
    assert_eq!(app.track_browser, TrackBrowser::Hidden);
}

#[tokio::test]
async fn opening_playlist_detail_loads_liked_ids_for_red_heart_markers() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();

    assert_eq!(app.track_liked_platform, None);
    app.load_playlist_detail("1".into(), &tx, PlaylistDetailIntent::View);

    // 详情与红心 id 是两个后台任务，按到达顺序处理，直到红心事件落地。
    loop {
        let event = tokio::time::timeout(Duration::from_secs(1), rx.recv())
            .await
            .expect("后台任务应及时返回")
            .expect("应收到事件");
        let liked_done = matches!(event, AppEvent::LikedIdsDone { .. });
        app.handle_event(event, &tx);
        if liked_done {
            break;
        }
    }

    assert_eq!(app.track_liked_platform, Some(PlatformId::Netease));
    assert!(app.track_liked_ids.contains("ne-1"));
}

#[tokio::test]
async fn red_heart_works_from_search_results_and_playlist_tracks() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.focus = Focus::Results;
    app.platform_scope = Some(PlatformId::Netease);
    app.search_items = vec![SearchItem::Track(test_track(PlatformId::Netease, "ne-1"))];

    app.handle_key(KeyEvent::new(KeyCode::Char('L'), KeyModifiers::NONE), &tx);
    assert!(app.track_like_running);
    let event = tokio::time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("搜索结果红心任务应及时返回")
        .expect("应收到红心事件");
    app.handle_event(event, &tx);
    assert!(!app.track_like_running);

    app.playlist_browser = PlaylistBrowser::Detail;
    app.playlist_tracks = vec![test_track(PlatformId::Netease, "ne-1")];
    app.playlist_track_index = 0;
    app.handle_key(KeyEvent::new(KeyCode::Char('L'), KeyModifiers::NONE), &tx);
    assert!(app.track_like_running);
    let event = tokio::time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("歌单曲目红心任务应及时返回")
        .expect("应收到红心事件");
    app.handle_event(event, &tx);
    assert!(!app.track_like_running);
}

#[test]
fn playlist_management_prompt_opens_and_cancels() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.focus = Focus::Results;
    app.playlist_browser = PlaylistBrowser::Detail;
    app.playlist_origin = PlaylistBrowser::Mine;
    app.selected_playlist = Some(PlaylistDetail {
        playlist: test_playlist("3778678", "热歌榜"),
        description: Some("测试描述".into()),
        tags: vec!["华语".into()],
        subscribed: false,
        is_private: false,
        creator_id: None,
        play_count: None,
        track_ids: Vec::new(),
        tracks: Vec::new(),
    });

    app.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE), &tx);
    assert_eq!(app.mode, Mode::PlaylistManageInput);
    assert!(matches!(
        app.playlist_prompt,
        Some(PlaylistPromptKind::Rename { .. })
    ));
    assert_eq!(app.playlist_prompt_input.as_str(), "热歌榜");

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &tx);
    assert_eq!(app.mode, Mode::Normal);
    assert!(app.playlist_prompt.is_none());
}

#[test]
fn only_my_playlists_show_edit_prompts() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.focus = Focus::Results;
    app.playlist_browser = PlaylistBrowser::Detail;
    app.playlist_origin = PlaylistBrowser::Search;
    app.selected_playlist = Some(PlaylistDetail {
        playlist: test_playlist("201", "别人的歌单"),
        description: None,
        tags: Vec::new(),
        subscribed: false,
        is_private: false,
        creator_id: Some("7".into()),
        play_count: None,
        track_ids: Vec::new(),
        tracks: Vec::new(),
    });

    assert!(!app.can_manage_current_playlist());
    app.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE), &tx);
    assert!(app.playlist_prompt.is_none());
    assert!(app
        .logs
        .last()
        .is_some_and(|log| log.contains("他人的歌单")));

    app.playlist_origin = PlaylistBrowser::Mine;
    assert!(app.can_manage_current_playlist());
    app.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE), &tx);
    assert!(matches!(
        app.playlist_prompt,
        Some(PlaylistPromptKind::Rename { .. })
    ));
}

#[test]
fn unified_search_owns_song_album_artist_and_v_still_opens_mv() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

    app.handle_key(KeyEvent::new(KeyCode::Char('A'), KeyModifiers::NONE), &tx);
    assert_eq!(app.mode, Mode::Normal);
    assert_eq!(app.catalog_browser, CatalogBrowser::Hidden);

    app.handle_key(KeyEvent::new(KeyCode::Char('I'), KeyModifiers::NONE), &tx);
    assert_eq!(app.mode, Mode::Normal);
    assert_eq!(app.catalog_browser, CatalogBrowser::Hidden);

    app.handle_key(KeyEvent::new(KeyCode::Char('V'), KeyModifiers::NONE), &tx);
    assert_eq!(app.mode, Mode::CatalogSearchInput);
    assert_eq!(app.catalog_browser, CatalogBrowser::MvSearch);
    assert_eq!(app.catalog_origin, CatalogBrowser::MvSearch);
}

#[test]
fn catalog_search_results_map_categories_and_deduplicate() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.catalog_browser = CatalogBrowser::AlbumSearch;
    let netease_album = test_album("34720827", "周杰伦的床边故事");
    let mut kugou_album = netease_album.clone();
    kugou_album.source = PlatformId::Kugou;
    let results = vec![
        (
            PlatformId::Netease,
            Ok(vec![
                SearchHit::Album(netease_album.clone()),
                SearchHit::Album(netease_album),
                SearchHit::Artist(test_artist_item("6452", "周杰伦")),
            ]),
        ),
        (PlatformId::Kugou, Ok(vec![SearchHit::Album(kugou_album)])),
    ];

    app.on_catalog_search_done(0, SearchCategory::Album, "床边故事".into(), results);

    assert_eq!(app.catalog_results.len(), 2);
    assert!(app
        .catalog_results
        .iter()
        .all(|item| matches!(item, CatalogItem::Album(_))));
    assert_eq!(app.catalog_results[0].key(), "netease:34720827");
    assert_eq!(app.catalog_results[1].key(), "kugou:34720827");
}

#[test]
fn catalog_album_detail_fills_tracks_and_browser() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.catalog_browser = CatalogBrowser::AlbumSearch;
    app.catalog_detail_loading = true;
    let tracks = vec![
        test_catalog_track("ne-1", "床边故事"),
        test_catalog_track("ne-2", "说走就走"),
    ];
    let detail = test_album_detail("34720827", "周杰伦的床边故事", tracks);

    app.on_catalog_detail_done(
        0,
        SearchCategory::Album,
        Ok(CatalogDetail::Album(Box::new(detail))),
    );

    assert!(!app.catalog_detail_loading);
    assert_eq!(app.catalog_browser, CatalogBrowser::AlbumDetail);
    assert_eq!(app.catalog_tracks.len(), 2);
    assert_eq!(
        app.selected_album
            .as_ref()
            .map(|detail| detail.album.title.as_str()),
        Some("周杰伦的床边故事")
    );
}

#[test]
fn catalog_artist_detail_fills_hot_songs() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.catalog_browser = CatalogBrowser::ArtistSearch;
    app.catalog_detail_loading = true;
    let tracks = vec![
        test_catalog_track("ne-1", "布拉格广场"),
        test_catalog_track("ne-2", "屋顶"),
    ];
    let detail = test_artist_detail("6452", "周杰伦", tracks);

    app.on_catalog_detail_done(
        0,
        SearchCategory::Artist,
        Ok(CatalogDetail::Artist(Box::new(detail))),
    );

    assert!(!app.catalog_detail_loading);
    assert_eq!(app.catalog_browser, CatalogBrowser::ArtistDetail);
    assert_eq!(app.catalog_tracks.len(), 2);
    assert_eq!(app.catalog_section, CatalogSection::Tracks);
    assert_eq!(app.catalog_album_index, 0);
    assert_eq!(
        app.selected_artist
            .as_ref()
            .map(|detail| detail.artist.name.as_str()),
        Some("周杰伦")
    );
}

#[tokio::test]
async fn catalog_artist_album_opens_detail_and_esc_restores_artist() {
    let album_detail = test_album_detail(
        "34720827",
        "周杰伦的床边故事",
        vec![test_catalog_track("ne-1", "床边故事")],
    );
    let artist_detail = test_artist_detail(
        "6452",
        "周杰伦",
        vec![test_catalog_track("ne-2", "布拉格广场")],
    );
    let platforms = test_platforms_with(Some(album_detail), Some(artist_detail.clone()), None);
    let mut app = App::new(platforms, AudioPlayer::new(), test_options());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.focus = Focus::Results;
    app.catalog_browser = CatalogBrowser::ArtistDetail;
    app.catalog_origin = CatalogBrowser::ArtistSearch;
    app.catalog_tracks = artist_detail.hot_songs.clone();
    app.selected_artist = Some(artist_detail);

    app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE), &tx);
    assert_eq!(app.catalog_section, CatalogSection::Albums);

    app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE), &tx);
    assert_eq!(app.queue.len(), 0);

    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &tx);
    assert_eq!(app.catalog_browser, CatalogBrowser::AlbumDetail);
    assert_eq!(app.catalog_origin, CatalogBrowser::ArtistDetail);

    let event = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .expect("热门专辑详情任务应完成")
        .expect("应收到热门专辑详情事件");
    match event {
        AppEvent::CatalogDetailDone { seq, kind, result } => {
            assert_eq!(kind, SearchCategory::Album);
            app.on_catalog_detail_done(seq, kind, result);
        }
        _ => panic!("应收到 CatalogDetailDone"),
    }
    assert_eq!(
        app.selected_album
            .as_ref()
            .map(|detail| detail.album.album_id.as_str()),
        Some("34720827")
    );

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &tx);
    assert_eq!(app.catalog_browser, CatalogBrowser::ArtistDetail);
    assert_eq!(app.catalog_section, CatalogSection::Albums);
    assert_eq!(app.catalog_tracks.len(), 1);
    assert!(app.selected_album.is_none());
    assert_eq!(
        app.selected_artist
            .as_ref()
            .map(|detail| detail.artist.artist_id.as_str()),
        Some("6452")
    );
}

#[test]
fn catalog_detail_escape_returns_to_results_then_closes() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.focus = Focus::Results;
    app.catalog_origin = CatalogBrowser::AlbumSearch;
    app.catalog_browser = CatalogBrowser::AlbumDetail;
    app.catalog_tracks = vec![
        test_catalog_track("ne-1", "床边故事"),
        test_catalog_track("ne-2", "说走就走"),
    ];

    app.handle_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE), &tx);
    assert_eq!(app.catalog_track_index, 1);

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &tx);
    assert_eq!(app.catalog_browser, CatalogBrowser::AlbumSearch);

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &tx);
    assert_eq!(app.catalog_browser, CatalogBrowser::Hidden);
}

#[test]
fn catalog_tracks_can_be_queued_and_are_playback_candidates() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.focus = Focus::Results;
    app.catalog_browser = CatalogBrowser::AlbumDetail;
    app.catalog_tracks = vec![
        test_catalog_track("ne-1", "床边故事"),
        test_catalog_track("ne-2", "说走就走"),
    ];
    app.catalog_track_index = 1;

    app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE), &tx);

    assert_eq!(app.queue.len(), 1);
    assert_eq!(app.queue.items()[0].title, "说走就走");

    let keys: Vec<_> = app
        .candidates()
        .into_iter()
        .map(|track| track.key())
        .collect();
    assert!(keys.contains(&"netease:ne-1".to_string()));
    assert!(keys.contains(&"netease:ne-2".to_string()));
    assert_eq!(keys.len(), 2);
}

#[tokio::test]
async fn catalog_album_selection_loads_platform_detail() {
    let detail = test_album_detail(
        "34720827",
        "周杰伦的床边故事",
        vec![
            test_catalog_track("ne-1", "床边故事"),
            test_catalog_track("ne-2", "说走就走"),
        ],
    );
    let platforms = test_platforms_with(Some(detail), None, None);
    let mut app = App::new(platforms, AudioPlayer::new(), test_options());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.catalog_browser = CatalogBrowser::AlbumSearch;
    app.catalog_results = vec![CatalogItem::Album(test_album(
        "34720827",
        "周杰伦的床边故事",
    ))];

    app.open_selected_catalog(&tx);
    assert_eq!(app.catalog_browser, CatalogBrowser::AlbumDetail);

    let event = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .expect("专辑详情任务应完成")
        .expect("应收到专辑详情事件");
    match event {
        AppEvent::CatalogDetailDone { seq, kind, result } => {
            assert_eq!(kind, SearchCategory::Album);
            let result = result.expect("应成功读取专辑详情");
            app.on_catalog_detail_done(seq, kind, Ok(result));
        }
        _ => panic!("应收到 CatalogDetailDone"),
    }

    assert_eq!(app.catalog_tracks.len(), 2);
    assert_eq!(
        app.selected_album
            .as_ref()
            .map(|detail| detail.album.title.as_str()),
        Some("周杰伦的床边故事")
    );
}

#[tokio::test]
async fn catalog_artist_selection_loads_platform_detail() {
    let detail = test_artist_detail(
        "6452",
        "周杰伦",
        vec![
            test_catalog_track("ne-1", "布拉格广场"),
            test_catalog_track("ne-2", "屋顶"),
        ],
    );
    let platforms = test_platforms_with(None, Some(detail), None);
    let mut app = App::new(platforms, AudioPlayer::new(), test_options());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.catalog_browser = CatalogBrowser::ArtistSearch;
    app.catalog_results = vec![CatalogItem::Artist(test_artist_item("6452", "周杰伦"))];

    app.open_selected_catalog(&tx);
    assert_eq!(app.catalog_browser, CatalogBrowser::ArtistDetail);

    let event = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .expect("歌手详情任务应完成")
        .expect("应收到歌手详情事件");
    match event {
        AppEvent::CatalogDetailDone { seq, kind, result } => {
            assert_eq!(kind, SearchCategory::Artist);
            let result = result.expect("应成功读取歌手详情");
            app.on_catalog_detail_done(seq, kind, Ok(result));
        }
        _ => panic!("应收到 CatalogDetailDone"),
    }

    assert_eq!(app.catalog_tracks.len(), 2);
    assert_eq!(
        app.selected_artist
            .as_ref()
            .map(|detail| detail.artist.name.as_str()),
        Some("周杰伦")
    );
}

#[test]
fn catalog_mv_search_results_map_and_deduplicate() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.catalog_browser = CatalogBrowser::MvSearch;
    let mv = test_mv_detail("14590065", "突然好想你").mv;
    let results = vec![(
        PlatformId::Netease,
        Ok(vec![
            SearchHit::Mv(mv.clone()),
            SearchHit::Mv(mv.clone()),
            SearchHit::Track(test_track(PlatformId::Netease, "ne-1")),
        ]),
    )];

    app.on_catalog_search_done(0, SearchCategory::Mv, "五月天".into(), results);

    assert_eq!(app.catalog_results.len(), 1);
    assert!(matches!(app.catalog_results[0], CatalogItem::Mv(_)));
    assert_eq!(app.catalog_results[0].key(), "netease:14590065");
}

#[test]
fn catalog_mv_detail_fills_metadata_and_qualities() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.catalog_browser = CatalogBrowser::MvSearch;
    app.catalog_detail_loading = true;
    let detail = test_mv_detail("14590065", "突然好想你");

    app.on_catalog_detail_done(
        0,
        SearchCategory::Mv,
        Ok(CatalogDetail::Mv(Box::new(detail))),
    );

    assert!(!app.catalog_detail_loading);
    assert_eq!(app.catalog_browser, CatalogBrowser::MvDetail);
    assert!(app.catalog_tracks.is_empty());
    assert_eq!(app.mv_quality_index, 2);
    let selected = app.selected_mv.as_ref().expect("应保存 MV 详情");
    assert_eq!(selected.mv.mv_id, "14590065");
    assert_eq!(selected.publish_date.as_deref(), Some("2008-10-23"));
    assert_eq!(selected.play_count, Some(907_477));
    assert!(app.selected_album.is_none());
    assert!(app.selected_artist.is_none());
}

#[test]
fn catalog_mv_detail_defaults_to_highest_quality_without_1080p() {
    let mut detail = test_mv_detail("14590065", "突然好想你");
    detail.qualities = vec![
        music_core::MvQuality {
            br: 720,
            size: Some(48_409_152),
        },
        music_core::MvQuality {
            br: 480,
            size: Some(24_000_000),
        },
        music_core::MvQuality {
            br: 240,
            size: Some(12_000_000),
        },
    ];

    assert_eq!(default_mv_quality_index(&detail), 0);
}

#[tokio::test]
async fn catalog_mv_selection_loads_platform_detail() {
    let detail = test_mv_detail("14590065", "突然好想你");
    let platforms = test_platforms_with(None, None, Some(detail.clone()));
    let mut app = App::new(platforms, AudioPlayer::new(), test_options());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.catalog_browser = CatalogBrowser::MvSearch;
    app.catalog_results = vec![CatalogItem::Mv(detail.mv)];

    app.open_selected_catalog(&tx);
    assert_eq!(app.catalog_browser, CatalogBrowser::MvDetail);

    let event = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .expect("MV 详情任务应完成")
        .expect("应收到 MV 详情事件");
    match event {
        AppEvent::CatalogDetailDone { seq, kind, result } => {
            assert_eq!(kind, SearchCategory::Mv);
            let result = result.expect("应成功读取 MV 详情");
            app.on_catalog_detail_done(seq, kind, Ok(result));
        }
        _ => panic!("应收到 CatalogDetailDone"),
    }

    assert_eq!(
        app.selected_mv
            .as_ref()
            .map(|detail| detail.mv.title.as_str()),
        Some("突然好想你")
    );
}

#[tokio::test]
async fn mv_enter_gets_real_url_without_touching_audio_queue() {
    let detail = test_mv_detail("14590065", "突然好想你");
    let platforms = test_platforms_with(None, None, Some(detail.clone()));
    let mut app = App::new(platforms, AudioPlayer::new(), test_options());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.focus = Focus::Results;
    app.catalog_browser = CatalogBrowser::MvDetail;
    app.catalog_origin = CatalogBrowser::MvSearch;
    app.catalog_query = "五月天".into();
    app.mv_quality_index = 2;
    app.selected_mv = Some(detail);
    let opener: Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync> = Arc::new(|_| Ok(()));
    app.open_media = opener;

    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &tx);
    assert!(app.mv_playing);
    assert_eq!(app.queue.len(), 0);
    assert!(app.queue.current().is_none());

    let event = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .expect("MV 取流任务应完成")
        .expect("应收到 MV 播放事件");
    match &event {
        AppEvent::MvPlayDone { title, result, .. } => {
            assert_eq!(title, "突然好想你");
            let info = result.as_ref().expect("应拿到真实直链");
            assert_eq!(info.br, 1080);
            assert_eq!(info.size, Some(18_252_329));
            assert!(info.launch_error.is_none());
        }
        _ => panic!("应收到 MvPlayDone"),
    }

    app.handle_event(event, &tx);
    assert!(!app.mv_playing);
    let log = app.logs.last().expect("应写入 MV 播放日志");
    assert!(log.contains("1080P"));
    assert!(log.contains("已交给系统播放器"));
    assert_eq!(app.queue.len(), 0);
}

#[test]
fn parses_playlist_tags_and_track_ids() {
    assert_eq!(
        split_playlist_tags("华语, 流行，摇滚"),
        vec!["华语", "流行", "摇滚"]
    );
    assert_eq!(
        split_track_ids("385781, 186016  422104138"),
        vec!["385781", "186016", "422104138"]
    );
}

#[tokio::test]
async fn tui_search_only_queries_restricted_platform() {
    let options = TuiOptions {
        initial_query: None,
        quality: Quality::High320,
        order: vec![PlatformId::QQ],
        only: Some(PlatformId::QQ),
        kugou_live: false,
    };
    let mut app = App::new(test_platforms(), AudioPlayer::new(), options);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();

    app.start_search("晴天".into(), &tx);
    let event = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .expect("搜索任务应完成")
        .expect("应收到搜索结果");

    match event {
        AppEvent::SearchDone { results, .. } => {
            assert_eq!(results.len(), 3);
            assert!(results.iter().all(|(id, _, _)| *id == PlatformId::QQ));
            for (_, category, result) in &results {
                assert!(
                    matches!(
                        category,
                        SearchCategory::Song | SearchCategory::Album | SearchCategory::Artist
                    ),
                    "统一搜索不应包含其他分类"
                );
                assert!(result.is_ok());
            }
        }
        _ => panic!("应收到 SearchDone"),
    }
}

#[test]
fn result_columns_keep_platform_results_separate() {
    let options = TuiOptions {
        initial_query: None,
        quality: Quality::High320,
        order: vec![PlatformId::Netease, PlatformId::Kugou, PlatformId::QQ],
        only: None,
        kugou_live: false,
    };
    let mut app = App::new(test_platforms(), AudioPlayer::new(), options);
    let results = vec![
        (
            PlatformId::Netease,
            SearchCategory::Song,
            Ok(vec![SearchHit::Track(test_track(
                PlatformId::Netease,
                "ne-1",
            ))]),
        ),
        (
            PlatformId::Kugou,
            SearchCategory::Song,
            Ok(vec![SearchHit::Track(test_track(
                PlatformId::Kugou,
                "kg-1",
            ))]),
        ),
        (
            PlatformId::QQ,
            SearchCategory::Song,
            Ok(vec![SearchHit::Track(test_track(PlatformId::QQ, "qq-1"))]),
        ),
    ];
    app.focus = Focus::Results;
    app.on_search_done(0, "晴天".into(), results);

    assert_eq!(app.search_items.len(), 3);
    assert_eq!(app.active_result_platform(), Some(PlatformId::Netease));
    assert_eq!(app.result_count_for_platform(PlatformId::Netease), 1);
    assert_eq!(app.result_count_for_platform(PlatformId::Kugou), 1);
    assert_eq!(app.result_count_for_platform(PlatformId::QQ), 1);

    app.move_result_column(1);
    assert_eq!(app.active_result_platform(), Some(PlatformId::Kugou));
    app.move_result_column(-1);
    assert_eq!(app.active_result_platform(), Some(PlatformId::Netease));
}

#[test]
fn result_columns_remember_selection_per_platform() {
    let options = TuiOptions {
        initial_query: None,
        quality: Quality::High320,
        order: vec![PlatformId::Netease, PlatformId::Kugou, PlatformId::QQ],
        only: None,
        kugou_live: false,
    };
    let mut app = App::new(test_platforms(), AudioPlayer::new(), options);
    let results = vec![
        (
            PlatformId::Netease,
            SearchCategory::Song,
            Ok(vec![
                SearchHit::Track(test_track(PlatformId::Netease, "ne-1")),
                SearchHit::Track(test_track(PlatformId::Netease, "ne-2")),
            ]),
        ),
        (
            PlatformId::Kugou,
            SearchCategory::Song,
            Ok(vec![SearchHit::Track(test_track(
                PlatformId::Kugou,
                "kg-1",
            ))]),
        ),
        (
            PlatformId::QQ,
            SearchCategory::Song,
            Ok(vec![SearchHit::Track(test_track(PlatformId::QQ, "qq-1"))]),
        ),
    ];
    app.focus = Focus::Results;
    app.on_search_done(0, "晴天".into(), results);

    app.move_selection(1);
    assert_eq!(app.result_index_for_platform(PlatformId::Netease), 1);
    app.move_result_column(1);
    assert_eq!(app.active_result_platform(), Some(PlatformId::Kugou));
    assert_eq!(app.result_index_for_platform(PlatformId::Kugou), 0);
    app.move_result_column(-1);
    assert_eq!(app.active_result_platform(), Some(PlatformId::Netease));
    assert_eq!(app.result_index_for_platform(PlatformId::Netease), 1);
}

#[test]
fn unified_search_orders_songs_albums_and_artists_per_platform() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let results = vec![
        (
            PlatformId::Netease,
            SearchCategory::Song,
            Ok(vec![SearchHit::Track(test_track(
                PlatformId::Netease,
                "ne-song",
            ))]),
        ),
        (
            PlatformId::Netease,
            SearchCategory::Album,
            Ok(vec![SearchHit::Album(test_album("ne-album", "叶惠美"))]),
        ),
        (
            PlatformId::Netease,
            SearchCategory::Artist,
            Ok(vec![SearchHit::Artist(test_artist_item(
                "ne-artist",
                "周杰伦",
            ))]),
        ),
    ];
    app.focus = Focus::Results;
    app.on_search_done(0, "周杰伦".into(), results);

    assert_eq!(app.search_items.len(), 3);
    assert_eq!(
        app.search_items
            .iter()
            .map(SearchItem::category_label)
            .collect::<Vec<_>>(),
        vec!["曲", "辑", "人"]
    );
    assert_eq!(app.result_count_for_platform(PlatformId::Netease), 3);
}

#[tokio::test]
async fn unified_search_album_enter_opens_detail_and_escape_returns() {
    let detail = test_album_detail(
        "34720827",
        "周杰伦的床边故事",
        vec![test_catalog_track("ne-1", "床边故事")],
    );
    let platforms = test_platforms_with(Some(detail), None, None);
    let mut app = App::new(platforms, AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.focus = Focus::Results;
    app.search_items = vec![SearchItem::Album(test_album(
        "34720827",
        "周杰伦的床边故事",
    ))];
    app.result_platform = Some(PlatformId::Netease);

    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &tx);
    assert_eq!(app.catalog_browser, CatalogBrowser::AlbumDetail);
    assert_eq!(app.catalog_origin, CatalogBrowser::Hidden);

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &tx);
    assert_eq!(app.catalog_browser, CatalogBrowser::Hidden);
    assert_eq!(app.focus, Focus::Results);
}

#[tokio::test]
async fn restore_session_opens_queue_with_paused_position() {
    let options = TuiOptions {
        initial_query: None,
        quality: Quality::High320,
        order: vec![PlatformId::Netease, PlatformId::Kugou, PlatformId::QQ],
        only: None,
        kugou_live: false,
    };
    let mut app = App::new(test_platforms(), AudioPlayer::new(), options);
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let session = StoredSession {
        version: 1,
        queue: vec![
            test_track(PlatformId::Netease, "ne-1"),
            test_track(PlatformId::Netease, "ne-2"),
        ],
        current: Some(1),
        selected: Some(0),
        position_secs: 42,
        volume: 0.55,
        repeat: StoredRepeatMode::All,
        shuffle: true,
    };

    app.restore_session(session, &tx);

    assert_eq!(app.focus, Focus::Queue);
    assert_eq!(app.queue.len(), 2);
    assert_eq!(app.queue.current_index(), Some(1));
    assert_eq!(app.queue_index, 1);
    assert_eq!(app.queue.repeat(), RepeatMode::All);
    assert!(app.queue.shuffle());
    assert_eq!(app.snapshot.state, PlaybackState::Paused);
    assert_eq!(app.snapshot.position, Duration::from_secs(42));
    assert_eq!(app.snapshot.duration, Duration::from_secs(269));
    assert!(app.is_restored());
    assert_eq!(
        app.now_playing.as_ref().map(|now| now.track.title.as_str()),
        Some("晴天")
    );
}

#[tokio::test]
async fn restore_session_filters_mixed_queue_by_only_scope() {
    let mut options = test_options();
    options.order = vec![PlatformId::Netease, PlatformId::Kugou, PlatformId::QQ];
    options.only = Some(PlatformId::QQ);
    let mut app = App::new(test_platforms(), AudioPlayer::new(), options);
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let session = StoredSession {
        version: 1,
        queue: vec![
            test_track(PlatformId::Netease, "ne-1"),
            test_track(PlatformId::QQ, "qq-1"),
            test_track(PlatformId::Kugou, "kg-1"),
            test_track(PlatformId::QQ, "qq-2"),
        ],
        current: Some(3),
        selected: Some(1),
        position_secs: 12,
        volume: 0.6,
        repeat: StoredRepeatMode::All,
        shuffle: false,
    };

    app.restore_session(session, &tx);

    assert_eq!(app.queue.len(), 2);
    assert!(app
        .queue
        .items()
        .iter()
        .all(|track| track.source == PlatformId::QQ));
    assert_eq!(app.queue.current_index(), Some(1));
    assert_eq!(
        app.queue.current().map(|track| track.source_id.as_str()),
        Some("qq-2")
    );
    assert_eq!(app.queue_index, 1);
    assert!(app.logs.iter().any(|line| line.contains("过滤 2 首")));
}

#[test]
fn persist_session_writes_queue_and_playback_position() {
    let path = std::env::temp_dir().join(format!(
        "music-cli-session-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("系统时间应有效")
            .as_nanos()
    ));
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.set_session_path(Some(path.clone()));
    app.queue.push(test_track(PlatformId::Netease, "ne-1"));
    app.queue.push(test_track(PlatformId::Netease, "ne-2"));
    assert!(app.queue.select("netease:ne-2").is_some());
    app.queue_index = 1;
    app.queue.set_repeat(RepeatMode::All);
    app.queue.set_shuffle(true);
    app.snapshot.position = Duration::from_secs(42);
    app.snapshot.volume = 0.55;

    app.persist_session();

    let loaded = session_store::load_from(&path)
        .expect("会话应能读取")
        .expect("会话文件应存在");
    assert_eq!(loaded.queue.len(), 2);
    assert_eq!(loaded.current, Some(1));
    assert_eq!(loaded.selected, Some(1));
    assert_eq!(loaded.position_secs, 42);
    assert_eq!(loaded.volume, 0.55);
    assert_eq!(loaded.repeat, StoredRepeatMode::All);
    assert!(loaded.shuffle);
    session_store::clear(&path).expect("会话应能删除");
}

#[test]
fn c_cycles_global_platform_scope_and_playlist_platform() {
    let options = TuiOptions {
        initial_query: None,
        quality: Quality::High320,
        order: vec![PlatformId::Netease, PlatformId::Kugou, PlatformId::QQ],
        only: None,
        kugou_live: false,
    };
    let mut app = App::new(test_platforms(), AudioPlayer::new(), options);
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

    assert_eq!(app.platform_scope, None);
    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE), &tx);
    assert_eq!(app.platform_scope, Some(PlatformId::Netease));
    assert_eq!(app.playlist_platform, PlatformId::Netease);
    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE), &tx);
    assert_eq!(app.platform_scope, Some(PlatformId::Kugou));
    assert_eq!(app.playlist_platform, PlatformId::Kugou);
    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE), &tx);
    assert_eq!(app.platform_scope, Some(PlatformId::QQ));
    assert_eq!(app.playlist_platform, PlatformId::QQ);
    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE), &tx);
    assert_eq!(app.platform_scope, None);
    assert_eq!(app.playlist_platform, PlatformId::QQ);
}

#[test]
fn only_scope_is_locked_against_c() {
    let options = TuiOptions {
        initial_query: None,
        quality: Quality::High320,
        order: vec![PlatformId::QQ],
        only: Some(PlatformId::QQ),
        kugou_live: false,
    };
    let mut app = App::new(test_platforms(), AudioPlayer::new(), options);
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE), &tx);
    assert_eq!(app.platform_scope, Some(PlatformId::QQ));
    assert!(app.scope_locked);
    assert!(app
        .error
        .as_deref()
        .is_some_and(|error| error.contains("--only 锁定")));
}

#[test]
fn catalog_detail_is_prechecked_before_switching_platform() {
    let options = TuiOptions {
        initial_query: None,
        quality: Quality::High320,
        order: vec![PlatformId::Netease, PlatformId::Kugou, PlatformId::QQ],
        only: None,
        kugou_live: false,
    };
    let mut app = App::new(test_platforms(), AudioPlayer::new(), options);
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.focus = Focus::Results;
    let mut album = test_album("kugou-album", "酷狗专辑");
    album.source = PlatformId::Kugou;
    app.catalog_browser = CatalogBrowser::AlbumSearch;
    app.catalog_results = vec![CatalogItem::Album(album)];
    app.catalog_index = 0;

    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &tx);
    assert_eq!(app.catalog_browser, CatalogBrowser::AlbumSearch);
    assert!(app
        .error
        .as_deref()
        .is_some_and(|error| error.contains("酷狗音乐") && error.contains("专辑详情")));
}

#[test]
fn help_overlay_is_modal_and_closes_with_question_mark() {
    let options = TuiOptions {
        initial_query: None,
        quality: Quality::High320,
        order: vec![PlatformId::Netease, PlatformId::Kugou, PlatformId::QQ],
        only: None,
        kugou_live: false,
    };
    let mut app = App::new(test_platforms(), AudioPlayer::new(), options);
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.show_help = true;

    app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE), &tx);
    assert_eq!(app.platform_scope, None);
    assert!(app.show_help);
    app.handle_key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE), &tx);
    assert!(!app.show_help);
}

#[test]
fn login_picker_lists_platforms_then_methods() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

    app.handle_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE), &tx);
    match &app.login {
        LoginState::Picker {
            stage: LoginPickerStage::Platform { index },
        } => assert_eq!(*index, 0),
        _ => panic!("l 应打开统一登录选择"),
    }

    app.handle_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE), &tx);
    match &app.login {
        LoginState::Picker {
            stage: LoginPickerStage::Platform { index },
        } => assert_eq!(*index, 1),
        _ => panic!("登录选择应保持打开"),
    }

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &tx);
    assert!(!app.login.is_visible());

    app.handle_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE), &tx);
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &tx);
    match &app.login {
        LoginState::Picker {
            stage:
                LoginPickerStage::Method {
                    platform,
                    index,
                    notice: None,
                },
        } => {
            assert_eq!(*platform, PlatformId::Netease);
            assert_eq!(*index, 0);
            assert!(app.login_methods_for(*platform)[*index].is_available());
        }
        _ => panic!("Enter 平台后应进入登录方式列表"),
    }

    app.handle_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE), &tx);
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &tx);
    match &app.login {
        LoginState::BrowserPicker {
            platform,
            method_id,
            ..
        } => {
            assert_eq!(*platform, PlatformId::Netease);
            assert_eq!(
                *method_id,
                music_adapter::netease::auth::LOGIN_METHOD_WEB_COOKIE
            );
        }
        _ => panic!("会话导入应打开浏览器选择页"),
    }

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &tx);
    app.handle_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE), &tx);
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &tx);
    match &app.login {
        LoginState::Form { form } => {
            assert_eq!(
                form.method_id,
                music_adapter::netease::auth::LOGIN_METHOD_MOBILE_PASSWORD
            );
            assert_eq!(form.fields.len(), 3);
            assert_eq!(form.fields[1].value.as_str(), "86");
        }
        _ => panic!("手机号密码应打开 TUI 登录表单"),
    }

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &tx);
    match &app.login {
        LoginState::Picker {
            stage: LoginPickerStage::Method { index, .. },
        } => assert_eq!(*index, 2),
        _ => panic!("表单 Esc 应返回登录方式列表"),
    }

    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &tx);
    match &app.login {
        LoginState::Picker {
            stage: LoginPickerStage::Platform { index },
        } => assert_eq!(*index, 0),
        _ => panic!("方式页 Esc 应返回平台选择"),
    }

    let mut options = test_options();
    options.order = vec![PlatformId::QQ];
    let mut app = App::new(test_platforms(), AudioPlayer::new(), options);
    app.handle_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE), &tx);
    match &app.login {
        LoginState::Picker {
            stage: LoginPickerStage::Platform { index },
        } => assert_eq!(*index, 2),
        _ => panic!("QQ 首选平台应把选择停在 QQ"),
    }
}

#[tokio::test]
async fn opening_login_picker_auto_checks_status_and_r_rechecks() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.status_loading = false;

    app.handle_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE), &tx);
    assert!(app.status_loading);
    let event = tokio::time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("打开登录弹窗后应自动检测登录态")
        .expect("状态任务应回传事件");
    match &event {
        AppEvent::StatusDone(statuses) => assert_eq!(statuses.len(), app.order.len()),
        _ => panic!("打开登录弹窗后应收到登录态检测结果"),
    }
    app.handle_event(event, &tx);
    assert!(!app.status_loading);
    assert_eq!(
        app.statuses.get(&PlatformId::Netease),
        Some(&PlatformStatus::LoggedOut)
    );

    app.handle_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE), &tx);
    assert!(app.status_loading);
    let event = tokio::time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("r 应重新检测登录态")
        .expect("状态任务应回传事件");
    app.handle_event(event, &tx);
    assert!(!app.status_loading);
}

#[test]
fn netease_password_form_builds_requests_and_validates_fields() {
    let methods = music_adapter::netease::auth::login_methods();
    let method = methods
        .into_iter()
        .find(|method| method.id == music_adapter::netease::auth::LOGIN_METHOD_MOBILE_PASSWORD)
        .expect("手机号密码方式");
    let mut form = LoginForm::for_method(PlatformId::Netease, method).expect("应支持表单");
    form.fields[0].value.set("13800000000");
    form.fields[2].value.set("secret");
    match form.into_request().expect("表单应通过校验") {
        LoginRequest::CellphonePassword {
            phone,
            country_code,
            password,
        } => {
            assert_eq!(phone, "13800000000");
            assert_eq!(country_code, "86");
            assert_eq!(password, "secret");
        }
        _ => panic!("期望手机号密码请求"),
    }

    let methods = music_adapter::netease::auth::login_methods();
    let method = methods
        .into_iter()
        .find(|method| method.id == music_adapter::netease::auth::LOGIN_METHOD_EMAIL_PASSWORD)
        .expect("邮箱密码方式");
    let mut form = LoginForm::for_method(PlatformId::Netease, method).expect("应支持表单");
    form.fields[0].value.set("someone@163.com");
    form.fields[1].value.set("secret");
    match form.into_request().expect("邮箱表单应通过校验") {
        LoginRequest::EmailPassword { email, password } => {
            assert_eq!(email, "someone@163.com");
            assert_eq!(password, "secret");
        }
        _ => panic!("期望邮箱密码请求"),
    }

    let method = music_adapter::netease::auth::login_methods()
        .into_iter()
        .find(|method| method.id == music_adapter::netease::auth::LOGIN_METHOD_EMAIL_PASSWORD)
        .expect("邮箱密码方式");
    let mut form = LoginForm::for_method(PlatformId::Netease, method).expect("应支持表单");
    form.fields[0].value.set("not-an-email");
    form.fields[1].value.set("secret");
    assert!(form.into_request().is_err());
}

#[test]
fn kugou_captcha_form_builds_request() {
    let method = music_adapter::kugou::auth::login_methods()
        .into_iter()
        .find(|method| method.id == music_adapter::kugou::auth::LOGIN_METHOD_MOBILE_CAPTCHA)
        .expect("酷狗手机验证码方式");
    let mut form =
        LoginForm::for_method(PlatformId::Kugou, method).expect("酷狗短信登录应支持表单");
    form.fields[0].value.set("13800000000");
    form.fields[1].value.set("123456");
    match form.into_request().expect("表单应通过校验") {
        LoginRequest::KugouCellphoneCaptcha { phone, captcha } => {
            assert_eq!(phone, "13800000000");
            assert_eq!(captcha, "123456");
        }
        _ => panic!("期望酷狗短信验证码请求"),
    }
}

#[test]
fn kugou_wechat_method_selects_wechat_flow() {
    assert_eq!(
        login_flow_for_method(
            PlatformId::Kugou,
            music_adapter::kugou::auth::LOGIN_METHOD_WECHAT_QR
        ),
        Some(LoginFlow::KugouWechat)
    );
    assert_eq!(
        login_flow_for_method(
            PlatformId::Kugou,
            music_adapter::kugou::auth::LOGIN_METHOD_APP_QR
        ),
        Some(LoginFlow::Kugou)
    );
}

#[test]
fn qq_wechat_method_selects_wechat_flow() {
    assert_eq!(
        login_flow_for_method(
            PlatformId::QQ,
            music_adapter::qq::auth::LOGIN_METHOD_WECHAT_QR
        ),
        Some(LoginFlow::QqWechat)
    );
    assert_eq!(
        login_flow_for_method(PlatformId::QQ, music_adapter::qq::auth::LOGIN_METHOD_QQ_QR),
        Some(LoginFlow::Qq)
    );
}

#[test]
fn login_method_list_has_logout_action() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let method_count = app.login_methods_for(PlatformId::Netease).len();
    assert_eq!(
        app.login_row_count(PlatformId::Netease),
        method_count + LOGIN_ACTION_ROWS
    );

    app.login = LoginState::Picker {
        stage: LoginPickerStage::Method {
            platform: PlatformId::Netease,
            index: method_count,
            notice: None,
        },
    };
    assert_eq!(
        app.login_picker_selected_action(),
        Some((PlatformId::Netease, AccountAction::Logout))
    );
}

#[test]
fn login_popup_shows_logout_without_a_method_number() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.handle_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE), &tx);
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &tx);
    let method_count = app.login_methods_for(PlatformId::Netease).len();
    app.login = LoginState::Picker {
        stage: LoginPickerStage::Method {
            platform: PlatformId::Netease,
            index: method_count,
            notice: None,
        },
    };

    let backend = ratatui::backend::TestBackend::new(100, 40);
    let mut terminal = ratatui::Terminal::new(backend).expect("创建测试终端");
    terminal
        .draw(|frame| super::super::ui::draw(frame, &app))
        .expect("绘制登录弹窗");
    let buffer = terminal.backend().buffer();
    let mut screen = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            screen.push_str(buffer[(x, y)].symbol());
        }
        screen.push('\n');
    }

    let compact: String = screen.chars().filter(|ch| !ch.is_whitespace()).collect();
    assert!(
        compact.contains("退出登录删除本地会话文件"),
        "弹窗未渲染退出操作：\n{screen}"
    );
    assert!(!compact.contains(&format!("{}.退出登录", method_count + 1)));
}

#[test]
fn qq_login_method_popup_uses_aligned_table() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.login = LoginState::Picker {
        stage: LoginPickerStage::Method {
            platform: PlatformId::QQ,
            index: 0,
            notice: None,
        },
    };

    let backend = ratatui::backend::TestBackend::new(100, 40);
    let mut terminal = ratatui::Terminal::new(backend).expect("创建测试终端");
    terminal
        .draw(|frame| super::super::ui::draw(frame, &app))
        .expect("绘制登录弹窗");
    let buffer = terminal.backend().buffer();
    let row_text = |y: u16| {
        (0..buffer.area.width)
            .map(|x| buffer[(x, y)].symbol())
            .collect::<String>()
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .collect::<String>()
    };
    let row_with = |needle: &str| {
        (0..buffer.area.height)
            .find(|y| row_text(*y).contains(needle))
            .unwrap_or_else(|| panic!("未找到包含 {needle} 的行"))
    };
    let column_of = |y: u16, symbol: &str| {
        (0..buffer.area.width)
            .find(|x| buffer[(*x, y)].symbol() == symbol)
            .unwrap_or_else(|| panic!("第 {y} 行未找到 {symbol}"))
    };

    let qq_y = row_with("手机QQ扫码授权");
    let wechat_y = row_with("微信扫码授权");
    let import_y = row_with("导入QQ音乐Cookie");
    assert_eq!(
        column_of(qq_y, "手"),
        column_of(wechat_y, "微"),
        "方式列未对齐"
    );
    assert_eq!(
        column_of(qq_y, "二"),
        column_of(wechat_y, "第"),
        "类型列未对齐"
    );
    assert_eq!(
        column_of(qq_y, "可"),
        column_of(import_y, "可"),
        "状态列未对齐"
    );
    assert_eq!(
        column_of(wechat_y, "可"),
        column_of(import_y, "可"),
        "状态列未对齐"
    );
    let screen: String = (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    let compact: String = screen.chars().filter(|ch| !ch.is_whitespace()).collect();
    assert!(
        compact.contains("↑/↓或j/k选择方式"),
        "底部快捷键提示被裁掉：\n{screen}"
    );
}

#[test]
fn imported_cookie_opens_browser_picker_in_tui() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let method = music_adapter::netease::auth::login_methods()
        .into_iter()
        .find(|method| method.id == music_adapter::netease::auth::LOGIN_METHOD_WEB_COOKIE)
        .expect("网易云 Cookie 导入方式");

    assert!(app.open_login_form(PlatformId::Netease, method));
    match &app.login {
        LoginState::BrowserPicker {
            platform,
            method_id,
            index,
            ..
        } => {
            assert_eq!(*platform, PlatformId::Netease);
            assert_eq!(*method_id, method.id);
            assert_eq!(*index, 0);
        }
        _ => panic!("会话导入应打开浏览器选择页"),
    }
}

#[test]
fn login_form_cycles_fields_and_keeps_password_masked() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let method = music_adapter::netease::auth::login_methods()
        .into_iter()
        .find(|method| method.id == music_adapter::netease::auth::LOGIN_METHOD_MOBILE_PASSWORD)
        .expect("手机号密码方式");
    app.open_login_form(PlatformId::Netease, method);

    app.handle_key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE), &tx);
    app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE), &tx);
    app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE), &tx);
    app.handle_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE), &tx);
    match &app.login {
        LoginState::Form { form } => {
            assert_eq!(form.fields[0].value.as_str(), "1");
            assert_eq!(form.focus, 2);
            assert_eq!(form.fields[2].value.as_str(), "p");
            assert!(form.fields[2].secret);
        }
        _ => panic!("应保持登录表单"),
    }
}

#[test]
fn qq_login_uses_image_popup_state() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    assert_eq!(LoginFlow::Qq.title(), "QQ 音乐");

    app.on_login_image(0, "/tmp/music-player-qq-login.png".into());
    match &app.login {
        LoginState::WaitingImage { path, status } => {
            assert_eq!(path, "/tmp/music-player-qq-login.png");
            assert_eq!(status, "等待扫码");
        }
        _ => panic!("期望 QQ 图片二维码状态"),
    }
    assert!(app.login.is_visible());
}

#[test]
fn login_starting_status_shows_progress() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.login = LoginState::Starting {
        status: "正在申请二维码…".into(),
    };

    app.on_login_status(app.login_seq, "正在连接 QQ 登录服务器… 5s".into());

    match &app.login {
        LoginState::Starting { status } => {
            assert_eq!(status, "正在连接 QQ 登录服务器… 5s");
        }
        _ => panic!("期望仍在申请二维码状态"),
    }
}

#[test]
fn login_start_watchdog_does_not_stay_stuck() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    app.login = LoginState::Starting {
        status: "正在申请二维码…".into(),
    };
    app.login_started_at = Some(std::time::Instant::now() - Duration::from_secs(30));

    app.tick(&tx);

    match &app.login {
        LoginState::Failed(message) => assert!(message.contains("超时")),
        _ => panic!("申请二维码超时后应转为失败状态"),
    }
    assert!(app.login_started_at.is_none());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn qq_login_headless_smoke() {
    let platforms = Arc::new(crate::app::platforms_for(false).expect("真实平台注册"));
    let options = TuiOptions {
        initial_query: None,
        quality: Quality::High320,
        order: vec![PlatformId::Netease, PlatformId::Kugou, PlatformId::QQ],
        only: None,
        kugou_live: false,
    };
    let mut app = App::new(platforms, AudioPlayer::new(), options);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.bootstrap(&tx);
    app.start_login(LoginFlow::Qq, &tx);

    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(remaining, rx.recv()).await {
            Ok(Some(AppEvent::LoginQr { .. })) => {
                println!("QQ 登录：已收到可渲染二维码事件");
                break;
            }
            Ok(Some(AppEvent::LoginImage { .. })) => {
                println!("QQ 登录：已收到二维码图片事件");
                break;
            }
            Ok(Some(AppEvent::LoginDone { result, .. })) => {
                println!("QQ 登录：任务结束 ok={}", result.is_ok());
                break;
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => panic!("QQ 登录未在 30 秒内产出二维码"),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn qq_wechat_login_headless_smoke() {
    let platforms = Arc::new(crate::app::platforms_for(false).expect("真实平台注册"));
    let options = TuiOptions {
        initial_query: None,
        quality: Quality::High320,
        order: vec![PlatformId::Netease, PlatformId::Kugou, PlatformId::QQ],
        only: None,
        kugou_live: false,
    };
    let mut app = App::new(platforms, AudioPlayer::new(), options);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.bootstrap(&tx);
    app.start_login(LoginFlow::QqWechat, &tx);

    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(remaining, rx.recv()).await {
            Ok(Some(AppEvent::LoginQr { .. })) => {
                println!("QQ 微信登录：已收到可渲染二维码事件");
                break;
            }
            Ok(Some(AppEvent::LoginImage { .. })) => {
                println!("QQ 微信登录：已收到二维码图片事件");
                break;
            }
            Ok(Some(AppEvent::LoginDone { result, .. })) => {
                println!("QQ 微信登录：任务结束 ok={}", result.is_ok());
                break;
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => panic!("QQ 微信登录未在 30 秒内产出二维码"),
        }
    }
}

#[tokio::test]
async fn switches_unavailable_netease_track_to_another_platform() {
    let platforms = test_platforms();
    let target = test_track(PlatformId::Netease, "ne-1");
    let candidates = vec![
        target.clone(),
        test_track(PlatformId::Kugou, "kg-1"),
        test_track(PlatformId::QQ, "qq-1"),
    ];

    let resolved = resolve_playback(Arc::clone(&platforms), target, candidates, Quality::High320)
        .await
        .expect("应能换源");

    assert_eq!(resolved.track.source, PlatformId::Kugou);
    assert_eq!(resolved.switched_from, Some(PlatformId::Netease));
    assert!(resolved.url.url.starts_with("https://"));
    assert!(resolved.note.unwrap().contains("酷狗"));
    assert!(resolved.lyrics_fallback.is_some());
}

#[tokio::test]
async fn lyrics_only_available_on_supported_platforms() {
    let platforms = test_platforms();
    let netease_track = test_track(PlatformId::Netease, "ne-1");
    let kugou_track = test_track(PlatformId::Kugou, "kg-1");
    let qq_track = test_track(PlatformId::QQ, "qq-1");

    assert!(matches!(
        fetch_lyric(&platforms, &netease_track).await,
        LyricResult::Ready(_)
    ));
    assert!(matches!(
        fetch_lyric(&platforms, &qq_track).await,
        LyricResult::Ready(_)
    ));
    assert!(matches!(
        fetch_lyric(&platforms, &kugou_track).await,
        LyricResult::Unsupported
    ));
}

#[test]
fn expired_login_is_reported_separately() {
    let failure = classify_login_error(PlatformError::Unauthorized {
        platform: PlatformId::Netease,
    });
    assert!(failure.expired);
    assert!(failure.message.contains("重新获取"));
    assert!(LoginState::Expired(failure.message).is_visible());
}

#[test]
fn network_login_failure_is_not_expiration() {
    let failure = classify_login_error(PlatformError::network(PlatformId::Netease, "连接超时"));
    assert!(!failure.expired);
    assert!(failure.message.contains("连接超时"));
}

#[test]
fn directory_picker_swallows_global_shortcuts() {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.focus = Focus::Results;
    app.local_browser = LocalBrowser::DirectoryPicker;
    app.local_directory = Some(LocalDirectoryPicker {
        path: std::path::PathBuf::from("/tmp"),
        entries: vec![
            std::path::PathBuf::from("/tmp/a"),
            std::path::PathBuf::from("/tmp/b"),
        ],
        index: 0,
    });

    // q 不能把整个程序关掉。
    app.handle_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE), &tx);
    assert!(!app.should_quit(), "目录选择器打开时 q 不应退出程序");

    // Tab 不能把焦点切走，否则弹窗还在画、按键却全部失效。
    app.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE), &tx);
    assert_eq!(app.focus, Focus::Results, "弹窗打开时 Tab 不应切换焦点");
    assert_eq!(app.local_browser, LocalBrowser::DirectoryPicker);

    // 弹窗自身的按键必须继续可用。
    app.handle_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE), &tx);
    assert_eq!(
        app.local_directory.as_ref().map(|picker| picker.index),
        Some(1)
    );

    // ? 不能把帮助页叠在弹窗上面。
    app.handle_key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE), &tx);
    assert!(!app.show_help, "弹窗打开时不应弹出帮助页");
}

#[test]
fn like_result_does_not_pollute_another_platforms_liked_ids() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.track_liked_platform = Some(PlatformId::QQ);
    app.track_liked_ids.insert("qq-1".into());
    app.track_like_seq = 11;
    app.track_like_running = true;

    // 名单属于 QQ，网易云曲目的回包不能塞进这份名单。
    app.on_track_like_done(11, PlatformId::Netease, "ne-2".into(), true, Ok(()));
    assert_eq!(app.track_liked_ids.len(), 1);
    assert!(!app.track_liked_ids.contains("ne-2"));
    assert!(!app.track_like_running);

    // 平台一致时才更新集合。
    app.track_liked_platform = Some(PlatformId::Netease);
    app.track_like_seq = 12;
    app.on_track_like_done(12, PlatformId::Netease, "ne-3".into(), true, Ok(()));
    assert!(app.track_liked_ids.contains("ne-3"));
}

#[test]
fn playlist_write_rejects_a_second_action_while_one_is_running() {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.playlist_action_running = true;
    let before = app.playlist_action_seq;

    app.spawn_playlist_action(
        PlaylistMutation::Created,
        "歌单已创建",
        &tx,
        PlaylistAction::Create {
            name: "新歌单".into(),
            private: false,
        },
    );

    assert_eq!(app.playlist_action_seq, before, "进行中不应再发出写请求");
    assert_eq!(
        app.logs.last().map(String::as_str),
        Some("上一个歌单操作还在提交，请稍候再试")
    );
}

#[test]
fn removing_a_playlist_track_requires_confirmation() {
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.focus = Focus::Results;
    app.playlist_browser = PlaylistBrowser::Detail;
    app.playlist_origin = PlaylistBrowser::Mine;
    app.selected_playlist = Some(PlaylistDetail {
        playlist: test_playlist("42", "我的歌单"),
        description: None,
        tags: Vec::new(),
        subscribed: false,
        is_private: false,
        creator_id: None,
        play_count: None,
        track_ids: Vec::new(),
        tracks: Vec::new(),
    });
    app.playlist_tracks = vec![test_track(PlatformId::Netease, "ne-1")];
    app.playlist_track_index = 0;
    let before = app.playlist_action_seq;

    app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE), &tx);

    assert_eq!(app.mode, Mode::PlaylistManageInput);
    assert!(matches!(
        app.playlist_prompt,
        Some(PlaylistPromptKind::RemoveTrack { .. })
    ));
    assert_eq!(app.playlist_action_seq, before, "确认前不能提交线上删除");

    // 非 yes 视为取消。
    app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &tx);
    assert_eq!(app.mode, Mode::Normal);
    assert_eq!(app.playlist_action_seq, before);
}

#[test]
fn daily_track_list_without_liked_ids_leaves_hearts_unknown() {
    let mut app = App::new(test_platforms(), AudioPlayer::new(), test_options());
    app.track_liked_platform = Some(PlatformId::Netease);
    app.track_liked_ids.insert("ne-1".into());
    app.track_list_seq = 5;
    app.track_list_loading = true;

    app.on_track_list_done(
        5,
        TrackBrowser::Daily,
        Ok((vec![test_track(PlatformId::Netease, "ne-1")], None)),
    );

    // 名单取不到时应表现为「未知」：不保留旧名单，也不冒充「全部未红心」。
    assert_eq!(app.track_liked_platform, None);
    assert!(app.track_liked_ids.is_empty());
    assert_eq!(app.track_list.len(), 1);
    assert!(!app.track_list_loading);
}
