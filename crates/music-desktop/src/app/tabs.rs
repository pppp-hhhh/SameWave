use std::sync::Arc;

use gpui_kit::Context;
use music_core::{CommentSort, Track};

use crate::app::DesktopApp;
use crate::model::LoadStatus;

impl DesktopApp {
    pub(super) fn ensure_current_tab(&mut self, cx: &mut Context<Self>) {
        match self.state.now_tab {
            crate::model::NowTab::Comments => self.ensure_comments(cx),
            crate::model::NowTab::Similar => self.ensure_similar(cx),
            _ => {}
        }
    }

    pub(crate) fn current_track(&self) -> Option<Track> {
        self.queue.current().cloned()
    }

    fn ensure_comments(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.current_track() else {
            return;
        };
        let key = track.key();
        if self.state.comments_view.track_key == key
            && matches!(
                self.state.comments_view.status,
                LoadStatus::Loading | LoadStatus::Ready
            )
        {
            return;
        }
        let sort = self.state.comments_view.sort;
        self.state.comments_view = crate::model::CommentsView {
            status: LoadStatus::Loading,
            track_key: key.clone(),
            sort,
            items: Vec::new(),
            error: None,
        };
        cx.notify();

        let platforms = Arc::clone(&self.platforms);
        let handle = self.spawn_network(async move {
            let Some(platform) = platforms.get(&track.source) else {
                return Err("评论所属平台适配器缺失".to_string());
            };
            platform
                .comments(&track, sort, 30)
                .await
                .map_err(|error| error.to_string())
        });
        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("评论任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                if app.state.comments_view.track_key != key {
                    return;
                }
                match result {
                    Ok(items) => {
                        app.state.comments_view.status = LoadStatus::Ready;
                        app.state.comments_view.items = items;
                    }
                    Err(error) => {
                        app.state.comments_view.status = LoadStatus::Failed;
                        app.state.comments_view.error = Some(error);
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    fn ensure_similar(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.current_track() else {
            return;
        };
        let key = track.key();
        if self.state.similar_view.track_key == key
            && matches!(
                self.state.similar_view.status,
                LoadStatus::Loading | LoadStatus::Ready
            )
        {
            return;
        }
        self.state.similar_view = crate::model::SimilarView {
            status: LoadStatus::Loading,
            track_key: key.clone(),
            tracks: Arc::from([]),
            error: None,
        };
        cx.notify();

        let platforms = Arc::clone(&self.platforms);
        let handle = self.spawn_network(async move {
            let Some(platform) = platforms.get(&track.source) else {
                return Err("相似歌曲所属平台适配器缺失".to_string());
            };
            platform
                .similar_songs(&track, 24)
                .await
                .map_err(|error| error.to_string())
        });
        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("相似歌曲任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                if app.state.similar_view.track_key != key {
                    return;
                }
                match result {
                    Ok(tracks) => {
                        app.state.similar_view.status = LoadStatus::Ready;
                        app.state.similar_view.tracks = Arc::from(tracks);
                    }
                    Err(error) => {
                        app.state.similar_view.status = LoadStatus::Failed;
                        app.state.similar_view.error = Some(error);
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    pub fn reload_comments(&mut self, sort: CommentSort, cx: &mut Context<Self>) {
        self.state.comments_view.sort = sort;
        self.state.comments_view.status = LoadStatus::Idle;
        self.ensure_comments(cx);
    }
}
