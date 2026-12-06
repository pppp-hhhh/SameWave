//! TUI 与平台/网络/持久化之间的异步边界。

use super::*;

pub(super) fn default_mv_quality_index(detail: &MvDetail) -> usize {
    detail
        .qualities
        .iter()
        .position(|quality| quality.br == 1080)
        .or_else(|| {
            detail
                .qualities
                .iter()
                .enumerate()
                .max_by_key(|(_, quality)| quality.br)
                .map(|(index, _)| index)
        })
        .unwrap_or(0)
}

pub(super) fn format_bytes(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / MB)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub(super) fn platform_open_media(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(target_os = "linux")]
    let mut command = Command::new("xdg-open");
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", ""]);
        command
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    return Err("当前系统没有已知的外部媒体打开命令".into());

    command
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("无法调起系统播放器: {error}"))
}

pub(super) fn playlist_view_label(view: PlaylistBrowser) -> &'static str {
    match view {
        PlaylistBrowser::Search => "歌单搜索",
        PlaylistBrowser::Mine => "我的歌单",
        PlaylistBrowser::Square => "歌单广场",
        PlaylistBrowser::Toplist => "官方榜单",
        PlaylistBrowser::Detail => "歌单详情",
        PlaylistBrowser::Hidden => "歌单",
    }
}

pub(super) fn track_view_label(view: TrackBrowser) -> &'static str {
    match view {
        TrackBrowser::Daily => "每日推荐",
        TrackBrowser::Liked => "我喜欢的音乐",
        TrackBrowser::Hidden => "账号曲目",
    }
}

pub(super) async fn run_playlist_action(
    platform: &dyn Platform,
    action: PlaylistAction,
) -> Result<(), PlatformError> {
    match action {
        PlaylistAction::Create { name, private } => {
            platform.create_playlist(&name, private).await.map(|_| ())
        }
        PlaylistAction::Rename { id, name } => platform.rename_playlist(&id, &name).await,
        PlaylistAction::Desc { id, text } => platform.set_playlist_desc(&id, &text).await,
        PlaylistAction::Tags { id, tags } => platform.set_playlist_tags(&id, &tags).await,
        PlaylistAction::Add { id, track_ids } => {
            platform.add_playlist_tracks(&id, &track_ids).await
        }
        PlaylistAction::Subscribe { id, subscribed } => {
            platform.set_playlist_subscribed(&id, subscribed).await
        }
        PlaylistAction::RemoveTrack { id, track_id } => {
            platform.del_playlist_tracks(&id, &[track_id]).await
        }
        PlaylistAction::Delete { id } => platform.remove_playlist(&id).await,
    }
}

