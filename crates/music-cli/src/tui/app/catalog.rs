//! 专辑、歌手与 MV 浏览。

use super::*;

impl App {
    pub(super) fn open_catalog_search_input(&mut self, kind: SearchCategory) {
        if !matches!(
            kind,
            SearchCategory::Album | SearchCategory::Artist | SearchCategory::Mv
        ) {
            return;
        }
        self.local_browser = LocalBrowser::Hidden;
        self.catalog_artist_return = None;
        self.catalog_section = CatalogSection::Tracks;
        self.catalog_album_index = 0;
        let switching = self.catalog_browser.kind() != Some(kind);
        if switching {
            self.catalog_query.clear();
            self.catalog_input.clear();
            self.catalog_results.clear();
            self.catalog_index = 0;
            self.selected_album = None;
            self.selected_artist = None;
            self.selected_mv = None;
            self.catalog_tracks.clear();
            self.catalog_track_index = 0;
            self.mv_quality_index = 0;
        }
        self.catalog_browser = CatalogBrowser::search_view(kind);
        self.catalog_origin = self.catalog_browser;
        self.mode = Mode::CatalogSearchInput;
        self.focus = Focus::Results;
        self.catalog_input.set(self.catalog_query.clone());
        self.error = None;
    }

    pub(super) fn start_catalog_search(
        &mut self,
        kind: SearchCategory,
        keyword: String,
        tx: &UnboundedSender<AppEvent>,
    ) {
        let keyword = keyword.trim().to_string();
        if !matches!(
            kind,
            SearchCategory::Album | SearchCategory::Artist | SearchCategory::Mv
        ) {
            return;
        }
        self.catalog_browser = CatalogBrowser::search_view(kind);
        self.catalog_origin = self.catalog_browser;
        self.catalog_artist_return = None;
        self.catalog_section = CatalogSection::Tracks;
        self.catalog_album_index = 0;
        self.catalog_seq = self.catalog_seq.wrapping_add(1);
        let seq = self.catalog_seq;
        self.catalog_detail_seq = self.catalog_detail_seq.wrapping_add(1);
        self.catalog_loading = false;
        self.catalog_detail_loading = false;
        self.selected_album = None;
        self.selected_artist = None;
        self.selected_mv = None;
        self.catalog_tracks.clear();
        self.catalog_track_index = 0;
        self.mv_quality_index = 0;
        self.catalog_results.clear();
        self.catalog_index = 0;
        self.error = None;
        self.mode = Mode::Normal;
        self.focus = Focus::Results;

        if keyword.is_empty() {
            self.catalog_query.clear();
            return;
        }
        self.catalog_query = keyword.clone();
        self.catalog_input.set(keyword.clone());
        self.catalog_loading = true;
        let label = match kind {
            SearchCategory::Artist => "歌手",
            SearchCategory::Mv => "MV",
            _ => "专辑",
        };
        self.log(format!("搜索{label}: {keyword}"));

        let platforms = Arc::clone(&self.platforms);
        let order = self.scope_order();
        let tx = tx.clone();
        tokio::spawn(async move {
            let query = SearchQuery::new(keyword.clone(), kind, 20);
            let results = music_service::aggregate::search_all(&platforms, &order, &query)
                .await
                .into_iter()
                .map(|result| {
                    (
                        result.platform,
                        result.result.map_err(|error| anyhow!(error)),
                    )
                })
                .collect();
            let _ = tx.send(AppEvent::CatalogSearchDone {
                seq,
                kind,
                keyword,
                results,
            });
        });
    }

