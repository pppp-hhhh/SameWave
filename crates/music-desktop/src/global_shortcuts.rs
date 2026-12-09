//! 全局快捷键。
//!
//! 使用 `Command/Ctrl + Shift` 组合，避免与网页播放器常见的单键媒体控制
//! 冲突。注册失败不会影响应用内快捷键，设置页会显示真实错误。

use global_hotkey::hotkey::{CMD_OR_CTRL, Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutAction {
    PlayPause,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
}

impl ShortcutAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::PlayPause => "播放 / 暂停",
            Self::Next => "下一首",
            Self::Previous => "上一首",
            Self::VolumeUp => "音量 +5%",
            Self::VolumeDown => "音量 -5%",
        }
    }

    pub fn keys(self) -> &'static str {
        match self {
            Self::PlayPause => "⌘/Ctrl + Shift + Space",
            Self::Next => "⌘/Ctrl + Shift + →",
            Self::Previous => "⌘/Ctrl + Shift + ←",
            Self::VolumeUp => "⌘/Ctrl + Shift + ↑",
            Self::VolumeDown => "⌘/Ctrl + Shift + ↓",
        }
    }
}

pub struct GlobalShortcuts {
    _manager: Option<GlobalHotKeyManager>,
    bindings: Vec<(u32, ShortcutAction)>,
    error: Option<String>,
}

impl GlobalShortcuts {
    pub fn new() -> Self {
        let manager = match GlobalHotKeyManager::new() {
            Ok(manager) => manager,
            Err(error) => {
                return Self {
                    _manager: None,
                    bindings: Vec::new(),
                    error: Some(format!("全局快捷键不可用: {error}")),
                };
            }
        };
        let modifiers = CMD_OR_CTRL | Modifiers::SHIFT;
        let definitions = [
            (ShortcutAction::PlayPause, Code::Space),
            (ShortcutAction::Next, Code::ArrowRight),
            (ShortcutAction::Previous, Code::ArrowLeft),
            (ShortcutAction::VolumeUp, Code::ArrowUp),
            (ShortcutAction::VolumeDown, Code::ArrowDown),
        ];
        let mut bindings = Vec::new();
        let mut errors = Vec::new();
        for (action, code) in definitions {
            let hotkey = HotKey::new(Some(modifiers), code);
            match manager.register(hotkey) {
                Ok(()) => bindings.push((hotkey.id, action)),
                Err(error) => errors.push(format!("{}: {error}", action.keys())),
            }
        }
        Self {
            _manager: Some(manager),
            bindings,
            error: (!errors.is_empty())
                .then(|| format!("部分全局快捷键注册失败: {}", errors.join("；"))),
        }
    }

    pub fn status(&self) -> String {
        if let Some(error) = &self.error {
            error.clone()
        } else {
            format!("已注册 {} 个全局快捷键", self.bindings.len())
        }
    }

    pub fn available(&self) -> bool {
        !self.bindings.is_empty() && self.error.is_none()
    }

    pub fn drain_actions(&self) -> Vec<ShortcutAction> {
        let mut actions = Vec::new();
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            if event.state != HotKeyState::Pressed {
                continue;
            }
            if let Some((_, action)) = self.bindings.iter().find(|(id, _)| *id == event.id) {
                actions.push(*action);
            }
        }
        actions
    }
}

impl Default for GlobalShortcuts {
    fn default() -> Self {
        Self::new()
    }
}