pub(super) fn split_playlist_tags(value: &str) -> Vec<String> {
    value
        .split(|character: char| character == ',' || character == '，' || character.is_whitespace())
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

pub(super) fn split_track_ids(value: &str) -> Vec<String> {
    value
        .split(|character: char| character == ',' || character == '，' || character.is_whitespace())
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

pub(super) fn search_counts(order: &[PlatformId], items: &[SearchItem]) -> String {
    order
        .iter()
        .filter_map(|id| {
            let count = items.iter().filter(|item| item.source() == *id).count();
            (count > 0).then(|| format!("{} {count}", id.display_name()))
        })
        .collect::<Vec<_>>()
        .join("  ")
}

pub(super) fn store_repeat(repeat: RepeatMode) -> StoredRepeatMode {
    match repeat {
        RepeatMode::Off => StoredRepeatMode::Off,
        RepeatMode::All => StoredRepeatMode::All,
        RepeatMode::One => StoredRepeatMode::One,
    }
}

pub(super) fn restore_repeat(repeat: StoredRepeatMode) -> RepeatMode {
    match repeat {
        StoredRepeatMode::Off => RepeatMode::Off,
        StoredRepeatMode::All => RepeatMode::All,
        StoredRepeatMode::One => RepeatMode::One,
    }
}

pub(super) async fn resolve_playback(
    platforms: Arc<Platforms>,
    target: Track,
    candidates: Vec<Track>,
    quality: Quality,
) -> Result<ResolvedPlayback> {
    let target_availability = probe(&platforms, &target).await;
    let mut chosen: Option<(
        Track,
        Availability,
        Option<PlatformId>,
        Option<matcher::MatchScore>,
    )> = None;
    let mut preview_fallback: Option<(
        Track,
        Availability,
        Option<PlatformId>,
        Option<matcher::MatchScore>,
    )> = None;

    if target_availability.is_playable() {
        chosen = Some((target.clone(), target_availability.clone(), None, None));
    } else if matches!(target_availability, Availability::Preview { .. }) {
        preview_fallback = Some((target.clone(), target_availability.clone(), None, None));
    }

    if chosen.is_none() {
        let mut scored: Vec<(Track, matcher::MatchScore)> = candidates
            .iter()
            .filter(|candidate| candidate.key() != target.key())
            .filter_map(|candidate| {
                matcher::compare(&target, candidate).map(|score| (candidate.clone(), score))
            })
            .filter(|(_, score)| score.is_accept())
            .collect();
        scored.sort_by(|left, right| {
            right
                .1
                .cmp(&left.1)
                .then_with(|| left.0.key().cmp(&right.0.key()))
        });

        for (candidate, score) in scored {
            let availability = probe(&platforms, &candidate).await;
            if availability.is_playable() {
                chosen = Some((candidate, availability, Some(target.source), Some(score)));
                break;
            }
            if matches!(availability, Availability::Preview { .. }) && preview_fallback.is_none() {
                preview_fallback =
                    Some((candidate, availability, Some(target.source), Some(score)));
            }
        }
    }

    let (track, availability, switched_from, score) = chosen
        .or(preview_fallback)
        .ok_or_else(|| anyhow!("没有平台能播放「{}」", target.title))?;

    let platform = platforms
        .get(&track.source)
        .ok_or_else(|| anyhow!("{} 适配器缺失", track.source.display_name()))?;
    let url = platform
        .play_url(&track, quality)
        .await
        .map_err(|error| anyhow!("{} 取流失败: {error}", track.source.display_name()))?;

    let mut notes = Vec::new();
    if let (Some(from), Some(score)) = (switched_from, score) {
        notes.push(matcher::describe_switch(from, track.source, score));
    }
    if matches!(availability, Availability::Preview { .. }) {
        notes.push(availability.describe());
    }
    let note = if notes.is_empty() {
        None
    } else {
        Some(notes.join("；"))
    };

    Ok(ResolvedPlayback {
        lyrics_fallback: if switched_from.is_some() {
            Some(target.clone())
        } else {
            None
        },
        track,
        url,
        availability,
        switched_from,
        note,
    })
}

pub(super) async fn fetch_lyric(platforms: &Platforms, track: &Track) -> LyricResult {
    match platforms.get(&track.source) {
        Some(platform) => match platform.lyric(track).await {
            Ok(lyric) if lyric.is_empty() => LyricResult::Empty,
            Ok(lyric) => LyricResult::Ready(lyric),
            Err(PlatformError::NotImplemented { .. }) => LyricResult::Unsupported,
            Err(error) => LyricResult::Failed(error.to_string()),
        },
        None => LyricResult::Failed("平台适配器缺失".into()),
    }
}

pub(super) async fn probe(platforms: &Platforms, track: &Track) -> Availability {
    match platforms.get(&track.source) {
        Some(platform) => {
            platform
                .probe(track)
                .await
                .unwrap_or_else(|error| Availability::Unavailable {
                    reason: error.to_string(),
                })
        }
        None => Availability::Unavailable {
            reason: "适配器缺失".into(),
        },
    }
}

pub(super) async fn login_web(
    seq: u64,
    tx: &UnboundedSender<AppEvent>,
) -> Result<(), LoginFailure> {
    let platform = music_adapter::netease::web::NeteaseWebPlatform::from_env()
        .map_err(|error| LoginFailure::failed(format!("网易云网页版初始化失败: {error}")))?;
    let tx_qr = tx.clone();
    let tx_status = tx.clone();
    platform
        .login_with_qr(
            |url| {
                let _ = tx_qr.send(AppEvent::LoginQr {
                    seq,
                    url: url.to_string(),
                });
            },
            |status| {
                let _ = tx_status.send(AppEvent::LoginStatus {
                    seq,
                    status: status.to_string(),
                });
            },
        )
        .await
        .map_err(classify_login_error)
}

pub(super) async fn login_kugou(
    seq: u64,
    tx: &UnboundedSender<AppEvent>,
) -> Result<(), LoginFailure> {
    let platform = music_adapter::kugou::live::KugouQrLogin::from_env().map_err(|error| {
        let message = format!("酷狗登录初始化失败: {error}");
        if message.contains("KUGOU_LOGIN_SIGN_SALT") {
            LoginFailure::failed(format!("{message}；请先在终端运行一次 music login kugou"))
        } else {
            LoginFailure::failed(message)
        }
    })?;
    let tx_qr = tx.clone();
    let tx_status = tx.clone();
    platform
        .login_with_qr(
            |url| {
                let _ = tx_qr.send(AppEvent::LoginQr {
                    seq,
                    url: url.to_string(),
                });
            },
            |status| {
                let _ = tx_status.send(AppEvent::LoginStatus {
                    seq,
                    status: status.to_string(),
                });
            },
        )
        .await
        .map_err(classify_login_error)
}

pub(super) async fn login_kugou_wechat(
    seq: u64,
    tx: &UnboundedSender<AppEvent>,
) -> Result<(), LoginFailure> {
    use music_adapter::kugou::live::{KugouQrLogin, WechatPoll};
    use std::time::{Duration, Instant};

    let platform = KugouQrLogin::from_env().map_err(|error| {
        let message = format!("酷狗微信登录初始化失败: {error}");
        if message.contains("KUGOU_LOGIN_SIGN_SALT") {
            LoginFailure::failed(format!("{message}；请先在终端运行一次 music login kugou"))
        } else {
            LoginFailure::failed(message)
        }
    })?;
    let session = platform
        .wechat_qr_session()
        .await
        .map_err(classify_login_error)?;
    let _ = tx.send(AppEvent::LoginQr {
        seq,
        url: session.qr_url.clone(),
    });
    let _ = tx.send(AppEvent::LoginStatus {
        seq,
        status: "等待微信扫码".into(),
    });

    let deadline = Instant::now() + Duration::from_secs(300);
    let mut scanned = false;
    loop {
        if Instant::now() >= deadline {
            return Err(LoginFailure::expired());
        }
        match platform
            .wechat_poll(&session.uuid)
            .await
            .map_err(classify_login_error)?
        {
            WechatPoll::Waiting => {}
            WechatPoll::Scanned => {
                if !scanned {
                    let _ = tx.send(AppEvent::LoginStatus {
                        seq,
                        status: "已扫码，请在微信中确认".into(),
                    });
                    scanned = true;
                }
            }
            WechatPoll::Confirmed(code) => {
                platform
                    .login_with_wechat_code(&code)
                    .await
                    .map_err(classify_login_error)?;
                return Ok(());
            }
            WechatPoll::Expired => return Err(LoginFailure::expired()),
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

pub(super) async fn login_qq(seq: u64, tx: &UnboundedSender<AppEvent>) -> Result<(), LoginFailure> {
    use music_adapter::qq::live::{
        LoginState as QqLoginState, QqLoginClient, LOGIN_TIMEOUT, POLL_INTERVAL, QR_REQUEST_TIMEOUT,
    };
    use std::time::Instant;

    struct QrFile(std::path::PathBuf);

    impl Drop for QrFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    let client = QqLoginClient::from_env()
        .map_err(|error| LoginFailure::failed(format!("QQ 登录初始化失败: {error}")))?;
    tracing::debug!("QQ 登录：开始请求二维码");
    let _ = tx.send(AppEvent::LoginStatus {
        seq,
        status: "正在连接 QQ 登录服务器…".into(),
    });
    let mut session = tokio::time::timeout(QR_REQUEST_TIMEOUT, client.start())
        .await
        .map_err(|_| LoginFailure::failed("获取 QQ 登录二维码超时，请检查网络后重试"))?
        .map_err(|error| LoginFailure::failed(format!("获取 QQ 登录二维码失败: {error}")))?;
    tracing::debug!("QQ 登录：二维码已获取，准备解析或写入临时文件");
    let _qr_file = match qr::content_from_image(&session.image_png) {
        Some(content) => {
            let _ = tx.send(AppEvent::LoginQr { seq, url: content });
            None
        }
        None => {
            let path = crate::app::write_login_qr(&session.image_png)
                .map_err(|error| LoginFailure::failed(format!("QQ 二维码写入失败: {error}")))?;
            tracing::debug!("QQ 登录：二维码已写入 {}", path.display());
            let qr = QrFile(path);
            let _ = tx.send(AppEvent::LoginImage {
                seq,
                path: qr.0.display().to_string(),
            });
            let open_path = qr.0.clone();
            let open_tx = tx.clone();
            tokio::task::spawn_blocking(move || {
                if !crate::app::open_file(&open_path) {
                    let _ = open_tx.send(AppEvent::LoginStatus {
                        seq,
                        status: "无法自动打开图片，请手动打开上面的文件".into(),
                    });
                }
            });
            Some(qr)
        }
    };

    let deadline = Instant::now() + LOGIN_TIMEOUT;
    loop {
        if Instant::now() >= deadline {
            return Err(LoginFailure::failed("QQ 登录超时，请重新获取二维码"));
        }
        let polled = tokio::time::timeout(Duration::from_secs(25), client.poll(&mut session))
            .await
            .map_err(|_| LoginFailure::failed("QQ 登录轮询超时，请重新获取二维码"))?;
        match polled {
            Ok(QqLoginState::Waiting) => {}
            Ok(QqLoginState::Scanned) => {
                let _ = tx.send(AppEvent::LoginStatus {
                    seq,
                    status: "已扫码，请在手机上确认登录".into(),
                });
            }
            Ok(QqLoginState::Expired) => return Err(LoginFailure::expired()),
            Ok(QqLoginState::Confirmed { auth, .. }) => {
                client
                    .save_session(&auth)
                    .map_err(|error| LoginFailure::failed(format!("保存 QQ 会话失败: {error}")))?;
                return Ok(());
            }
            Err(error) => return Err(classify_login_error(error)),
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

pub(super) async fn login_qq_wechat(
    seq: u64,
    tx: &UnboundedSender<AppEvent>,
) -> Result<(), LoginFailure> {
    use music_adapter::qq::live::{
        QqLoginClient, WechatLoginState, LOGIN_TIMEOUT, POLL_INTERVAL, QR_REQUEST_TIMEOUT,
    };
    use std::time::Instant;

    struct QrFile(std::path::PathBuf);

    impl Drop for QrFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    let client = QqLoginClient::from_env()
        .map_err(|error| LoginFailure::failed(format!("QQ 微信登录初始化失败: {error}")))?;
    let _ = tx.send(AppEvent::LoginStatus {
        seq,
        status: "正在申请微信二维码…".into(),
    });
    let session = tokio::time::timeout(QR_REQUEST_TIMEOUT, client.start_wechat())
        .await
        .map_err(|_| LoginFailure::failed("获取微信登录二维码超时，请检查网络后重试"))?
        .map_err(|error| LoginFailure::failed(format!("获取微信登录二维码失败: {error}")))?;

    let _qr_file = match qr::content_from_image(&session.image_bytes) {
        Some(content) => {
            let _ = tx.send(AppEvent::LoginQr { seq, url: content });
            None
        }
        None => {
            let path = crate::app::write_login_qr_with_ext(&session.image_bytes, "jpg")
                .map_err(|error| LoginFailure::failed(format!("微信二维码写入失败: {error}")))?;
            let qr = QrFile(path);
            let _ = tx.send(AppEvent::LoginImage {
                seq,
                path: qr.0.display().to_string(),
            });
            let open_path = qr.0.clone();
            let open_tx = tx.clone();
            tokio::task::spawn_blocking(move || {
                if !crate::app::open_file(&open_path) {
                    let _ = open_tx.send(AppEvent::LoginStatus {
                        seq,
                        status: "无法自动打开图片，请手动打开上面的文件".into(),
                    });
                }
            });
            Some(qr)
        }
    };

    let deadline = Instant::now() + LOGIN_TIMEOUT;
    let mut scanned = false;
    loop {
        if Instant::now() >= deadline {
            return Err(LoginFailure::expired());
        }
        let polled = tokio::time::timeout(Duration::from_secs(25), client.poll_wechat(&session))
            .await
            .map_err(|_| LoginFailure::failed("微信扫码轮询超时，请重新获取二维码"))?;
        match polled {
            Ok(WechatLoginState::Waiting) => {}
            Ok(WechatLoginState::Scanned) => {
                if !scanned {
                    let _ = tx.send(AppEvent::LoginStatus {
                        seq,
                        status: "已扫码，请在微信中确认".into(),
                    });
                    scanned = true;
                }
            }
            Ok(WechatLoginState::Confirmed { code }) => {
                let (auth, _) = client.exchange_wechat_code(&code).await.map_err(|error| {
                    LoginFailure::failed(format!("微信授权换取 QQ 音乐登录失败: {error}"))
                })?;
                client
                    .save_session(&auth)
                    .map_err(|error| LoginFailure::failed(format!("保存 QQ 会话失败: {error}")))?;
                return Ok(());
            }
            Ok(WechatLoginState::Expired) => return Err(LoginFailure::expired()),
            Ok(WechatLoginState::Refused) => return Err(LoginFailure::failed("微信授权已被取消")),
            Err(error) => return Err(classify_login_error(error)),
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

pub(super) fn classify_login_error(error: PlatformError) -> LoginFailure {
    match error {
        PlatformError::Unauthorized { .. } => LoginFailure::expired(),
        other => LoginFailure::failed(other.to_string()),
    }
}