    pub(super) fn on_catalog_search_done(
        &mut self,
        seq: u64,
        kind: SearchCategory,
        keyword: String,
        results: Vec<(PlatformId, Result<Vec<SearchHit>>)>,
    ) {
        if seq != self.catalog_seq
            || self.catalog_browser.kind() != Some(kind)
            || self.catalog_browser.is_detail()
        {
            return;
        }
        self.catalog_loading = false;
        self.catalog_query = keyword.clone();

        let mut items = Vec::new();
        let mut seen = HashSet::new();
        for (id, result) in results {
            match result {
                Ok(hits) => {
                    for hit in hits {
                        let item = match (kind, hit) {
                            (SearchCategory::Album, SearchHit::Album(album)) => {
                                Some(CatalogItem::Album(album))
                            }
                            (SearchCategory::Artist, SearchHit::Artist(artist)) => {
                                Some(CatalogItem::Artist(artist))
                            }
                            (SearchCategory::Mv, SearchHit::Mv(mv)) => Some(CatalogItem::Mv(mv)),
                            _ => None,
                        };
                        if let Some(item) = item {
                            if seen.insert(item.key()) {
                                items.push(item);
                            }
                        }
                    }
                }
                Err(error) => self.log(format!("{} 搜索失败: {error}", id.display_name())),
            }
        }

        let label = match kind {
            SearchCategory::Artist => "歌手",
            SearchCategory::Mv => "MV",
            _ => "专辑",
        };
        self.catalog_results = items;
        self.catalog_index = 0;
        if self.catalog_results.is_empty() {
            self.error = Some(format!("没有搜到{label}「{keyword}」"));
        } else {
            let counts = self
                .order
                .iter()
                .filter_map(|id| {
                    let count = self
                        .catalog_results
                        .iter()
                        .filter(|item| item.source() == *id)
                        .count();
                    (count > 0).then(|| format!("{} {count}", id.display_name()))
                })
                .collect::<Vec<_>>()
                .join(" · ");
            self.log(format!(
                "{label}搜索：{} 条（{}）",
                self.catalog_results.len(),
                counts
            ));
        }
    }

    pub(super) fn open_selected_catalog(&mut self, tx: &UnboundedSender<AppEvent>) {
        let Some(item) = self.catalog_results.get(self.catalog_index).cloned() else {
            return;
        };
        let (kind, source, id) = match &item {
            CatalogItem::Album(album) => {
                (SearchCategory::Album, album.source, album.album_id.clone())
            }
            CatalogItem::Artist(artist) => (
                SearchCategory::Artist,
                artist.source,
                artist.artist_id.clone(),
            ),
            CatalogItem::Mv(mv) => (SearchCategory::Mv, mv.source, mv.mv_id.clone()),
        };
        let capabilities = self.capabilities_for(source);
        let supported = match kind {
            SearchCategory::Album => capabilities.album_detail,
            SearchCategory::Artist => capabilities.artist_detail,
            SearchCategory::Mv => capabilities.mv_detail,
            _ => false,
        };
        if !supported {
            let feature = match kind {
                SearchCategory::Artist => "歌手详情",
                SearchCategory::Mv => "MV 详情",
                _ => "专辑详情",
            };
            let message = format!(
                "{}的{feature}尚未接入；请按 c 将作用域切到网易云后重试",
                source.display_name()
            );
            self.error = Some(message.clone());
            self.log(message);
            return;
        }
        self.catalog_origin = self.catalog_browser;
        self.catalog_artist_return = None;
        self.catalog_section = CatalogSection::Tracks;
        self.catalog_album_index = 0;
        self.catalog_browser = CatalogBrowser::detail_view(kind);
        self.log(format!("加载{}: {}", item.title(), item.id()));
        self.load_catalog_detail(kind, source, id, tx);
    }

    pub(super) fn open_selected_search_item(&mut self, tx: &UnboundedSender<AppEvent>) {
        let Some(item) = self.selected_result_item().cloned() else {
            return;
        };
        match item {
            SearchItem::Track(track) => self.play_track(track, tx),
            SearchItem::Album(album) => {
                self.open_search_detail(
                    SearchCategory::Album,
                    album.source,
                    album.album_id,
                    album.title,
                    tx,
                );
            }
            SearchItem::Artist(artist) => {
                self.open_search_detail(
                    SearchCategory::Artist,
                    artist.source,
                    artist.artist_id,
                    artist.name,
                    tx,
                );
            }
        }
    }

