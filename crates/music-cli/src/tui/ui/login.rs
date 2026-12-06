//! 统一登录弹窗。

use super::*;

pub(super) fn draw_login(frame: &mut Frame, area: Rect, app: &App) {
    let picker_height = match &app.login {
        LoginState::Picker {
            stage: LoginPickerStage::Platform { .. },
        } => 10,
        LoginState::Picker {
            stage: LoginPickerStage::Method { platform, .. },
        } => (app.login_row_count(*platform) as u16).saturating_add(7),
        LoginState::Form { form } => (form.fields.len() as u16).saturating_add(9),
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
        LoginState::AccountAction {
            platform, action, ..
        } => format!(" 账号 · {} · {} ", platform.display_name(), action.label()),
        _ => format!(" {}扫码登录 · Esc 关闭 ", app.login_flow.title()),
    };
    let block = Block::default()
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
                )),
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
            lines.push(Line::from(Span::styled(
                "↑/↓ 或 j/k 选择平台 · Enter 查看登录方式 · 1/2/3 直达 · Esc 关闭",
                Style::default().fg(Color::DarkGray),
            )));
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
            let mut lines = vec![
                Line::from(""),
                Line::from(Span::styled(
                    format!("{} 的可用登录方式", platform.display_name()),
                    Style::default()
                        .fg(Color::Black)
                        .add_modifier(Modifier::BOLD),
                )),
            ];
            if methods.is_empty() {
                lines.push(Line::from(Span::styled(
                    "该平台尚未声明登录方式",
                    Style::default().fg(Color::Black),
                )));
            }
            for (position, method) in methods.iter().enumerate() {
                let selected = position == *index;
                let marker = if selected { "▶ " } else { "  " };
                let status = match method.status {
                    LoginMethodStatus::Available => "可用",
                    LoginMethodStatus::Planned => "规划中",
                    LoginMethodStatus::Unavailable => "不可用",
                };
                let kind = match method.kind {
                    LoginMethodKind::QrCodePage | LoginMethodKind::QrCodeImage => "二维码",
                    LoginMethodKind::ImportedCookie => "导入",
                    LoginMethodKind::MobilePassword => "手机密码",
                    LoginMethodKind::MobileCaptcha => "手机验证码",
                    LoginMethodKind::EmailPassword => "邮箱密码",
                    LoginMethodKind::ExternalOAuth => "第三方授权",
                };
                let style = if selected {
                    Style::default()
                        .fg(Color::Black)
                        .add_modifier(Modifier::BOLD)
                } else if method.is_available() {
                    Style::default().fg(Color::Black)
                } else {
                    Style::default().fg(Color::DarkGray)
                };
                lines.push(Line::from(Span::styled(
                    format!(
                        "{marker}{}. {} · {kind} · {status}",
                        position + 1,
                        method.label
                    ),
                    style,
                )));
            }
            let actions_start = methods.len();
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
                        "{marker}{}. {} · {}",
                        actions_start + offset + 1,
                        action.label(),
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
            lines.push(Line::from(Span::styled(
                "↑/↓ 或 j/k 选择方式 · Enter 使用 · Esc 返回平台 · q 退出",
                Style::default().fg(Color::DarkGray),
            )));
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
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: false }),
        modal,
    );
}
