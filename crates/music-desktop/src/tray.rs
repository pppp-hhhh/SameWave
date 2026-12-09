//! macOS 菜单栏 / 系统托盘入口。
//!
//! 托盘菜单只发送命令，真正状态仍由主应用持有。这样托盘、全局快捷键和
//! 主窗口不会各自维护一份“当前歌曲”，避免状态分叉。

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{TrayIcon, TrayIconBuilder};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    MiniPlayer,
    PlayPause,
    Next,
    Previous,
    ToggleTheme,
    Quit,
}

pub struct SystemTray {
    _icon: Option<TrayIcon>,
    error: Option<String>,
}

impl SystemTray {
    pub fn new() -> Self {
        let menu = Menu::new();
        let show = MenuItem::with_id("samewave-show", "显示 SameWave", true, None);
        let mini = MenuItem::with_id("samewave-mini", "迷你播放器", true, None);
        let play = MenuItem::with_id("samewave-play", "播放 / 暂停", true, None);
        let previous = MenuItem::with_id("samewave-previous", "上一首", true, None);
        let next = MenuItem::with_id("samewave-next", "下一首", true, None);
        let theme = MenuItem::with_id("samewave-theme", "切换主题", true, None);
        let quit = MenuItem::with_id("samewave-quit", "退出", true, None);
        let _ = menu.append(&show);
        let _ = menu.append(&mini);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&play);
        let _ = menu.append(&previous);
        let _ = menu.append(&next);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&theme);
        let _ = menu.append(&quit);

        let result = tray_icon::Icon::from_rgba(tray_icon_rgba(), 32, 32)
            .map_err(|error| format!("托盘图标无效: {error}"))
            .and_then(|icon| {
                TrayIconBuilder::new()
                    .with_tooltip("SameWave")
                    .with_icon(icon)
                    .with_icon_as_template(true)
                    .with_menu(Box::new(menu))
                    .with_menu_on_left_click(true)
                    .build()
                    .map_err(|error| format!("托盘初始化失败: {error}"))
            });
        match result {
            Ok(icon) => Self {
                _icon: Some(icon),
                error: None,
            },
            Err(error) => Self {
                _icon: None,
                error: Some(error),
            },
        }
    }

    pub fn status(&self) -> String {
        self.error
            .clone()
            .unwrap_or_else(|| "菜单栏图标已启用".into())
    }

    pub fn available(&self) -> bool {
        self._icon.is_some() && self.error.is_none()
    }

    pub fn drain_actions(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            let action = match event.id.0.as_str() {
                "samewave-show" => Some(TrayAction::Show),
                "samewave-mini" => Some(TrayAction::MiniPlayer),
                "samewave-play" => Some(TrayAction::PlayPause),
                "samewave-previous" => Some(TrayAction::Previous),
                "samewave-next" => Some(TrayAction::Next),
                "samewave-theme" => Some(TrayAction::ToggleTheme),
                "samewave-quit" => Some(TrayAction::Quit),
                _ => None,
            };
            if let Some(action) = action {
                actions.push(action);
            }
        }
        actions
    }
}

impl Default for SystemTray {
    fn default() -> Self {
        Self::new()
    }
}

/// 生成一个简单的模板图标：三根不等高的竖条，代表播放波形。
fn tray_icon_rgba() -> Vec<u8> {
    const SIZE: usize = 32;
    let mut rgba = vec![0_u8; SIZE * SIZE * 4];
    let bars = [(8, 13, 19), (14, 7, 25), (20, 11, 21), (26, 15, 17)];
    for (x, top, bottom) in bars {
        for y in top..bottom {
            let index = (y * SIZE + x) * 4;
            rgba[index] = 0;
            rgba[index + 1] = 0;
            rgba[index + 2] = 0;
            rgba[index + 3] = 255;
        }
    }
    rgba
}