    pub(super) fn open_search_detail(
        &mut self,
        kind: SearchCategory,
        source: PlatformId,
        id: String,
        title: String,
        tx: &UnboundedSender<AppEvent>,
    ) {
        let capabilities = self.capabilities_for(source);
        let supported = match kind {
            SearchCategory::Album => capabilities.album_detail,
            SearchCategory::Artist => capabilities.artist_detail,
            _ => false,
        };
        if !supported {
            let feature = if kind == SearchCategory::Artist {
                "歌手详情"
            } else {
                "专辑详情"
            };
            let message = format!(
                "{}的{feature}尚未接入；请按 c 将作用域切到网易云后重试",
                source.display_name()
            );
            self.error = Some(message.clone());
            self.log(message);
            return;
        }
        self.catalog_origin = CatalogBrowser::Hidden;
        self.catalog_query = self.query.clone();
        self.catalog_artist_return = None;
        self.catalog_section = CatalogSection::Tracks;
        self.catalog_album_index = 0;
        self.catalog_browser = CatalogBrowser::detail_view(kind);
        self.log(format!("加载{}: {title} ({id})", kind.display_name()));
        self.load_catalog_detail(kind, source, id, tx);
    }

    pub(super) fn open_selected_artist_album(&mut self, tx: &UnboundedSender<AppEvent>) {
        let Some(artist) = self.selected_artist.as_ref() else {
            return;
        };
        let Some(album) = artist.albums.get(self.catalog_album_index).cloned() else {
            return;
        };
        self.catalog_artist_return = Some(artist.clone());
        self.catalog_origin = CatalogBrowser::ArtistDetail;
        self.catalog_browser = CatalogBrowser::AlbumDetail;
        self.log(format!(
            "打开歌手热门专辑: {} ({})",
            album.title, album.album_id
        ));
        self.load_catalog_detail(SearchCategory::Album, album.source, album.album_id, tx);
    }

    pub(super) fn restore_artist_detail(&mut self) -> bool {
        let Some(artist) = self.catalog_artist_return.take() else {
            return false;
        };
        self.selected_album = None;
        self.catalog_tracks = artist.hot_songs.clone();
        self.catalog_track_index = 0;
        self.selected_artist = Some(artist);
        self.catalog_section = CatalogSection::Albums;
        self.catalog_browser = CatalogBrowser::ArtistDetail;
        self.catalog_detail_loading = false;
        self.error = None;
        true
    }

    pub(super) fn load_catalog_detail(
        &mut self,
        kind: SearchCategory,
        source: PlatformId,
        id: String,
        tx: &UnboundedSender<AppEvent>,
    ) {
        self.catalog_detail_seq = self.catalog_detail_seq.wrapping_add(1);
        let seq = self.catalog_detail_seq;
        self.catalog_detail_loading = true;
        self.catalog_tracks.clear();
        self.catalog_track_index = 0;
        self.selected_album = None;
        self.selected_artist = None;
        self.selected_mv = None;
        self.mv_quality_index = 0;
        if kind == SearchCategory::Album {
            self.catalog_album_index = 0;
        }
        self.error = None;
        let label = match kind {
            SearchCategory::Artist => "歌手",
            SearchCategory::Mv => "MV",
            _ => "专辑",
        };
        let source_label = source.display_name().to_string();
        let platforms = Arc::clone(&self.platforms);
        let tx = tx.clone();
        tokio::spawn(async move {
            let result = match platforms.get(&source) {
                Some(platform) => match kind {
                    SearchCategory::Artist => platform
                        .artist_detail(&id)
                        .await
                        .map(|detail| CatalogDetail::Artist(Box::new(detail))),
                    SearchCategory::Mv => platform
                        .mv_detail(&id)
                        .await
                        .map(|detail| CatalogDetail::Mv(Box::new(detail))),
                    _ => platform
                        .album_detail(&id)
                        .await
                        .map(|detail| CatalogDetail::Album(Box::new(detail))),
                }
                .map_err(|error| format!("{source_label}{label}详情失败: {error}")),
                None => Err(format!("{source_label}未注册适配器")),
            };
            let _ = tx.send(AppEvent::CatalogDetailDone { seq, kind, result });
        });
    }

