use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{Context, Window};
use music_core::{SearchCategory, SearchHit, SearchQuery, Track};
use music_service::aggregate::search_all;

use crate::app::DesktopApp;
use crate::model::{LoadStatus, Page, SearchView};

impl DesktopApp {
    pub fn set_search_category(&mut self, category: SearchCategory, cx: &mut Context<Self>) {
        self.state.search_category = category;
        self.state.search_nav_all = false;
        if !self.state.search_keyword.trim().is_empty() {
            self.run_search(cx);
        } else {
            cx.notify();
        }
    }

    /// 切回「综合」：混合展示各类型结果，不做类型过滤。
    pub fn show_search_all(&mut self, cx: &mut Context<Self>) {
        self.state.search_nav_all = true;
        self.state.search_view.multi_category = true;
        if !self.state.search_keyword.trim().is_empty() {
            // 已有结果时直接切页面，不重复请求；否则按默认类型请求一次。
            if self.state.search_view.hits.is_empty() {
                self.run_search(cx);
            } else {
                cx.notify();
            }
        } else {
            cx.notify();
        }
    }

    pub fn run_search(&mut self, cx: &mut Context<Self>) {
        self.search_with_limit(30, true, cx);
    }

    pub fn load_more_search(&mut self, cx: &mut Context<Self>) {
        if matches!(self.state.search_view.status, LoadStatus::Loading) {
            return;
        }
        let next = self.state.search_view.limit.saturating_add(30).min(120);
        if next <= self.state.search_view.limit {
            return;
        }
        self.search_with_limit(next, false, cx);
    }

    /// 类型页滚动到底时的兜底请求。
    ///
    /// 综合页一次请求了全部类型，切到某个类型页通常已经有数据；
    /// 只有该类型确实为空时才单独补请求一次，避免重复打接口。
    pub fn request_search_category_if_empty(
        &mut self,
        category: SearchCategory,
        cx: &mut Context<Self>,
    ) {
        if self.state.search_keyword.trim().is_empty()
            || self.state.search_view.category_loaded.contains(&category)
            || self
                .state
                .search_view
                .hits
                .iter()
                .any(|hit| search_hit_category(hit) == Some(category))
        {
            return;
        }
        self.request_search_category(category, cx);
    }

