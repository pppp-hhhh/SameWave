//! 统一登录弹窗。

use super::*;

pub(super) fn draw_login(frame: &mut Frame, area: Rect, app: &App) {
    let picker_height = match &app.login {
        LoginState::Picker {
            stage: LoginPickerStage::Platform { .. },
        } => 10,
        LoginState::Picker {
            stage: LoginPickerStage::Method { platform, .. },
        } => (app.login_row_count(*platform) as u16).saturating_add(9),
        LoginState::Form { form } => (form.fields.len() as u16).saturating_add(9),
        LoginState::BrowserPicker { sources, .. } => (sources.len() as u16).saturating_add(10),
        _ => 0,
    };
    let (qr_len, qr_width, can_show_qr) = match &app.login {
        LoginState::Waiting { qr, .. } => {
            let len = qr.len() as u16;
            let width = qr
                .iter()
                .map(|line| line.chars().count())
                .max()
                .unwrap_or(0) as u16;
            (
                len,
                width,
                width + 2 <= area.width && len + 4 <= area.height,
            )
        }
        LoginState::WaitingImage { .. } => (0, 0, false),
        _ => (0, 0, false),
    };
    let full = can_show_qr && qr_len + 8 <= area.height;
    let width = if picker_height > 0 {
        area.width.min(76)
    } else if can_show_qr {
        (qr_width + 2).max(44).min(area.width)
    } else {
        area.width.min(60)
    };
    let height = if picker_height > 0 {
        picker_height.min(area.height)
    } else if can_show_qr {
        if full { qr_len + 8 } else { qr_len + 4 }.min(area.height)
    } else {
        10.min(area.height)
    };
    let modal = Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    };

    frame.render_widget(Clear, modal);
    let title = match &app.login {
        LoginState::Picker {
            stage: LoginPickerStage::Platform { .. },
        } => " 登录 · 选择平台 ".to_string(),
        LoginState::Picker {
            stage: LoginPickerStage::Method { platform, .. },
        } => format!(" 登录 · {} · 选择方式 ", platform.display_name()),
        LoginState::Form { form } => format!(" 登录 · {} ", form.title),
        LoginState::BrowserPicker { platform, .. } => {
            format!(" 登录 · {} · 选择浏览器 ", platform.display_name())
        }
        LoginState::AccountAction {
            platform, action, ..
        } => format!(" 账号 · {} · {} ", platform.display_name(), action.label()),
        _ => format!(" {}扫码登录 · Esc 关闭 ", app.login_flow.title()),
    };
    let is_picker = matches!(
        app.login,
        LoginState::Picker { .. } | LoginState::BrowserPicker { .. }
    );
    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT).bg(Color::White))
        .style(Style::default().bg(Color::White))
        .title(Span::styled(
            title,
            Style::default()
                .fg(Color::Black)
                .bg(Color::White)
                .add_modifier(Modifier::BOLD),
        ));
    if is_picker {
        block = block.padding(Padding::horizontal(2));
    }

    let lines = match &app.login {
        LoginState::Hidden => return,
        LoginState::Picker {
            stage: LoginPickerStage::Platform { index },
        } => {
            let mut lines = vec![
                Line::from(""),
                Line::from(Span::styled(
                    "选择要登录的平台",
                    Style::default()
                        .fg(Color::Black)
                        .add_modifier(Modifier::BOLD),
                ))
                .alignment(Alignment::Center),
            ];
            for (position, flow) in LoginFlow::ALL.iter().enumerate() {
                let selected = position == *index;
                let marker = if selected { "▶ " } else { "  " };
                let style = if selected {
                    Style::default()
                        .fg(Color::Black)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::Black)
                };
                lines.push(Line::from(Span::styled(
                    format!("{marker}{}. {}", position + 1, flow.title()),
                    style,
                )));
            }
            lines.push(Line::from(""));
            lines.push(login_account_line(
                app,
                LoginFlow::choice_at(*index).platform(),
            ));
            lines.push(
                Line::from(Span::styled(
                    "↑/↓ 或 j/k 选择平台 · r 重新检测 · Enter 查看登录方式 · 1/2/3 直达 · Esc 关闭",
                    Style::default().fg(Color::DarkGray),
                ))
                .alignment(Alignment::Center),
            );
            lines
        }
        LoginState::Picker {
            stage:
                LoginPickerStage::Method {
                    platform,
                    index,
                    notice,
                },
        } => {
            let methods = app.login_methods_for(*platform);
            let mut lines = vec![Line::from(""), login_account_line(app, *platform)];
            if methods.is_empty() {
                lines.push(Line::from(Span::styled(
                    "该平台尚未声明登录方式",
                    Style::default().fg(Color::Black),
                )));
            } else {
                let label_width = methods
                    .iter()
                    .map(|method| Span::raw(method.label).width())
                    .max()
                    .unwrap_or(0)
                    .max(Span::raw("登录方式").width());
                let kind_width = methods
                    .iter()
                    .map(|method| Span::raw(login_kind_short(method.kind)).width())
                    .max()
                    .unwrap_or(0)
                    .max(Span::raw("类型").width());
                lines.push(Line::from(Span::styled(
                    format!(
                        "     {}  {}  状态",
                        pad_cell("登录方式", label_width),
                        pad_cell("类型", kind_width)
                    ),
                    Style::default()
                        .fg(Color::DarkGray)
                        .add_modifier(Modifier::BOLD),
                )));
                for (position, method) in methods.iter().enumerate() {
                    let selected = position == *index;
                    let marker = if selected { "▶ " } else { "  " };
                    let style = if selected {
                        Style::default()
                            .fg(Color::Black)
                            .add_modifier(Modifier::BOLD)
                    } else if method.is_available() {
                        Style::default().fg(Color::Black)
                    } else {
                        Style::default().fg(Color::DarkGray)
                    };
                    let status_style = match method.status {
                        LoginMethodStatus::Available => Style::default().fg(Color::Green),
                        LoginMethodStatus::Planned => Style::default().fg(Color::DarkGray),
                        LoginMethodStatus::Unavailable => Style::default().fg(Color::Red),
                    };
                    lines.push(Line::from(vec![
                        Span::styled(
                            format!(
                                "{marker}{}. {}  {}  ",
                                position + 1,
                                pad_cell(method.label, label_width),
                                pad_cell(login_kind_short(method.kind), kind_width)
                            ),
                            style,
                        ),
                        Span::styled(method.status.label(), status_style),
                    ]));
                }
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "账号操作",
                Style::default()
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            )));
            let actions_start = methods.len();
            let action_label_width = AccountAction::ALL
                .iter()
                .map(|action| Span::raw(action.label()).width())
                .max()
                .unwrap_or(0);
            for (offset, action) in AccountAction::ALL.iter().enumerate() {
                let selected = actions_start + offset == *index;
                let marker = if selected { "▶ " } else { "  " };
                let style = if selected {
                    Style::default()
                        .fg(Color::Black)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::DarkGray)
                };
                lines.push(Line::from(Span::styled(
                    format!(
                        "{marker}{}  {}",
                        pad_cell(action.label(), action_label_width),
                        action.note()
                    ),
                    style,
                )));
            }
            if let Some(notice) = notice {
                lines.push(Line::from(Span::styled(
                    notice.clone(),
                    Style::default().fg(Color::Red),
                )));
            } else {
                lines.push(Line::from(""));
            }
            lines.push(
                Line::from(Span::styled(
                    "↑/↓ 或 j/k 选择方式 · Enter 使用 · r 重新检测 · Esc 返回平台 · q 退出",
                    Style::default().fg(Color::DarkGray),
                ))
                .alignment(Alignment::Center),
            );
            lines
        }
        LoginState::Form { form } => {
            let mut lines = vec![
                Line::from(""),
                Line::from(Span::styled(
                    form.title,
                    Style::default()
                        .fg(Color::Black)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(Span::styled(
                    "凭据只保存在当前进程内存中，不会写入日志或会话文件",
                    Style::default().fg(Color::DarkGray),
                )),
                Line::from(""),
            ];
            for (position, field) in form.fields.iter().enumerate() {
                let selected = position == form.focus;
                let marker = if selected { "▶ " } else { "  " };
                let value = if field.secret {
                    "●".repeat(field.value.chars().count())
                } else {
                    field.value.clone()
                };
                lines.push(Line::from(Span::styled(
                    format!("{marker}{}: {value}", field.label),
                    if selected {
                        Style::default()
                            .fg(Color::Black)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(Color::Black)
                    },
                )));
            }
            if let Some(status) = &form.status {
                lines.push(Line::from(""));
                lines.push(Line::from(Span::styled(
                    status.clone(),
                    Style::default().fg(Color::DarkGray),
                )));
            }
            lines.push(Line::from(""));
            let hint = if form
                .fields
                .iter()
                .any(|field| field.kind == LoginFieldKind::Path)
            {
                "输入会话文件路径 · Enter 导入 · Esc 取消"
            } else if form.method_id == music_adapter::netease::auth::LOGIN_METHOD_MOBILE_CAPTCHA
                || form.method_id == music_adapter::kugou::auth::LOGIN_METHOD_MOBILE_CAPTCHA
            {
                "Tab/↑↓ 切换字段 · Ctrl+S 发送验证码 · Enter 登录 · Esc 取消"
            } else {
                "Tab/↑↓ 切换字段 · Enter 登录 · Esc 取消"
            };
            lines.push(Line::from(Span::styled(
                hint,
                Style::default().fg(Color::DarkGray),
            )));
            lines
        }
        LoginState::BrowserPicker {
            platform,
            sources,
            index,
            notice,
            ..
        } => {
            let mut lines = vec![
                Line::from(""),
                Line::from(Span::styled(
                    format!("检测到本机浏览器 Cookie · {}", platform.display_name()),
                    Style::default()
                        .fg(Color::Black)
                        .add_modifier(Modifier::BOLD),
                ))
                .alignment(Alignment::Center),
                Line::from(Span::styled(
                    "只读取已登录站点的 Cookie；不会显示或写入日志",
                    Style::default().fg(Color::DarkGray),
                ))
                .alignment(Alignment::Center),
                Line::from(""),
            ];
            if sources.is_empty() {
                lines.push(Line::from(Span::styled(
                    "未发现可读取的浏览器 Cookie",
                    Style::default().fg(Color::Red),
                )));
                lines.push(Line::from(Span::styled(
                    "请先在 Chrome / Firefox / Safari 等浏览器登录该网站，再按 r 重新识别",
                    Style::default().fg(Color::DarkGray),
                )));
            } else {
                for (position, source) in sources.iter().enumerate() {
                    let selected = position == *index;
                    let marker = if selected { "▶ " } else { "  " };
                    lines.push(Line::from(Span::styled(
                        format!("{marker}{}. {}", position + 1, source.display_name()),
                        if selected {
                            Style::default()
                                .fg(Color::Black)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(Color::Black)
                        },
                    )));
                }
            }
            if let Some(notice) = notice {
                lines.push(Line::from(Span::styled(
                    notice.clone(),
                    Style::default().fg(Color::Red),
                )));
            } else {
                lines.push(Line::from(""));
            }
            lines.push(
                Line::from(Span::styled(
                    "↑/↓ 或 j/k 选择 · Enter 导入 · r 重新识别 · Esc 返回 · q 退出",
                    Style::default().fg(Color::DarkGray),
                ))
                .alignment(Alignment::Center),
            );
            lines
        }
        LoginState::AccountAction {
            platform,
            action,
            status,
        } => vec![
            Line::from(""),
            Line::from(Span::styled(
                format!("{} {status}", spinner(app.tick_count)),
                Style::default().fg(Color::Black),
            )),
            Line::from(Span::styled(
                format!("{} · {}", platform.display_name(), action.note()),
                Style::default().fg(Color::Black),
            )),
            Line::from(Span::styled(
                "Esc 取消；完成后自动刷新平台状态",
                Style::default().fg(Color::DarkGray),
            )),
        ],
        LoginState::Starting { status } => vec![
            Line::from(""),
            Line::from(Span::styled(
                format!("{} {status}", spinner(app.tick_count)),
                Style::default().fg(Color::Black),
            )),
            Line::from(Span::styled(
                app.login_flow.hint(),
                Style::default().fg(Color::Black),
            )),
            Line::from(Span::styled(
                "需要联网，最多等待 20 秒；Esc 取消",
                Style::default().fg(Color::DarkGray),
            )),
        ],
        LoginState::WaitingImage { path, status } => vec![
            Line::from(""),
            Line::from(Span::styled(
                "二维码已打开",
                Style::default()
                    .fg(Color::Black)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(status.clone(), login_status_style(status))),
            Line::from(Span::styled(
                path.clone(),
                Style::default().fg(Color::Black),
            )),
            Line::from(Span::styled(
                "若未自动打开，请手动打开上面的图片文件后扫码",
                Style::default().fg(Color::DarkGray),
            )),
            Line::from(Span::styled(
                format!("{} · r 重新获取 · Esc 取消", app.login_flow.hint()),
                Style::default().fg(Color::DarkGray),
            )),
        ],
        LoginState::Waiting { qr, url, status } if !can_show_qr => vec![
            Line::from(""),
            Line::from(Span::styled(
                "终端空间不足，无法完整显示二维码",
                Style::default()
                    .fg(Color::Black)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(status.clone(), login_status_style(status))),
            Line::from(Span::styled(url.clone(), Style::default().fg(Color::Black))),
            Line::from(Span::styled(
                app.login_flow.hint(),
                Style::default().fg(Color::DarkGray),
            )),
            Line::from(Span::styled(
                "放大终端即可显示二维码，或复制 URL 到浏览器打开",
                Style::default().fg(Color::DarkGray),
            )),
        ],
        LoginState::Waiting { qr, url, status } => {
            let mut lines = Vec::with_capacity(qr.len() + 6);
            lines.push(Line::from(""));
            for line in qr {
                lines.push(Line::from(Span::styled(
                    line.clone(),
                    Style::default().fg(Color::Black),
                )));
            }
            if !full {
                lines.push(Line::from(Span::styled(
                    format!("{status} · r 重新获取"),
                    login_status_style(status),
                )));
                return frame.render_widget(
                    Paragraph::new(Text::from(lines))
                        .block(block)
                        .style(Style::default().bg(Color::White))
                        .alignment(Alignment::Center)
                        .wrap(Wrap { trim: false }),
                    modal,
                );
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                status.clone(),
                login_status_style(status),
            )));
            lines.push(Line::from(Span::styled(
                url.clone(),
                Style::default().fg(Color::Black),
            )));
            lines.push(Line::from(Span::styled(
                format!("{} · r 重新获取 · Esc 取消", app.login_flow.hint()),
                Style::default().fg(Color::DarkGray),
            )));
            lines
        }
        LoginState::Success(message) => vec![
            Line::from(""),
            Line::from(Span::styled(
                "✓ 登录成功",
                Style::default()
                    .fg(Color::Black)
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                message.clone(),
                Style::default().fg(Color::Black),
            )),
            Line::from(Span::styled(
                "平台状态已刷新；Esc 关闭 · r 重新登录",
                Style::default().fg(Color::DarkGray),
            )),
        ],
        LoginState::Expired(error) => vec![
            Line::from(""),
            Line::from(Span::styled(
                "二维码已过期",
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                error.clone(),
                Style::default().fg(Color::Black),
            )),
            Line::from(Span::styled(
                "r 重新获取 · Esc 关闭",
                Style::default().fg(Color::DarkGray),
            )),
        ],
        LoginState::Failed(error) => vec![
            Line::from(""),
            Line::from(Span::styled(
                "登录失败",
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                error.clone(),
                Style::default().fg(Color::Black),
            )),
            Line::from(Span::styled(
                "r 重试 · Esc 关闭",
                Style::default().fg(Color::DarkGray),
            )),
        ],
    };

    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(block)
            .style(Style::default().bg(Color::White))
            .alignment(if is_picker {
                Alignment::Left
            } else {
                Alignment::Center
            })
            .wrap(Wrap { trim: false }),
        modal,
    );
}

