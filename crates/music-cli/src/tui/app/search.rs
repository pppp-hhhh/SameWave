//! 统一搜索、平台作用域与结果列。

use super::*;

impl App {
    pub(super) fn start_search(&mut self, keyword: String, tx: &UnboundedSender<AppEvent>) {
        let keyword = keyword.trim().to_string();
        if keyword.is_empty() {
            return;
        }
        self.search_seq += 1;
        let seq = self.search_seq;
        self.query = keyword.clone();
        self.search_loading = true;
        self.error = None;
        self.search_items.clear();
        self.result_indices.clear();
        for id in self.result_columns() {
            self.result_indices.insert(id, 0);
        }
        self.result_platform = self.default_result_platform();
        self.focus = Focus::Results;
        self.mode = Mode::Normal;
        self.log(format!(
            "统一搜索: {keyword} · 歌曲 / 专辑 / 歌手 · 作用域 {}",
            self.scope_label()
        ));

        let platforms = Arc::clone(&self.platforms);
        let order = self.scope_order();
        let tx = tx.clone();
        tokio::spawn(async move {
            let categories = [
                (SearchCategory::Song, 10),
                (SearchCategory::Album, 6),
                (SearchCategory::Artist, 6),
            ];
            let tasks = categories.into_iter().map(|(category, limit)| {
                let platforms = Arc::clone(&platforms);
                let order = order.clone();
                let keyword = keyword.clone();
                async move {
                    let query = SearchQuery::new(keyword, category, limit);
                    let batch =
                        music_service::aggregate::search_all(&platforms, &order, &query).await;
                    let batch: Vec<_> = batch
                        .into_iter()
                        .map(|result| {
                            (
                                result.platform,
                                result.result.map_err(|error| anyhow!(error)),
                            )
                        })
                        .collect();
                    (category, batch)
                }
            });
            let batches = futures::future::join_all(tasks).await;
            let mut results = Vec::new();
            for (category, batch) in batches {
                for (id, result) in batch {
                    results.push((id, category, result));
                }
            }
            let _ = tx.send(AppEvent::SearchDone {
                seq,
                keyword,
                results,
            });
        });
    }

    pub(super) fn on_search_done(
        &mut self,
        seq: u64,
        keyword: String,
        results: Vec<(PlatformId, SearchCategory, Result<Vec<SearchHit>>)>,
    ) {
        if seq != self.search_seq {
            return;
        }
        self.search_loading = false;
        self.query = keyword;

        let mut grouped: HashMap<PlatformId, Vec<SearchItem>> = HashMap::new();
        let mut seen = HashSet::new();
        for (id, _category, result) in results {
            match result {
                Ok(hits) => {
                    for hit in hits {
                        let Some(item) = SearchItem::from_hit(hit) else {
                            continue;
                        };
                        if seen.insert(item.dedupe_key()) {
                            grouped.entry(id).or_default().push(item);
                        }
                    }
                }
                Err(error) => {
                    self.log(format!("{} 搜索失败: {error}", id.display_name()));
                }
            }
        }
        let mut items = Vec::new();
        for id in &self.order {
            if let Some(mut platform_items) = grouped.remove(id) {
                platform_items.sort_by_key(SearchItem::category_rank);
                items.extend(platform_items);
            }
        }
        for (_, platform_items) in grouped {
            items.extend(platform_items);
        }
        self.search_items = items;
        self.reset_result_indices();
        if self.search_items.is_empty() {
            self.error = Some(format!("没有搜到「{}」", self.query));
        } else {
            self.log(format!(
                "共 {} 条结果（{}）",
                self.search_items.len(),
                search_counts(self.order.as_slice(), &self.search_items)
            ));
        }
    }

    pub(super) fn reset_result_indices(&mut self) {
        self.result_indices.clear();
        for id in self.result_columns() {
            self.result_indices.insert(id, 0);
        }
        self.result_platform = self.default_result_platform();
    }

    /// 全局平台作用域：全部 → 各平台 → 全部。
    pub(super) fn cycle_platform_scope(&mut self, tx: &UnboundedSender<AppEvent>) {
        if self.scope_locked {
            let message = format!("平台作用域已由 --only 锁定为 {}", self.scope_label());
            self.error = Some(message.clone());
            self.log(message);
            return;
        }
        let mut options = vec![None];
        for id in &self.order {
            if !options.contains(&Some(*id)) {
                options.push(Some(*id));
            }
        }
        let current = options
            .iter()
            .position(|option| *option == self.platform_scope)
            .unwrap_or(0);
        self.platform_scope = options[(current + 1) % options.len()];
        if let Some(id) = self.platform_scope {
            self.playlist_platform = id;
        }
        self.result_platform = self.default_result_platform();

        let label = self
            .platform_scope
            .map(|id| id.display_name())
            .unwrap_or("全部平台");
        self.log(format!("平台作用域: {label}"));
        self.resync_scope(tx);
    }

