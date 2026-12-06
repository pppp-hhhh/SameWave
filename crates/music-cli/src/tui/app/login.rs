//! 三平台登录、账号操作与会话导入。

use super::*;
use crate::browser_cookie::BrowserCookieSource;
use music_core::LoginMethodKind;

impl App {
    pub(super) fn start_login(&mut self, flow: LoginFlow, tx: &UnboundedSender<AppEvent>) {
        if matches!(self.login, LoginState::Starting { .. }) {
            return;
        }
        self.abort_login();
        let seq = self.login_seq;
        self.login_flow = flow;
        self.login = LoginState::Starting {
            status: "正在申请二维码…".into(),
        };
        self.login_started_at = Some(std::time::Instant::now());
        self.error = None;
        self.log(format!("开始{}扫码登录", self.login_flow.title()));

        let tx = tx.clone();
        let handle = tokio::spawn(async move {
            let result = match flow {
                LoginFlow::Web => login_web(seq, &tx).await,
                LoginFlow::Kugou => login_kugou(seq, &tx).await,
                LoginFlow::KugouWechat => login_kugou_wechat(seq, &tx).await,
                LoginFlow::Qq => login_qq(seq, &tx).await,
                LoginFlow::QqWechat => login_qq_wechat(seq, &tx).await,
            };
            let _ = tx.send(AppEvent::LoginDone { seq, result });
        });
        self.login_task = Some(handle);
    }

    pub(super) fn open_login_picker(&mut self, tx: &UnboundedSender<AppEvent>) {
        self.refresh_login_status(tx);
        let flow = LoginFlow::for_platform(self.playlist_platform);
        self.login_flow = flow;
        self.login = LoginState::Picker {
            stage: LoginPickerStage::Platform {
                index: flow.index(),
            },
        };
        self.error = None;
        self.log("选择登录平台：1 网易云 / 2 酷狗 / 3 QQ");
    }

    pub(super) fn refresh_login_status(&mut self, tx: &UnboundedSender<AppEvent>) {
        if self.status_loading {
            return;
        }
        self.statuses.clear();
        self.status_errors.clear();
        self.status_loading = true;
        self.spawn_status(tx);
    }

    pub(super) fn move_login_picker(&mut self, delta: isize) {
        let len = match &self.login {
            LoginState::Picker {
                stage: LoginPickerStage::Platform { .. },
            } => LoginFlow::ALL.len(),
            LoginState::Picker {
                stage: LoginPickerStage::Method { platform, .. },
            } => self.login_row_count(*platform),
            _ => 0,
        };
        if len == 0 {
            return;
        }
        let len = len as isize;
        match &mut self.login {
            LoginState::Picker {
                stage: LoginPickerStage::Platform { index },
            }
            | LoginState::Picker {
                stage: LoginPickerStage::Method { index, .. },
            } => {
                *index = (*index as isize + delta).rem_euclid(len) as usize;
            }
            _ => {}
        }
    }

    pub(crate) fn login_methods_for(&self, platform: PlatformId) -> Vec<LoginMethod> {
        self.platforms
            .get(&platform)
            .map(|platform| platform.login_methods())
            .unwrap_or_default()
    }

    pub(crate) fn login_row_count(&self, platform: PlatformId) -> usize {
        self.login_methods_for(platform).len() + LOGIN_ACTION_ROWS
    }

    pub(super) fn login_picker_platform(&self) -> Option<PlatformId> {
        match &self.login {
            LoginState::Picker {
                stage: LoginPickerStage::Platform { index },
            } => Some(LoginFlow::choice_at(*index).platform()),
            LoginState::Picker {
                stage: LoginPickerStage::Method { platform, .. },
            } => Some(*platform),
            _ => None,
        }
    }

    pub(super) fn open_login_methods(&mut self) {
        let Some(platform) = self.login_picker_platform() else {
            return;
        };
        let methods = self.login_methods_for(platform);
        let index = methods
            .iter()
            .position(|method| method.is_available())
            .unwrap_or(0);
        self.log(format!(
            "{} 登录方式：{}",
            platform.display_name(),
            methods
                .iter()
                .filter(|method| method.is_available())
                .map(|method| method.id)
                .collect::<Vec<_>>()
                .join(", ")
        ));
        self.login = LoginState::Picker {
            stage: LoginPickerStage::Method {
                platform,
                index,
                notice: None,
            },
        };
    }