    fn request_search_category(&mut self, category: SearchCategory, cx: &mut Context<Self>) {
        if matches!(self.state.search_view.status, LoadStatus::Loading) {
            return;
        }
        let keyword = self.state.search_keyword.trim().to_string();
        if keyword.is_empty() {
            return;
        }
        self.state.search_view.category_loaded.insert(category);
        let limit = self.state.search_view.limit.max(30);
        self.state.search_view.status = LoadStatus::Loading;
        cx.notify();

        let platforms = Arc::clone(&self.platforms);
        let order = self.config.platform_order.clone();
        let handle = self.spawn_network(async move {
            search_all(
                &platforms,
                &order,
                &SearchQuery::new(keyword, category, limit),
            )
            .await
        });
        let task = cx.spawn(async move |this, cx| {
            let results = handle.await.unwrap_or_default();
            let _ = this.update(cx, |app, cx| {
                let mut hits = Vec::new();
                let mut errors = Vec::new();
                for result in results {
                    match result.result {
                        Ok(platform_hits) => hits.extend(platform_hits),
                        Err(error) => {
                            errors.push(format!("{}: {error}", result.platform.display_name()))
                        }
                    }
                }
                let mut seen = HashSet::new();
                hits.retain(|hit| seen.insert(search_hit_key(hit)));
                app.state.search_view.hits.extend(hits);
                app.state.search_view.errors.extend(errors);
                app.state.search_view.status = LoadStatus::Ready;
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    fn search_with_limit(&mut self, limit: usize, reset: bool, cx: &mut Context<Self>) {
        let keyword = self.state.search_keyword.trim().to_string();
        if keyword.is_empty() {
            self.navigate(Page::Search);
            self.state.search_view = SearchView::default();
            cx.notify();
            return;
        }

        self.navigate(Page::Search);
        self.state.search_view.status = LoadStatus::Loading;
        if reset {
            self.state.search_view.hits.clear();
        }
        self.state.search_view.errors.clear();
        self.state.search_view.query = keyword.clone();
        self.state.search_view.limit = limit;
        self.state.search_view.exhausted = false;
        self.state.search_view.suggestions.clear();
        self.state.search_view.suggestions_for.clear();
        // 综合页（或空关键词回到搜索页）一次请求全部类型，再在前端按类型分页；
        // 类型页只请求该类型，省流量。
        let category = self.state.search_category;
        let multi_category = self.state.search_nav_all;
        let request_category = if multi_category {
            // 综合页用单曲接口取回混合结果，类型页再按类型分页展示。
            SearchCategory::Song
        } else {
            category
        };
        self.state.search_view.multi_category = multi_category;
        self.state.search_view.category_loaded.clear();
        cx.notify();

        let platforms = Arc::clone(&self.platforms);
        let order = self.config.platform_order.clone();
        let started = Instant::now();
        let handle = self.spawn_network(async move {
            let query = SearchQuery::new(keyword, request_category, limit);
            let results = search_all(&platforms, &order, &query).await;
            (results, started.elapsed().as_millis() as u64)
        });

        let task = cx.spawn(async move |this, cx| {
            let Ok((results, elapsed_ms)) = handle.await else {
                let _ = this.update(cx, |app, cx| {
                    app.state.search_view.status = LoadStatus::Failed;
                    app.state.search_view.errors = vec!["搜索任务异常终止".into()];
                    cx.notify();
                });
                return;
            };

            let _ = this.update(cx, |app, cx| {
                let mut hits = Vec::new();
                let mut errors = Vec::new();
                let mut exhausted = true;
                let mut any_success = false;
                for result in results {
                    match result.result {
                        Ok(platform_hits) => {
                            any_success = true;
                            if platform_hits.len() >= limit {
                                exhausted = false;
                            }
                            hits.extend(platform_hits);
                        }
                        Err(error) => {
                            errors.push(format!("{}: {error}", result.platform.display_name()));
                        }
                    }
                }
                let mut seen = HashSet::new();
                hits.retain(|hit| seen.insert(search_hit_key(hit)));
                app.state.search_view.hits = hits;
                app.state.search_view.errors = errors;
                app.state.search_view.elapsed_ms = elapsed_ms;
                app.state.search_view.exhausted = !any_success || exhausted;
                app.state.search_view.status = LoadStatus::Ready;
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    pub fn update_search_suggestions(&mut self, cx: &mut Context<Self>) {
        let keyword = self.state.search_keyword.trim().to_string();
        self.search_suggest_seq = self.search_suggest_seq.wrapping_add(1);
        let seq = self.search_suggest_seq;
        if keyword.is_empty() {
            self.state.search_view.suggestions.clear();
            self.state.search_view.suggestions_for.clear();
            cx.notify();
            return;
        }

        let platforms = Arc::clone(&self.platforms);
        let order = self.config.platform_order.clone();
        let request_keyword = keyword.clone();
        let search_keyword = keyword.clone();
        let handle = self.spawn_network(async move {
            tokio::time::sleep(Duration::from_millis(220)).await;
            let mut suggestions = Vec::new();
            for id in order {
                let Some(platform) = platforms.get(&id) else {
                    continue;
                };
                if let Ok(mut items) = platform.search_suggestions(&search_keyword, 8).await {
                    suggestions.append(&mut items);
                }
            }
            let mut seen = HashSet::new();
            suggestions.retain(|item| {
                let item = item.trim();
                !item.is_empty() && seen.insert(item.to_string())
            });
            suggestions.truncate(8);
            suggestions
        });
        let task = cx.spawn(async move |this, cx| {
            let suggestions = handle.await.unwrap_or_default();
            let _ = this.update(cx, |app, cx| {
                if app.search_suggest_seq != seq
                    || app.state.search_keyword.trim() != request_keyword
                {
                    return;
                }
                app.state.search_view.suggestions_for = request_keyword;
                app.state.search_view.suggestions = suggestions;
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    pub fn open_search_hit(&mut self, hit: SearchHit, cx: &mut Context<Self>) {
        match hit {
            SearchHit::Album(album) => self.play_album(album, cx),
            SearchHit::Artist(artist) => self.open_artist(artist, cx),
            SearchHit::Playlist(playlist) => self.open_playlist(playlist, cx),
            SearchHit::Track(track) => {
                let tracks = self.search_tracks();
                self.play_from_search(track, tracks, cx);
            }
            SearchHit::Mv(mv) => self.open_mv(mv, cx),
            SearchHit::Lyric(hit) => {
                self.state.search_keyword = format!(
                    "{} {}",
                    hit.title,
                    hit.artists
                        .iter()
                        .map(|artist| artist.name.as_str())
                        .collect::<Vec<_>>()
                        .join("/")
                );
                self.state.search_category = SearchCategory::Song;
                self.state.search_nav_all = false;
                self.run_search(cx);
            }
        }
    }

    fn search_tracks(&self) -> Vec<Track> {
        self.state
            .search_view
            .hits
            .iter()
            .filter_map(|hit| match hit {
                SearchHit::Track(track) => Some(track.clone()),
                _ => None,
            })
            .collect()
    }

    pub(super) fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate(Page::Search);
        self.close_playbar_popups(cx);
        let input = self.search_input.clone();
        window.defer(cx, move |window, cx| {
            input.update(cx, |state, cx| state.focus(window, cx));
        });
        cx.notify();
    }
}

fn search_hit_key(hit: &SearchHit) -> String {
    match hit {
        SearchHit::Track(track) => format!("track:{}", track.key()),
        SearchHit::Album(album) => format!("album:{}:{}", album.source, album.album_id),
        SearchHit::Artist(artist) => format!("artist:{}:{}", artist.source, artist.artist_id),
        SearchHit::Playlist(playlist) => {
            format!("playlist:{}:{}", playlist.source, playlist.playlist_id)
        }
        SearchHit::Mv(mv) => format!("mv:{}:{}", mv.source, mv.mv_id),
        SearchHit::Lyric(lyric) => format!("lyric:{}:{}", lyric.source, lyric.song_id),
    }
}

#[cfg(test)]
mod tests {
    use super::search_hit_category;
    use music_core::{LyricHit, PlatformId, SearchCategory, SearchHit};

    #[test]
    fn lyric_hit_maps_to_lyric_category() {
        let hit = SearchHit::Lyric(LyricHit {
            source: PlatformId::Netease,
            song_id: "1".into(),
            title: "晴天".into(),
            artists: Vec::new(),
            snippet: None,
        });
        assert_eq!(search_hit_category(&hit), Some(SearchCategory::Lyric));
    }
}

/// 搜索结果对应的统一分类；综合页与类型页共用这一份映射。
pub(crate) fn search_hit_category(hit: &SearchHit) -> Option<SearchCategory> {
    match hit {
        SearchHit::Track(_) => Some(SearchCategory::Song),
        SearchHit::Album(_) => Some(SearchCategory::Album),
        SearchHit::Artist(_) => Some(SearchCategory::Artist),
        SearchHit::Playlist(_) => Some(SearchCategory::Playlist),
        SearchHit::Mv(_) => Some(SearchCategory::Mv),
        SearchHit::Lyric(_) => Some(SearchCategory::Lyric),
    }
}