    /// 作用域切换后，让当前打开的浏览层跟着切换；没有浏览层时重跑单曲搜索。
    pub(super) fn resync_scope(&mut self, tx: &UnboundedSender<AppEvent>) {
        if let Some(id) = self.platform_scope {
            self.playlist_platform = id;
        } else if !self.order.contains(&self.playlist_platform) {
            if let Some(id) = self.order.first().copied() {
                self.playlist_platform = id;
            }
        }

        if self.track_browser != TrackBrowser::Hidden {
            self.track_list_seq = self.track_list_seq.wrapping_add(1);
            self.track_list_loading = false;
            let view = self.track_browser;
            if !self.track_view_supported(view) {
                self.track_browser = TrackBrowser::Hidden;
                self.track_list.clear();
                self.track_index = 0;
                return;
            }
            self.load_track_view(view, tx);
            return;
        }

        if self.catalog_browser != CatalogBrowser::Hidden {
            self.catalog_detail_seq = self.catalog_detail_seq.wrapping_add(1);
            self.catalog_detail_loading = false;
            if self.catalog_browser.is_detail() {
                self.catalog_browser = self.catalog_origin;
            }
            self.selected_album = None;
            self.selected_artist = None;
            self.selected_mv = None;
            self.catalog_tracks.clear();
            self.catalog_track_index = 0;
            self.mv_quality_index = 0;
            if let Some(kind) = self.catalog_browser.kind() {
                let keyword = self.catalog_query.clone();
                if keyword.trim().is_empty() {
                    self.catalog_loading = false;
                    self.catalog_results.clear();
                    self.catalog_index = 0;
                } else {
                    self.start_catalog_search(kind, keyword, tx);
                }
                return;
            }
        }

        if self.playlist_browser != PlaylistBrowser::Hidden {
            self.playlist_detail_seq = self.playlist_detail_seq.wrapping_add(1);
            self.playlist_detail_loading = false;
            if self.playlist_browser == PlaylistBrowser::Detail {
                self.playlist_browser = self.playlist_origin;
            }
            self.selected_playlist = None;
            self.playlist_tracks.clear();
            self.playlist_track_index = 0;
            let view = self.playlist_browser;
            if !self.ensure_playlist_view_supported(view) {
                self.playlist_browser = PlaylistBrowser::Hidden;
                self.playlist_results.clear();
                self.playlist_index = 0;
                return;
            }
            match view {
                PlaylistBrowser::Search => {
                    let keyword = self.playlist_query.clone();
                    if keyword.trim().is_empty() {
                        self.prepare_playlist_list(PlaylistBrowser::Search);
                        self.playlist_loading = false;
                    } else {
                        self.start_playlist_search(keyword, tx);
                    }
                }
                PlaylistBrowser::Mine | PlaylistBrowser::Square | PlaylistBrowser::Toplist => {
                    self.load_playlist_view(view, tx)
                }
                PlaylistBrowser::Detail | PlaylistBrowser::Hidden => {}
            }
            return;
        }

        if !self.query.trim().is_empty() {
            let keyword = self.query.clone();
            self.start_search(keyword, tx);
        }
    }

    pub(crate) fn capabilities_for(&self, id: PlatformId) -> music_core::PlatformCapabilities {
        self.platforms
            .get(&id)
            .map(|platform| platform.capabilities())
            .unwrap_or_default()
    }

    pub(super) fn scope_order(&self) -> Vec<PlatformId> {
        match self.platform_scope {
            Some(id) => vec![id],
            None => self.order.clone(),
        }
    }

    pub(crate) fn scope_label(&self) -> String {
        self.platform_scope
            .map(|id| id.display_name().to_string())
            .unwrap_or_else(|| "全部平台".to_string())
    }

    pub(crate) fn result_columns(&self) -> Vec<PlatformId> {
        let mut columns = self
            .order
            .iter()
            .filter(|id| self.platforms.contains_key(id))
            .copied()
            .collect::<Vec<_>>();
        if columns.is_empty() {
            columns = self.order.clone();
        }
        columns
    }

    pub(crate) fn active_result_platform(&self) -> Option<PlatformId> {
        let columns = self.result_columns();
        self.result_platform
            .filter(|id| columns.contains(id))
            .or_else(|| columns.first().copied())
    }

    pub(crate) fn results_for_platform(&self, id: PlatformId) -> impl Iterator<Item = &SearchItem> {
        self.search_items
            .iter()
            .filter(move |item| item.source() == id)
    }

    pub(crate) fn result_count_for_platform(&self, id: PlatformId) -> usize {
        self.results_for_platform(id).count()
    }

    pub(crate) fn result_index_for_platform(&self, id: PlatformId) -> usize {
        self.result_indices.get(&id).copied().unwrap_or(0)
    }

    pub(super) fn default_result_platform(&self) -> Option<PlatformId> {
        self.platform_scope
            .or_else(|| {
                self.order
                    .iter()
                    .find(|id| self.search_items.iter().any(|item| item.source() == **id))
                    .copied()
            })
            .or_else(|| self.result_columns().first().copied())
    }

    pub(super) fn selected_result_track(&self) -> Option<Track> {
        self.selected_result_item()
            .and_then(|item| item.as_track().cloned())
    }

    pub(super) fn selected_result_item(&self) -> Option<&SearchItem> {
        let id = self.active_result_platform()?;
        self.results_for_platform(id)
            .nth(self.result_index_for_platform(id))
    }

    pub(super) fn handle_search_key(&mut self, key: KeyEvent, tx: &UnboundedSender<AppEvent>) {
        match key.code {
            KeyCode::Enter => {
                let keyword = self.input.as_str().to_string();
                self.mode = Mode::Normal;
                self.start_search(keyword, tx);
            }
            KeyCode::Esc => {
                self.mode = Mode::Normal;
                self.input.set(self.query.clone());
            }
            _ => {
                self.input.handle_key(&key);
            }
        }
    }
}