    pub(super) fn back_to_login_platforms(&mut self) {
        let Some(platform) = self.login_picker_platform() else {
            return;
        };
        let flow = LoginFlow::for_platform(platform);
        self.login = LoginState::Picker {
            stage: LoginPickerStage::Platform {
                index: flow.index(),
            },
        };
    }

    pub(super) fn login_picker_selected_method(&self) -> Option<(PlatformId, LoginMethod)> {
        let LoginState::Picker {
            stage: LoginPickerStage::Method {
                platform, index, ..
            },
        } = &self.login
        else {
            return None;
        };
        self.login_methods_for(*platform)
            .get(*index)
            .copied()
            .map(|method| (*platform, method))
    }

    pub(super) fn login_picker_selected_action(&self) -> Option<(PlatformId, AccountAction)> {
        let LoginState::Picker {
            stage: LoginPickerStage::Method {
                platform, index, ..
            },
        } = &self.login
        else {
            return None;
        };
        let method_count = self.login_methods_for(*platform).len();
        let offset = index.checked_sub(method_count)?;
        AccountAction::ALL
            .get(offset)
            .copied()
            .map(|action| (*platform, action))
    }

    pub(super) fn confirm_login_method(&mut self, tx: &UnboundedSender<AppEvent>) {
        if let Some((platform, action)) = self.login_picker_selected_action() {
            self.start_account_action(platform, action, tx);
            return;
        }
        let Some((platform, method)) = self.login_picker_selected_method() else {
            return;
        };
        if !method.is_available() {
            self.set_login_picker_notice(format!(
                "`{}`（{}）尚未接入：{}",
                method.id,
                method.status.label(),
                method.note
            ));
            self.log(format!(
                "{} 登录方式 {} 尚未接入",
                platform.display_name(),
                method.id
            ));
            return;
        }
        if method.is_available() && self.open_login_form(platform, method) {
            return;
        }
        let Some(flow) = login_flow_for_method(platform, method.id) else {
            self.set_login_picker_notice(format!("`{}` 已声明可用，但执行器尚未注册", method.id));
            return;
        };
        self.start_login(flow, tx);
    }

    pub(super) fn open_login_form(&mut self, platform: PlatformId, method: LoginMethod) -> bool {
        if method.kind == LoginMethodKind::ImportedCookie && platform != PlatformId::Kugou {
            self.open_browser_picker(platform, method);
            return true;
        }
        let Some(form) = LoginForm::for_method(platform, method) else {
            return false;
        };
        self.abort_login();
        self.login_flow = LoginFlow::for_platform(platform);
        self.log(format!("打开{}：{}", platform.display_name(), method.label));
        self.login = LoginState::Form { form };
        self.error = None;
        true
    }

    pub(super) fn open_browser_picker(&mut self, platform: PlatformId, method: LoginMethod) {
        let sources = crate::browser_cookie::detect_sources();
        self.abort_login();
        self.login_flow = LoginFlow::for_platform(platform);
        self.error = None;
        self.log(format!(
            "{}：识别到 {} 个浏览器 Cookie 来源",
            platform.display_name(),
            sources.len()
        ));
        self.login = LoginState::BrowserPicker {
            platform,
            method_id: method.id,
            sources,
            index: 0,
            notice: None,
        };
    }

    pub(super) fn move_browser_picker(&mut self, delta: isize) {
        let LoginState::BrowserPicker { sources, index, .. } = &mut self.login else {
            return;
        };
        if sources.is_empty() {
            return;
        }
        let len = sources.len() as isize;
        *index = (*index as isize + delta).rem_euclid(len) as usize;
    }

    pub(super) fn refresh_browser_picker(&mut self) {
        let LoginState::BrowserPicker {
            sources,
            index,
            notice,
            ..
        } = &mut self.login
        else {
            return;
        };
        *sources = crate::browser_cookie::detect_sources();
        *index = (*index).min(sources.len().saturating_sub(1));
        *notice = sources
            .is_empty()
            .then(|| "未发现可读取的浏览器 Cookie；请先登录对应网站后重试".to_string());
    }

    pub(super) fn back_from_browser_picker(&mut self) {
        let LoginState::BrowserPicker {
            platform,
            method_id,
            ..
        } = &self.login
        else {
            return;
        };
        let index = self
            .login_methods_for(*platform)
            .iter()
            .position(|method| method.id == *method_id)
            .unwrap_or(0);
        self.login = LoginState::Picker {
            stage: LoginPickerStage::Method {
                platform: *platform,
                index,
                notice: None,
            },
        };
    }