    pub(super) fn on_catalog_detail_done(
        &mut self,
        seq: u64,
        kind: SearchCategory,
        result: Result<CatalogDetail, String>,
    ) {
        if seq != self.catalog_detail_seq || self.catalog_browser.kind() != Some(kind) {
            return;
        }
        self.catalog_detail_loading = false;
        match result {
            Ok(CatalogDetail::Album(detail)) => {
                self.log(format!(
                    "专辑「{}」共 {} 首",
                    detail.album.title,
                    detail.tracks.len()
                ));
                self.catalog_tracks = detail.tracks.clone();
                self.catalog_track_index = 0;
                self.catalog_section = CatalogSection::Tracks;
                self.catalog_album_index = 0;
                self.selected_album = Some(*detail);
                self.selected_artist = None;
                self.selected_mv = None;
                self.catalog_browser = CatalogBrowser::AlbumDetail;
            }
            Ok(CatalogDetail::Artist(detail)) => {
                self.log(format!(
                    "歌手「{}」热门歌曲 {} 首、专辑 {} 张",
                    detail.artist.name,
                    detail.hot_songs.len(),
                    detail.albums.len()
                ));
                self.catalog_tracks = detail.hot_songs.clone();
                self.catalog_track_index = 0;
                self.catalog_section = CatalogSection::Tracks;
                self.catalog_album_index = 0;
                self.selected_artist = Some(*detail);
                self.selected_album = None;
                self.selected_mv = None;
                self.catalog_browser = CatalogBrowser::ArtistDetail;
            }
            Ok(CatalogDetail::Mv(detail)) => {
                self.log(format!(
                    "MV「{}」{} 档清晰度",
                    detail.mv.title,
                    detail.qualities.len()
                ));
                self.catalog_tracks.clear();
                self.catalog_track_index = 0;
                self.catalog_section = CatalogSection::Tracks;
                self.catalog_album_index = 0;
                self.mv_quality_index = default_mv_quality_index(&detail);
                self.selected_mv = Some(*detail);
                self.selected_album = None;
                self.selected_artist = None;
                self.catalog_browser = CatalogBrowser::MvDetail;
            }
            Err(error) => {
                self.error = Some(error.clone());
                self.log(error);
                self.catalog_tracks.clear();
                self.catalog_track_index = 0;
            }
        }
    }

    pub(super) fn reload_catalog_detail(&mut self, tx: &UnboundedSender<AppEvent>) {
        if let Some(detail) = self.selected_album.as_ref() {
            self.load_catalog_detail(
                SearchCategory::Album,
                detail.album.source,
                detail.album.album_id.clone(),
                tx,
            );
        } else if let Some(detail) = self.selected_artist.as_ref() {
            self.load_catalog_detail(
                SearchCategory::Artist,
                detail.artist.source,
                detail.artist.artist_id.clone(),
                tx,
            );
        } else if let Some(detail) = self.selected_mv.as_ref() {
            self.load_catalog_detail(
                SearchCategory::Mv,
                detail.mv.source,
                detail.mv.mv_id.clone(),
                tx,
            );
        }
    }

    pub(super) fn handle_catalog_search_key(
        &mut self,
        key: KeyEvent,
        tx: &UnboundedSender<AppEvent>,
    ) {
        match key.code {
            KeyCode::Enter => {
                let keyword = self.catalog_input.as_str().to_string();
                self.mode = Mode::Normal;
                if let Some(kind) = self.catalog_browser.kind() {
                    self.start_catalog_search(kind, keyword, tx);
                }
            }
            KeyCode::Esc => {
                self.mode = Mode::Normal;
                self.catalog_input.set(self.catalog_query.clone());
            }
            _ => {
                self.catalog_input.handle_key(&key);
            }
        }
    }

