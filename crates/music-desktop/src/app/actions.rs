use std::sync::Arc;

use gpui_kit::{ClipboardItem, Context};
use music_core::{Album, ArtistItem, PlatformId, Track};

use crate::actions::{TrackAction, TrackCommand};
use crate::app::DesktopApp;

impl DesktopApp {
    pub(crate) fn play_album_from_track(&mut self, track: &Track, cx: &mut Context<Self>) {
        let Some(album_id) = track
            .album_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
        else {
            self.state.notice = Some("平台没有返回这首曲目的专辑 id，无法播放专辑".into());
            cx.notify();
            return;
        };
        let title = track
            .album
            .clone()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| "未知专辑".into());
        self.play_album(
            Album {
                source: track.source,
                album_id: album_id.to_string(),
                title,
                artists: track.artists.clone(),
                cover_url: track.cover_url.clone(),
                song_count: None,
            },
            cx,
        );
    }

    pub(crate) fn open_artist_from_track(&mut self, track: &Track, cx: &mut Context<Self>) {
        let Some(artist) = track.artists.iter().find(|artist| {
            artist
                .artist_id
                .as_deref()
                .map(str::trim)
                .is_some_and(|id| !id.is_empty())
        }) else {
            self.state.notice = Some("平台没有返回这首曲目的歌手 id，无法打开歌手页".into());
            cx.notify();
            return;
        };
        self.open_artist(
            ArtistItem {
                source: track.source,
                artist_id: artist.artist_id.clone().unwrap_or_default(),
                name: artist.name.clone(),
                cover_url: None,
            },
            cx,
        );
    }

    pub fn toggle_liked(&mut self, track: Track, cx: &mut Context<Self>) {
        if track.source != PlatformId::Local {
            let Some(platform) = self.platforms.get(&track.source) else {
                return;
            };
            if !platform.capabilities().liked_write {
                self.state.notice = Some(format!(
                    "{} 当前不支持红心写入，状态未改变",
                    track.source.display_name()
                ));
                cx.notify();
                return;
            }
        }
        let key = track.key();
        let now_liked = !self.state.liked_keys.contains(&key);
        let liked_keys = Arc::make_mut(&mut self.state.liked_keys);
        if now_liked {
            liked_keys.insert(key.clone());
        } else {
            liked_keys.remove(&key);
        }
        cx.notify();

        if track.source == PlatformId::Local {
            return;
        }
        let platforms = Arc::clone(&self.platforms);
        let source = track.source;
        let source_id = track.source_id.clone();
        let handle = self.spawn_network(async move {
            let Some(platform) = platforms.get(&source) else {
                return Err("平台适配器缺失".to_string());
            };
            platform
                .set_track_liked(&source_id, now_liked)
                .await
                .map_err(|error| error.to_string())
        });
        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("红心任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                if let Err(error) = result {
                    let liked_keys = Arc::make_mut(&mut app.state.liked_keys);
                    if now_liked {
                        liked_keys.remove(&key);
                    } else {
                        liked_keys.insert(key);
                    }
                    app.state.notice = Some(error);
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    pub fn handle_track_action(&mut self, action: &TrackAction, cx: &mut Context<Self>) {
        let track = action.track.clone();
        let queue_index = action.queue_index;
        match &action.command {
            TrackCommand::PlayNow => {
                if let Some(index) = queue_index {
                    self.play_queue_index(index, cx);
                } else if self.state.page == crate::model::Page::Playlist {
                    // 歌单详情页里的「立即播放」保留歌单上下文，
                    // 否则页面会在播放后立刻变成空态。
                    self.play_from_playlist(track, action.queue.to_vec(), cx);
                } else {
                    self.play_from_list(track, action.queue.to_vec(), cx);
                }
            }
            TrackCommand::PlayNext => self.play_next_track(track, cx),
            TrackCommand::AddToQueue => self.add_to_queue(track, cx),
            TrackCommand::ToggleLike => self.toggle_liked(track, cx),
            TrackCommand::PlayAlbum => self.play_album_from_track(&track, cx),
            TrackCommand::OpenArtist => self.open_artist_from_track(&track, cx),
            TrackCommand::CopyInfo => {
                let mut text = format!("{} - {}", track.title, track.artist_names());
                if let Some(album) = track
                    .album
                    .as_deref()
                    .filter(|album| !album.trim().is_empty())
                {
                    text.push_str(&format!("\n专辑: {album}"));
                }
                text.push_str(&format!("\n平台: {}", track.source.display_name()));
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.state.notice = Some("已复制歌曲信息".into());
                cx.notify();
            }
            TrackCommand::RemoveFromQueue(index) => self.remove_queue_index(*index, cx),
            TrackCommand::MoveInQueue { from, to } => self.move_queue_item(*from, *to, cx),
            TrackCommand::AddToPlaylist {
                playlist_id,
                playlist_name,
            } => self.add_track_to_playlist(track, playlist_id.clone(), playlist_name.clone(), cx),
            TrackCommand::RemoveFromPlaylist {
                playlist_id,
                playlist_name,
            } => self.remove_track_from_playlist(
                track,
                playlist_id.clone(),
                playlist_name.clone(),
                cx,
            ),
        }
    }

    pub(super) fn add_track_to_playlist(
        &mut self,
        track: Track,
        playlist_id: String,
        playlist_name: String,
        cx: &mut Context<Self>,
    ) {
        let playlist = self
            .state
            .library_view
            .playlists
            .iter()
            .find(|playlist| playlist.source == track.source && playlist.playlist_id == playlist_id)
            .cloned();
        let Some(playlist) = playlist else {
            self.state.notice = Some("只能添加到同一平台的自己的歌单".into());
            cx.notify();
            return;
        };
        let Some(platform) = self.platforms.get(&playlist.source) else {
            self.state.notice = Some("歌单所属平台适配器缺失".into());
            cx.notify();
            return;
        };
        if !platform.capabilities().playlist_write {
            self.state.notice = Some(format!(
                "{} 当前账号没有歌单写入能力",
                playlist.source.display_name()
            ));
            cx.notify();
            return;
        }

        let platforms = Arc::clone(&self.platforms);
        let source = playlist.source;
        let target_id = playlist.playlist_id.clone();
        let source_id = track.source_id.clone();
        let handle = self.spawn_network(async move {
            let Some(platform) = platforms.get(&source) else {
                return Err("歌单所属平台适配器缺失".to_string());
            };
            platform
                .add_playlist_tracks(&target_id, &[source_id])
                .await
                .map_err(|error| error.to_string())
        });
        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("添加任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(()) => {
                        app.state.notice = Some(format!("已添加到「{playlist_name}」"));
                        if app
                            .state
                            .playlist_view
                            .summary
                            .as_ref()
                            .is_some_and(|summary| {
                                summary.playlist_id == playlist_id && summary.source == source
                            })
                        {
                            if let Some(summary) = app.state.playlist_view.summary.clone() {
                                app.load_playlist(summary, cx);
                            }
                        }
                    }
                    Err(error) => {
                        app.state.notice = Some(format!("添加到歌单失败: {error}"));
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    fn remove_track_from_playlist(
        &mut self,
        track: Track,
        playlist_id: String,
        playlist_name: String,
        cx: &mut Context<Self>,
    ) {
        let Some(platform) = self.platforms.get(&track.source) else {
            self.state.notice = Some("曲目所属平台适配器缺失".into());
            cx.notify();
            return;
        };
        if !platform.capabilities().playlist_write {
            self.state.notice = Some(format!(
                "{} 当前账号没有歌单写入能力",
                track.source.display_name()
            ));
            cx.notify();
            return;
        }

        let platforms = Arc::clone(&self.platforms);
        let source = track.source;
        let target_id = playlist_id.clone();
        let source_id = track.source_id.clone();
        let handle = self.spawn_network(async move {
            let Some(platform) = platforms.get(&source) else {
                return Err("曲目所属平台适配器缺失".to_string());
            };
            platform
                .del_playlist_tracks(&target_id, &[source_id])
                .await
                .map_err(|error| error.to_string())
        });
        let task = cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|error| Err(format!("移除任务异常: {error}")));
            let _ = this.update(cx, |app, cx| {
                match result {
                    Ok(()) => {
                        app.state.notice = Some(format!("已从「{playlist_name}」移除"));
                        if app
                            .state
                            .playlist_view
                            .summary
                            .as_ref()
                            .is_some_and(|summary| {
                                summary.playlist_id == playlist_id && summary.source == source
                            })
                        {
                            if let Some(summary) = app.state.playlist_view.summary.clone() {
                                app.load_playlist(summary, cx);
                            }
                        }
                    }
                    Err(error) => {
                        app.state.notice = Some(format!("从歌单移除失败: {error}"));
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }
}