    pub(super) fn selected_browser_source(&self) -> Option<(PlatformId, BrowserCookieSource)> {
        let LoginState::BrowserPicker {
            platform,
            sources,
            index,
            ..
        } = &self.login
        else {
            return None;
        };
        sources
            .get(*index)
            .cloned()
            .map(|source| (*platform, source))
    }

    pub(super) fn confirm_browser_picker(&mut self, tx: &UnboundedSender<AppEvent>) {
        let Some((platform, source)) = self.selected_browser_source() else {
            if let LoginState::BrowserPicker { notice, .. } = &mut self.login {
                *notice = Some("未发现可读取的浏览器 Cookie；请先登录对应网站后按 r 重试".into());
            }
            return;
        };
        self.start_credentials_login(LoginRequest::ImportBrowser { platform, source }, tx);
    }

    pub(super) fn handle_login_form_key(&mut self, key: KeyEvent, tx: &UnboundedSender<AppEvent>) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('s')) {
            let LoginState::Form { form } = &self.login else {
                return;
            };
            if form.method_id != music_adapter::netease::auth::LOGIN_METHOD_MOBILE_CAPTCHA
                && form.method_id != music_adapter::kugou::auth::LOGIN_METHOD_MOBILE_CAPTCHA
            {
                return;
            }
            let form = form.clone();
            if let Err(error) = form.phone() {
                self.set_login_form_status(error);
                return;
            }
            self.set_login_form_status("正在发送验证码…".into());
            self.start_captcha_send(form, tx);
            return;
        }

        let LoginState::Form { form } = &mut self.login else {
            return;
        };
        match key.code {
            KeyCode::Esc => {
                self.back_from_login_form();
            }
            KeyCode::Tab | KeyCode::Down => {
                form.focus = (form.focus + 1) % form.fields.len();
                form.status = None;
            }
            KeyCode::BackTab | KeyCode::Up => {
                form.focus = (form.focus + form.fields.len() - 1) % form.fields.len();
                form.status = None;
            }
            KeyCode::Backspace => {
                form.fields[form.focus].value.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                form.fields[form.focus].value.clear();
            }
            KeyCode::Char(ch) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                form.fields[form.focus].value.push(ch);
            }
            KeyCode::Enter => {
                let form = form.clone();
                match form.clone().into_request() {
                    Ok(request) => self.start_credentials_login(request, tx),
                    Err(error) => {
                        if let LoginState::Form { form: current } = &mut self.login {
                            current.status = Some(error);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn back_from_login_form(&mut self) {
        let LoginState::Form { form } = &self.login else {
            return;
        };
        let platform = form.platform;
        let method_id = form.method_id;
        let index = self
            .login_methods_for(platform)
            .iter()
            .position(|method| method.id == method_id)
            .unwrap_or(0);
        self.login = LoginState::Picker {
            stage: LoginPickerStage::Method {
                platform,
                index,
                notice: None,
            },
        };
    }

    pub(super) fn set_login_form_status(&mut self, status: String) {
        if let LoginState::Form { form } = &mut self.login {
            form.status = Some(status);
        }
    }

    pub(super) fn start_captcha_send(&mut self, form: LoginForm, tx: &UnboundedSender<AppEvent>) {
        let seq = self.login_seq;
        let (phone, country_code) = if form.platform == PlatformId::Kugou {
            let phone = form.value(LoginFieldKind::Phone).trim().to_string();
            if phone.is_empty() || !phone.chars().all(|ch| ch.is_ascii_digit()) {
                self.set_login_form_status("手机号只能包含数字".into());
                return;
            }
            (phone, "86".to_string())
        } else {
            let Ok((phone, country_code)) = form.phone() else {
                self.set_login_form_status("手机号或国家码格式不正确".into());
                return;
            };
            (phone.to_string(), country_code.to_string())
        };
        let platform = form.platform;
        let tx = tx.clone();
        tokio::spawn(async move {
            let result = async {
                if platform == PlatformId::Kugou {
                    let login = music_adapter::kugou::live::KugouQrLogin::from_env()
                        .map_err(|error| format!("酷狗登录初始化失败: {error}"))?;
                    login
                        .send_mobile_code(&phone)
                        .await
                        .map_err(|error| error.to_string())
                } else {
                    let platform = music_adapter::netease::web::NeteaseWebPlatform::from_env()
                        .map_err(|error| format!("网易云网页版初始化失败: {error}"))?;
                    platform
                        .send_login_captcha(&phone, &country_code)
                        .await
                        .map_err(|error| error.to_string())
                }
            }
            .await;
            let _ = tx.send(AppEvent::LoginCaptchaDone { seq, result });
        });
    }

    pub(super) fn on_login_captcha_done(&mut self, seq: u64, result: Result<(), String>) {
        if seq != self.login_seq {
            return;
        }
        let message = match &result {
            Ok(()) => "验证码已发送，请填写短信验证码".to_string(),
            Err(error) => format!("验证码发送失败: {error}"),
        };
        if let LoginState::Form { form } = &mut self.login {
            if result.is_ok() {
                form.sms_sent = true;
            }
            form.status = Some(message.clone());
        }
        self.log(message);
    }

    pub(super) fn start_credentials_login(
        &mut self,
        request: LoginRequest,
        tx: &UnboundedSender<AppEvent>,
    ) {
        self.abort_login();
        let seq = self.login_seq;
        let flow = match &request {
            LoginRequest::KugouCellphoneCaptcha { .. } => LoginFlow::Kugou,
            LoginRequest::ImportSession { platform, .. }
            | LoginRequest::ImportBrowser { platform, .. } => LoginFlow::for_platform(*platform),
            _ => LoginFlow::Web,
        };
        self.login_flow = flow;
        self.login = LoginState::Starting {
            status: "正在登录…".into(),
        };
        self.login_started_at = Some(Instant::now());
        self.error = None;
        self.log(format!("开始{}登录", flow.title()));

        let tx = tx.clone();
        let handle = tokio::spawn(async move {
            let result = async {
                match request {
                    LoginRequest::ImportSession { platform, path } => {
                        let payload = std::fs::read_to_string(&path).map_err(|error| {
                            LoginFailure::failed(format!("读取会话文件失败: {error}"))
                        })?;
                        let payload = payload.trim();
                        if payload.is_empty() {
                            return Err(LoginFailure::failed("会话文件内容为空"));
                        }
                        crate::session::import_session(platform, payload)
                            .await
                            .map(|_| ())
                            .map_err(|error| LoginFailure::failed(error.to_string()))
                    }
                    LoginRequest::ImportBrowser { platform, source } => {
                        let payload = crate::browser_cookie::read_cookie_header(platform, &source)
                            .await
                            .map_err(|error| LoginFailure::failed(error.to_string()))?;
                        crate::session::import_session(platform, &payload)
                            .await
                            .map(|_| ())
                            .map_err(|error| LoginFailure::failed(error.to_string()))
                    }
                    LoginRequest::KugouCellphoneCaptcha { phone, captcha } => {
                        let login = music_adapter::kugou::live::KugouQrLogin::from_env().map_err(
                            |error| LoginFailure::failed(format!("酷狗登录初始化失败: {error}")),
                        )?;
                        login
                            .login_with_mobile_code(&phone, &captcha)
                            .await
                            .map(|_| ())
                            .map_err(classify_login_error)
                    }
                    LoginRequest::CellphonePassword {
                        phone,
                        country_code,
                        password,
                    } => {
                        let platform = music_adapter::netease::web::NeteaseWebPlatform::from_env()
                            .map_err(|error| {
                                LoginFailure::failed(format!("初始化失败: {error}"))
                            })?;
                        platform
                            .login_with_cellphone_password(&phone, &country_code, &password)
                            .await
                            .map(|_| ())
                            .map_err(classify_login_error)
                    }
                    LoginRequest::CellphoneCaptcha {
                        phone,
                        country_code,
                        captcha,
                    } => {
                        let platform = music_adapter::netease::web::NeteaseWebPlatform::from_env()
                            .map_err(|error| {
                                LoginFailure::failed(format!("初始化失败: {error}"))
                            })?;
                        platform
                            .login_with_cellphone_captcha(&phone, &country_code, &captcha)
                            .await
                            .map(|_| ())
                            .map_err(classify_login_error)
                    }
                    LoginRequest::EmailPassword { email, password } => {
                        let platform = music_adapter::netease::web::NeteaseWebPlatform::from_env()
                            .map_err(|error| {
                                LoginFailure::failed(format!("初始化失败: {error}"))
                            })?;
                        platform
                            .login_with_email_password(&email, &password)
                            .await
                            .map(|_| ())
                            .map_err(classify_login_error)
                    }
                }
            }
            .await;
            let _ = tx.send(AppEvent::LoginDone { seq, result });
        });
        self.login_task = Some(handle);
    }

    pub(super) fn start_account_action(
        &mut self,
        platform: PlatformId,
        action: AccountAction,
        tx: &UnboundedSender<AppEvent>,
    ) {
        self.abort_login();
        let seq = self.login_seq;
        self.login = LoginState::AccountAction {
            platform,
            action,
            status: format!("正在{}…", action.label()),
        };
        self.login_started_at = Some(Instant::now());
        self.error = None;
        self.log(format!("{}：{}", platform.display_name(), action.label()));

        let tx = tx.clone();
        let handle = tokio::spawn(async move {
            let result = match action {
                AccountAction::Logout => crate::session::clear_session(platform)
                    .map(|report| {
                        if report.removed {
                            format!("已删除{}本地登录会话", platform.display_name())
                        } else {
                            format!("没有找到{}本地登录会话", platform.display_name())
                        }
                    })
                    .map_err(|error| error.to_string()),
            };
            let _ = tx.send(AppEvent::SessionActionDone { seq, result });
        });
        self.login_task = Some(handle);
    }

    pub(super) fn on_session_action_done(
        &mut self,
        seq: u64,
        result: Result<String, String>,
        tx: &UnboundedSender<AppEvent>,
    ) {
        if seq != self.login_seq {
            return;
        }
        self.login_started_at = None;
        self.login_task = None;
        match result {
            Ok(message) => {
                self.log(message.clone());
                self.login = LoginState::Success(message);
                self.rebuild_platforms(tx);
            }
            Err(message) => {
                self.log(format!("账号操作失败: {message}"));
                self.login = LoginState::Failed(message);
            }
        }
    }

    pub(super) fn set_login_picker_notice(&mut self, notice: String) {
        if let LoginState::Picker {
            stage: LoginPickerStage::Method {
                notice: current, ..
            },
        } = &mut self.login
        {
            *current = Some(notice);
        }
    }

    pub(super) fn on_login_qr(&mut self, seq: u64, url: String) {
        if seq != self.login_seq {
            return;
        }
        self.login_started_at = None;
        match qr::terminal_lines(&url) {
            Some(qr) => {
                self.login = LoginState::Waiting {
                    qr,
                    url,
                    status: "等待扫码".into(),
                }
            }
            None => {
                self.log(format!("登录链接: {url}"));
                self.abort_login();
                self.login = LoginState::Failed("二维码生成失败，请使用日志中的登录链接".into());
            }
        }
    }

    pub(super) fn on_login_status(&mut self, seq: u64, message: String) {
        if seq != self.login_seq {
            return;
        }
        match &mut self.login {
            LoginState::Starting { status } => {
                *status = message;
            }
            LoginState::Waiting { status, .. } | LoginState::WaitingImage { status, .. } => {
                *status = message;
            }
            _ => {}
        }
    }

    pub(super) fn on_login_image(&mut self, seq: u64, path: String) {
        if seq != self.login_seq {
            return;
        }
        self.login_started_at = None;
        self.log(format!("QQ 二维码图片: {path}"));
        self.login = LoginState::WaitingImage {
            path,
            status: "等待扫码".into(),
        };
    }

    pub(super) fn on_login_done(
        &mut self,
        seq: u64,
        result: Result<(), LoginFailure>,
        tx: &UnboundedSender<AppEvent>,
    ) {
        if seq != self.login_seq {
            return;
        }
        self.login_started_at = None;
        self.login_task = None;
        let flow = self.login_flow;
        match result {
            Ok(()) => {
                let message = match flow {
                    LoginFlow::Kugou | LoginFlow::KugouWechat => {
                        self.kugou_live = true;
                        "酷狗登录成功，已刷新平台会话"
                    }
                    LoginFlow::Web => "网易云登录成功，已刷新平台会话",
                    LoginFlow::Qq | LoginFlow::QqWechat => "QQ 登录成功，已刷新平台会话",
                };
                self.login = LoginState::Success(message.into());
                self.rebuild_platforms(tx);
            }
            Err(failure) => {
                self.log(format!("登录失败: {}", failure.message));
                self.login = if failure.expired {
                    LoginState::Expired(failure.message)
                } else {
                    LoginState::Failed(failure.message)
                };
            }
        }
    }

    pub(super) fn abort_login(&mut self) {
        if let Some(task) = self.login_task.take() {
            task.abort();
        }
        self.login_started_at = None;
        self.login_seq = self.login_seq.wrapping_add(1);
    }

    pub(super) fn cancel_login(&mut self) {
        let was_running = matches!(
            self.login,
            LoginState::Starting { .. }
                | LoginState::AccountAction { .. }
                | LoginState::Waiting { .. }
                | LoginState::WaitingImage { .. }
        );
        self.abort_login();
        self.login = LoginState::Hidden;
        self.log(if was_running {
            "已取消登录"
        } else {
            "已关闭登录窗口"
        });
    }

    pub(super) fn rebuild_platforms(&mut self, tx: &UnboundedSender<AppEvent>) {
        match crate::app::platforms_for(self.kugou_live) {
            Ok(platforms) => {
                self.platforms = Arc::new(platforms);
                self.statuses.clear();
                self.status_errors.clear();
                self.status_loading = true;
                self.spawn_status(tx);
                self.log("平台会话已刷新");
            }
            Err(error) => self.log(format!("刷新平台会话失败: {error}")),
        }
    }

    pub(super) fn handle_login_key(&mut self, key: KeyEvent, tx: &UnboundedSender<AppEvent>) {
        if matches!(self.login, LoginState::BrowserPicker { .. }) {
            match key.code {
                KeyCode::Esc => self.back_from_browser_picker(),
                KeyCode::Up | KeyCode::Char('k') => self.move_browser_picker(-1),
                KeyCode::Down | KeyCode::Char('j') => self.move_browser_picker(1),
                KeyCode::Enter => self.confirm_browser_picker(tx),
                KeyCode::Char('r') => self.refresh_browser_picker(),
                KeyCode::Char('q') => self.should_quit = true,
                _ => {}
            }
            return;
        }
        if matches!(self.login, LoginState::Form { .. }) {
            self.handle_login_form_key(key, tx);
            return;
        }
        if matches!(self.login, LoginState::AccountAction { .. }) {
            match key.code {
                KeyCode::Esc => self.cancel_login(),
                KeyCode::Char('q') => self.should_quit = true,
                _ => {}
            }
            return;
        }
        if let LoginState::Picker { stage } = &self.login {
            if matches!(stage, LoginPickerStage::Platform { .. }) {
                match key.code {
                    KeyCode::Esc => self.cancel_login(),
                    KeyCode::Char('r') => self.refresh_login_status(tx),
                    KeyCode::Up | KeyCode::Char('k') => self.move_login_picker(-1),
                    KeyCode::Down | KeyCode::Char('j') => self.move_login_picker(1),
                    KeyCode::Enter => self.open_login_methods(),
                    KeyCode::Char('1') => {
                        self.login = LoginState::Picker {
                            stage: LoginPickerStage::Platform { index: 0 },
                        };
                        self.open_login_methods();
                    }
                    KeyCode::Char('2') => {
                        self.login = LoginState::Picker {
                            stage: LoginPickerStage::Platform { index: 1 },
                        };
                        self.open_login_methods();
                    }
                    KeyCode::Char('3') => {
                        self.login = LoginState::Picker {
                            stage: LoginPickerStage::Platform { index: 2 },
                        };
                        self.open_login_methods();
                    }
                    KeyCode::Char('q') => self.should_quit = true,
                    _ => {}
                }
            } else {
                match key.code {
                    KeyCode::Esc => self.back_to_login_platforms(),
                    KeyCode::Char('r') => self.refresh_login_status(tx),
                    KeyCode::Up | KeyCode::Char('k') => self.move_login_picker(-1),
                    KeyCode::Down | KeyCode::Char('j') => self.move_login_picker(1),
                    KeyCode::Enter => self.confirm_login_method(tx),
                    KeyCode::Char('q') => self.should_quit = true,
                    _ => {}
                }
            }
            return;
        }
        match key.code {
            KeyCode::Esc => self.cancel_login(),
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('l') | KeyCode::Char('r')
                if !matches!(self.login, LoginState::Starting { .. }) =>
            {
                self.start_login(self.login_flow, tx);
            }
            _ => {}
        }
    }
}
