use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{Context, Window};
use music_core::PlatformId;
use music_core::PlatformStatus;
use music_service::session::inspect;

use crate::app::DesktopApp;
use crate::model::LoginView;

impl DesktopApp {
    /// 重建平台注册表。
    ///
    /// 适配器在构造时把 Cookie / token 读进内存，删除会话文件不会影响已构造
    /// 的实例；登录或登出后必须重建，否则状态巡检仍读旧凭据。
    fn rebuild_platforms(&mut self) -> Result<(), String> {
        let platforms = music_adapter::build_platforms().map_err(|error| error.to_string())?;
        self.platforms = Arc::new(platforms);
        Ok(())
    }

    pub(crate) fn refresh_sessions(&mut self, cx: &mut Context<Self>) {
        self.session_seq = self.session_seq.wrapping_add(1);
        let seq = self.session_seq;
        let platforms = Arc::clone(&self.platforms);
        let order = self.config.platform_order.clone();
        let handle = self.spawn_network(async move {
            let started = Instant::now();
            let snapshot = inspect(&platforms, &order).await;
            (snapshot, started.elapsed().as_millis() as u64)
        });
        let task = cx.spawn(async move |this, cx| {
            let (snapshot, elapsed_ms) = match handle.await {
                Ok(result) => result,
                Err(error) => {
                    let _ = this.update(cx, |app, cx| {
                        app.state.notice = Some(format!("账号巡检失败: {error}"));
                        cx.notify();
                    });
                    return;
                }
            };
            let _ = this.update(cx, |app, cx| {
                if app.session_seq != seq {
                    return;
                }
                app.state.sessions = snapshot.sessions;
                app.state.sessions_elapsed_ms = elapsed_ms;
                cx.notify();
            });
        });
        self.tasks.push(task);
    }

    pub fn logout_platform(&mut self, platform: PlatformId, cx: &mut Context<Self>) {
        let result = match platform {
            PlatformId::Netease => {
                use music_adapter::netease::web::NeteaseWebPlatform;
                NeteaseWebPlatform::from_env()
                    .and_then(|platform| platform.clear_session().map(|_| ()))
                    .map_err(|error| error.to_string())
            }
            PlatformId::Kugou => music_adapter::kugou::live::clear_session()
                .map(|_| ())
                .map_err(|error| error.to_string()),
            PlatformId::QQ => {
                use music_adapter::qq::live::QqLoginClient;
                QqLoginClient::from_env()
                    .and_then(|client| client.clear_session().map(|_| ()))
                    .map_err(|error| error.to_string())
            }
            PlatformId::Local => Ok(()),
        };
        match result {
            Ok(()) => {
                self.state.notice = Some(format!("已删除 {} 的本地会话", platform.display_name()));
                for session in self
                    .state
                    .sessions
                    .iter_mut()
                    .filter(|session| session.platform == platform)
                {
                    session.status = Ok(PlatformStatus::LoggedOut);
                }
                match self.rebuild_platforms() {
                    Ok(()) => {
                        self.refresh_sessions(cx);
                        self.refresh_library(cx);
                    }
                    Err(error) => {
                        self.state.notice =
                            Some(format!("已删除本地会话，但重建平台失败: {error}"));
                    }
                }
            }
            Err(error) => {
                self.state.notice = Some(format!("退出登录失败: {error}"));
            }
        }
        cx.notify();
    }

    pub fn move_platform_up(&mut self, id: PlatformId, cx: &mut Context<Self>) {
        if let Some(index) = self
            .config
            .platform_order
            .iter()
            .position(|item| *item == id)
        {
            if index > 0 {
                self.config.platform_order.swap(index - 1, index);
                self.persist_config(cx);
            }
        }
    }

    pub fn move_platform_down(&mut self, id: PlatformId, cx: &mut Context<Self>) {
        if let Some(index) = self
            .config
            .platform_order
            .iter()
            .position(|item| *item == id)
        {
            if index + 1 < self.config.platform_order.len() {
                self.config.platform_order.swap(index, index + 1);
                self.persist_config(cx);
            }
        }
    }

    pub(super) fn persist_config(&mut self, cx: &mut Context<Self>) {
        if let Some(store) = &self.config_store {
            if let Err(error) = store.save(&self.config) {
                self.state.notice = Some(format!("保存配置失败: {error}"));
            }
        } else {
            self.state.notice = Some("配置目录不可用，改动仅保留在本次运行".into());
        }
        cx.notify();
    }