fn login_kind_short(kind: music_core::LoginMethodKind) -> &'static str {
    match kind {
        music_core::LoginMethodKind::QrCodePage | music_core::LoginMethodKind::QrCodeImage => {
            "二维码"
        }
        music_core::LoginMethodKind::ImportedCookie => "Cookie 导入",
        music_core::LoginMethodKind::MobilePassword => "手机密码",
        music_core::LoginMethodKind::MobileCaptcha => "短信验证码",
        music_core::LoginMethodKind::EmailPassword => "邮箱密码",
        music_core::LoginMethodKind::ExternalOAuth => "第三方授权",
    }
}

fn pad_cell(text: &str, width: usize) -> String {
    let text_width = Span::raw(text).width();
    format!("{text}{}", " ".repeat(width.saturating_sub(text_width)))
}

fn login_account_line(app: &App, platform: PlatformId) -> Line<'static> {
    let label = Span::styled("当前账号：", Style::default().fg(Color::DarkGray));
    if app.status_loading {
        return Line::from(vec![
            label,
            Span::styled("正在检测登录态…", Style::default().fg(Color::DarkGray)),
        ]);
    }
    if let Some(status) = app.statuses.get(&platform) {
        let (text, color) = match status {
            PlatformStatus::LoggedIn { account, vip } => {
                let vip = if *vip { " · VIP" } else { "" };
                (format!("已登录 {account}{vip}"), Color::Green)
            }
            PlatformStatus::LoggedOut => ("未登录".into(), Color::Yellow),
            PlatformStatus::Expired => ("登录已过期".into(), Color::Red),
        };
        return Line::from(vec![label, Span::styled(text, Style::default().fg(color))]);
    }
    if app.status_errors.contains_key(&platform) {
        return Line::from(vec![
            label,
            Span::styled("登录态检测失败", Style::default().fg(Color::Red)),
        ]);
    }
    Line::from(vec![
        label,
        Span::styled("登录态未知", Style::default().fg(Color::DarkGray)),
    ])
}