    pub(super) fn handle_catalog_key(
        &mut self,
        key: KeyEvent,
        tx: &UnboundedSender<AppEvent>,
    ) -> bool {
        if self.focus == Focus::Queue {
            return false;
        }
        match self.catalog_browser {
            CatalogBrowser::Hidden => false,
            CatalogBrowser::AlbumSearch
            | CatalogBrowser::ArtistSearch
            | CatalogBrowser::MvSearch => match key.code {
                KeyCode::Esc => {
                    self.catalog_seq = self.catalog_seq.wrapping_add(1);
                    self.catalog_loading = false;
                    self.catalog_browser = CatalogBrowser::Hidden;
                    self.error = None;
                    true
                }
                KeyCode::Char('A') => {
                    self.open_catalog_search_input(SearchCategory::Album);
                    true
                }
                KeyCode::Char('I') => {
                    self.open_catalog_search_input(SearchCategory::Artist);
                    true
                }
                KeyCode::Char('V') => {
                    self.open_catalog_search_input(SearchCategory::Mv);
                    true
                }
                KeyCode::Char('u') => {
                    if let Some(kind) = self.catalog_browser.kind() {
                        let keyword = self.catalog_query.clone();
                        if keyword.trim().is_empty() {
                            self.open_catalog_search_input(kind);
                        } else {
                            self.start_catalog_search(kind, keyword, tx);
                        }
                    }
                    true
                }
                KeyCode::Char('/') => {
                    self.catalog_browser = CatalogBrowser::Hidden;
                    self.mode = Mode::SearchInput;
                    self.input.set(self.query.clone());
                    self.focus = Focus::Results;
                    true
                }
                KeyCode::Char('p') => {
                    self.catalog_browser = CatalogBrowser::Hidden;
                    self.open_playlist_search_input();
                    true
                }
                KeyCode::Char('m') => {
                    self.catalog_browser = CatalogBrowser::Hidden;
                    self.load_playlist_view(PlaylistBrowser::Mine, tx);
                    true
                }
                KeyCode::Char('f') => {
                    self.catalog_browser = CatalogBrowser::Hidden;
                    self.load_playlist_view(PlaylistBrowser::Square, tx);
                    true
                }
                KeyCode::Char('t') => {
                    self.catalog_browser = CatalogBrowser::Hidden;
                    self.load_playlist_view(PlaylistBrowser::Toplist, tx);
                    true
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.move_catalog_selection(-1);
                    true
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.move_catalog_selection(1);
                    true
                }
                KeyCode::Home | KeyCode::Char('g') => {
                    self.catalog_index = 0;
                    true
                }
                KeyCode::End | KeyCode::Char('G') => {
                    self.catalog_index = self.catalog_results.len().saturating_sub(1);
                    true
                }
                KeyCode::Enter => {
                    self.open_selected_catalog(tx);
                    true
                }
                KeyCode::Char('a') => {
                    self.log("请先 Enter 打开专辑 / 歌手 / MV 详情，再按 a 入队");
                    true
                }
                KeyCode::Char('d') => {
                    self.log("d 只用于从播放队列移除；搜索结果不支持移除");
                    true
                }
                KeyCode::Tab => {
                    self.toggle_focus();
                    true
                }
                _ => false,
            },
            CatalogBrowser::AlbumDetail
            | CatalogBrowser::ArtistDetail
            | CatalogBrowser::MvDetail => match key.code {
                KeyCode::Esc => {
                    self.catalog_detail_seq = self.catalog_detail_seq.wrapping_add(1);
                    self.catalog_detail_loading = false;
                    if self.catalog_browser == CatalogBrowser::AlbumDetail
                        && self.catalog_origin == CatalogBrowser::ArtistDetail
                        && self.restore_artist_detail()
                    {
                        return true;
                    }
                    self.catalog_browser = self.catalog_origin;
                    self.error = None;
                    true
                }
                KeyCode::Char('A') => {
                    self.open_catalog_search_input(SearchCategory::Album);
                    true
                }
                KeyCode::Char('I') => {
                    self.open_catalog_search_input(SearchCategory::Artist);
                    true
                }
                KeyCode::Char('V') => {
                    self.open_catalog_search_input(SearchCategory::Mv);
                    true
                }
                KeyCode::Char('u') => {
                    self.reload_catalog_detail(tx);
                    true
                }
                KeyCode::Char('/') => {
                    self.catalog_browser = CatalogBrowser::Hidden;
                    self.mode = Mode::SearchInput;
                    self.input.set(self.query.clone());
                    self.focus = Focus::Results;
                    true
                }
                KeyCode::Char('p') => {
                    self.catalog_browser = CatalogBrowser::Hidden;
                    self.open_playlist_search_input();
                    true
                }
                KeyCode::Char('m') => {
                    self.catalog_browser = CatalogBrowser::Hidden;
                    self.load_playlist_view(PlaylistBrowser::Mine, tx);
                    true
                }
                KeyCode::Char('f') => {
                    self.catalog_browser = CatalogBrowser::Hidden;
                    self.load_playlist_view(PlaylistBrowser::Square, tx);
                    true
                }
                KeyCode::Char('t') => {
                    self.catalog_browser = CatalogBrowser::Hidden;
                    self.load_playlist_view(PlaylistBrowser::Toplist, tx);
                    true
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.move_catalog_selection(-1);
                    true
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.move_catalog_selection(1);
                    true
                }
                KeyCode::Home | KeyCode::Char('g') => {
                    if self.catalog_browser == CatalogBrowser::ArtistDetail
                        && self.catalog_section == CatalogSection::Albums
                    {
                        self.catalog_album_index = 0;
                    } else if self.catalog_browser == CatalogBrowser::MvDetail {
                        self.mv_quality_index = 0;
                    } else {
                        self.catalog_track_index = 0;
                    }
                    true
                }
                KeyCode::End | KeyCode::Char('G') => {
                    if self.catalog_browser == CatalogBrowser::ArtistDetail
                        && self.catalog_section == CatalogSection::Albums
                    {
                        let len = self
                            .selected_artist
                            .as_ref()
                            .map(|artist| artist.albums.len())
                            .unwrap_or(0);
                        self.catalog_album_index = len.saturating_sub(1);
                    } else if self.catalog_browser == CatalogBrowser::MvDetail {
                        let len = self
                            .selected_mv
                            .as_ref()
                            .map(|detail| detail.qualities.len())
                            .unwrap_or(0);
                        self.mv_quality_index = len.saturating_sub(1);
                    } else {
                        self.catalog_track_index = self.catalog_tracks.len().saturating_sub(1);
                    }
                    true
                }
                KeyCode::Enter => {
                    if self.catalog_browser == CatalogBrowser::MvDetail {
                        self.play_selected_mv(tx);
                    } else if self.catalog_browser == CatalogBrowser::ArtistDetail
                        && self.catalog_section == CatalogSection::Albums
                    {
                        self.open_selected_artist_album(tx);
                    } else {
                        self.play_selected_catalog_track(tx);
                    }
                    true
                }
                KeyCode::Char('a') => {
                    if self.catalog_browser == CatalogBrowser::MvDetail {
                        self.log("MV 不加入音频播放队列；Enter 直接调起系统播放器");
                    } else if self.catalog_browser == CatalogBrowser::ArtistDetail
                        && self.catalog_section == CatalogSection::Albums
                    {
                        self.log("当前在热门专辑列表；按 Tab 切到热门歌曲后可用 a 入队");
                    } else {
                        self.add_selected_catalog_track();
                    }
                    true
                }
                KeyCode::Tab if self.catalog_browser == CatalogBrowser::ArtistDetail => {
                    self.catalog_section = match self.catalog_section {
                        CatalogSection::Tracks => CatalogSection::Albums,
                        CatalogSection::Albums => CatalogSection::Tracks,
                    };
                    true
                }
                KeyCode::Char('d') => {
                    self.log("d 只用于从播放队列移除；当前详情不支持移除");
                    true
                }
                KeyCode::Tab => {
                    self.toggle_focus();
                    true
                }
                _ => false,
            },
        }
    }