    /// 窗口关闭前保存现场：当前页面、窗口位置尺寸与音量。
    ///
    /// 回调每帧注册一次；gpui 对同一窗口只保留最后一个回调，所以这里不会越积越多。
    pub(super) fn watch_window_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entity = cx.entity();
        window.on_window_should_close(cx, move |window, cx| {
            let bounds = window.bounds();
            let _ = entity.update(cx, |app, _cx| {
                app.config.last_page = Some(app.state.page.as_str().to_string());
                app.config.window = Some(music_store::config::WindowPlacement {
                    x: bounds.origin.x.as_f32(),
                    y: bounds.origin.y.as_f32(),
                    width: bounds.size.width.as_f32(),
                    height: bounds.size.height.as_f32(),
                });
                app.config.volume = Some(app.state.snapshot.volume);
                app.config.queue = app.queue_state();
                if let Some(store) = &app.config_store {
                    if let Err(error) = store.save(&app.config) {
                        tracing::warn!("保存窗口状态失败: {error}");
                    }
                }
            });
            true
        });
    }

    /// 把当前队列整理成可持久化的状态；空队列返回 `None`。
    pub(super) fn queue_state(&self) -> Option<music_store::config::QueueState> {
        if self.queue.is_empty() {
            return None;
        }
        Some(music_store::config::QueueState {
            tracks: self.queue.items().to_vec(),
            current: self.queue.current_index(),
            repeat: match self.queue.repeat() {
                music_player::queue::RepeatMode::Off => "off",
                music_player::queue::RepeatMode::All => "all",
                music_player::queue::RepeatMode::One => "one",
            }
            .into(),
            shuffle: self.queue.shuffle(),
        })
    }

    /// 队列变化后延迟保存：切歌、增删、拖动、改模式都会走到这里，
    /// 500ms 内的连续变化合并成一次写盘。窗口关闭时另有同步保存兜底。
    pub(super) fn schedule_queue_persist(&mut self, cx: &mut Context<Self>) {
        self.config.queue = self.queue_state();
        if self.config_store.is_none() {
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let _ = this.update(cx, |app, cx| {
                app.queue_persist_task = None;
                if let Some(store) = &app.config_store {
                    if let Err(error) = store.save(&app.config) {
                        tracing::warn!("保存播放队列失败: {error}");
                    }
                }
                cx.notify();
            });
        });
        self.queue_persist_task = Some(task);
    }

    pub fn start_login(&mut self, platform: PlatformId, cx: &mut Context<Self>) {
        self.state.login_view = LoginView {
            busy: Some(platform),
            qr_url: None,
            status: "正在连接登录服务器…".into(),
            error: None,
        };
        cx.notify();

        if platform == PlatformId::QQ {
            self.state.login_view.busy = None;
            self.state.login_view.error = Some(
                "QQ 网页扫码需要图片二维码；桌面端当前请用 `cargo run -- login qq --method web-cookie` 导入浏览器 Cookie。"
                    .into(),
            );
            cx.notify();
            return;
        }

        self.begin_qr_login(platform, cx);
    }

    fn begin_qr_login(&mut self, platform: PlatformId, cx: &mut Context<Self>) {
        use std::sync::Mutex;

        let progress = Arc::new(Mutex::new((None::<String>, String::new())));
        let progress_for_task = Arc::clone(&progress);
        let progress_for_ui = Arc::clone(&progress);
        let runtime_handle = self.runtime.handle().clone();
        let task = cx.spawn(async move |this, cx| {
            let join = runtime_handle.spawn(async move {
                match platform {
                    PlatformId::Netease => {
                        use music_adapter::netease::web::NeteaseWebPlatform;
                        let platform =
                            NeteaseWebPlatform::from_env().map_err(|error| error.to_string())?;
                        let qr_progress = Arc::clone(&progress_for_task);
                        let status_progress = Arc::clone(&progress_for_task);
                        platform
                            .login_with_qr(
                                move |url| {
                                    if let Ok(mut guard) = qr_progress.lock() {
                                        guard.0 = Some(url.to_string());
                                        guard.1 = "等待扫码".into();
                                    }
                                },
                                move |status| {
                                    if let Ok(mut guard) = status_progress.lock() {
                                        guard.1 = status.to_string();
                                    }
                                },
                            )
                            .await
                            .map_err(|error| error.to_string())?;
                        platform.save_session().map_err(|error| error.to_string())?;
                    }
                    PlatformId::Kugou => {
                        use music_adapter::kugou::live::KugouQrLogin;
                        let platform =
                            KugouQrLogin::from_env().map_err(|error| error.to_string())?;
                        let qr_progress = Arc::clone(&progress_for_task);
                        let status_progress = Arc::clone(&progress_for_task);
                        platform
                            .login_with_qr(
                                move |url| {
                                    if let Ok(mut guard) = qr_progress.lock() {
                                        guard.0 = Some(url.to_string());
                                        guard.1 = "等待扫码".into();
                                    }
                                },
                                move |status| {
                                    if let Ok(mut guard) = status_progress.lock() {
                                        guard.1 = status.to_string();
                                    }
                                },
                            )
                            .await
                            .map_err(|error| error.to_string())?;
                    }
                    PlatformId::QQ => {
                        return Err("QQ 登录请使用命令行导入浏览器 Cookie".into());
                    }
                    PlatformId::Local => return Err("本地音乐不需要登录".into()),
                }
                Ok::<(), String>(())
            });

            loop {
                if join.is_finished() {
                    break;
                }
                let (url, status) = progress_for_ui
                    .lock()
                    .map(|guard| (guard.0.clone(), guard.1.clone()))
                    .unwrap_or((None, String::new()));
                let _ = this.update(cx, |app, cx| {
                    let changed = app.state.login_view.qr_url != url
                        || (app.state.login_view.qr_url.is_some()
                            && !status.is_empty()
                            && app.state.login_view.status != status);
                    if changed || app.state.login_view.qr_url.is_none() {
                        app.state.login_view.qr_url = url;
                        if !status.is_empty() {
                            app.state.login_view.status = status;
                        }
                        cx.notify();
                    }
                });
                cx.background_executor()
                    .timer(Duration::from_millis(350))
                    .await;
            }

            let result = join.await.unwrap_or_else(|error| Err(error.to_string()));
            let _ = this.update(cx, |app, cx| {
                app.state.login_view.busy = None;
                match result {
                    Ok(()) => {
                        app.state.login_view.status = "登录成功".into();
                        app.state.login_view.qr_url = None;
                        match app.rebuild_platforms() {
                            Ok(()) => {
                                app.refresh_sessions(cx);
                                app.refresh_library(cx);
                                app.refresh_home(cx);
                            }
                            Err(error) => {
                                app.state.login_view.error =
                                    Some(format!("登录成功，但重建平台失败: {error}"));
                            }
                        }
                    }
                    Err(error) => {
                        app.state.login_view.status = "登录未完成".into();
                        app.state.login_view.error = Some(error);
                    }
                }
                cx.notify();
            });
        });
        self.tasks.push(task);
    }
}