    pub(super) fn move_catalog_selection(&mut self, delta: isize) {
        let (index, len) = if self.catalog_browser == CatalogBrowser::ArtistDetail
            && self.catalog_section == CatalogSection::Albums
        {
            (
                &mut self.catalog_album_index,
                self.selected_artist
                    .as_ref()
                    .map(|artist| artist.albums.len())
                    .unwrap_or(0),
            )
        } else if self.catalog_browser == CatalogBrowser::MvDetail {
            (
                &mut self.mv_quality_index,
                self.selected_mv
                    .as_ref()
                    .map(|detail| detail.qualities.len())
                    .unwrap_or(0),
            )
        } else if self.catalog_browser.is_detail() {
            (&mut self.catalog_track_index, self.catalog_tracks.len())
        } else {
            (&mut self.catalog_index, self.catalog_results.len())
        };
        if len == 0 {
            return;
        }
        *index = (*index as isize + delta).clamp(0, len as isize - 1) as usize;
    }

    pub(super) fn play_selected_catalog_track(&mut self, tx: &UnboundedSender<AppEvent>) {
        let Some(track) = self.catalog_tracks.get(self.catalog_track_index).cloned() else {
            return;
        };
        self.play_track(track, tx);
    }

    pub(super) fn play_selected_mv(&mut self, tx: &UnboundedSender<AppEvent>) {
        let Some(detail) = self.selected_mv.as_ref() else {
            return;
        };
        let Some(quality) = detail.qualities.get(self.mv_quality_index) else {
            self.log("该 MV 没有返回可播放清晰度");
            return;
        };
        let source = detail.mv.source;
        let source_label = source.display_name().to_string();
        let mv_id = detail.mv.mv_id.clone();
        let title = detail.mv.title.clone();
        let br = quality.br;

        self.mv_play_seq = self.mv_play_seq.wrapping_add(1);
        let seq = self.mv_play_seq;
        self.mv_playing = true;
        self.error = None;
        self.log(format!("获取 MV 直链：{title} · {br}P"));

        let platforms = Arc::clone(&self.platforms);
        let opener = Arc::clone(&self.open_media);
        let tx = tx.clone();
        tokio::spawn(async move {
            let send_error = |error: String| {
                let _ = tx.send(AppEvent::MvPlayDone {
                    seq,
                    title: title.clone(),
                    result: Err(error),
                });
            };
            let Some(platform) = platforms.get(&source) else {
                send_error(format!("{source_label}未注册适配器"));
                return;
            };
            let play = match platform.mv_play_url(&mv_id, br).await {
                Ok(play) => play,
                Err(error) => {
                    send_error(format!("{source_label} MV 取流失败: {error}"));
                    return;
                }
            };
            let launch_error = opener(&play.url).err();
            let _ = tx.send(AppEvent::MvPlayDone {
                seq,
                title,
                result: Ok(MvPlaybackInfo {
                    br: play.br,
                    size: play.size,
                    expires_in: play.expires_in,
                    launch_error,
                }),
            });
        });
    }

    pub(super) fn on_mv_play_done(
        &mut self,
        seq: u64,
        title: String,
        result: Result<MvPlaybackInfo, String>,
    ) {
        if seq != self.mv_play_seq {
            return;
        }
        self.mv_playing = false;
        match result {
            Ok(info) => {
                let expires = info
                    .expires_in
                    .map(|seconds| format!(" · 有效期 {seconds}s"))
                    .unwrap_or_default();
                let size = info
                    .size
                    .map(|bytes| format!(" · {}", format_bytes(bytes)))
                    .unwrap_or_default();
                if let Some(error) = info.launch_error {
                    self.error = Some(format!("系统播放器启动失败: {error}"));
                    self.log(format!(
                        "MV「{title}」{}P 直链已获取{size}{expires}，但系统播放器启动失败: {error}",
                        info.br
                    ));
                } else {
                    self.log(format!(
                        "MV「{title}」{}P 直链已获取{size}{expires}，已交给系统播放器",
                        info.br
                    ));
                }
            }
            Err(error) => {
                self.error = Some(error.clone());
                self.log(error);
            }
        }
    }

    pub(super) fn add_selected_catalog_track(&mut self) {
        let Some(track) = self.catalog_tracks.get(self.catalog_track_index).cloned() else {
            return;
        };
        let index = self.queue.push(track.clone());
        self.queue_index = index;
        self.log(format!(
            "已加入队列：{} - {}",
            track.title,
            track.artist_names()
        ));
    }
}
