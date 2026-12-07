//! TUI 单行文本输入：字符串值与字符光标。

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// 带光标的单行输入。光标位置按字符计数，避免中文/emoji 被拆开。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TextInput {
    value: String,
    cursor: usize,
}

impl TextInput {
    pub(crate) fn new(value: impl Into<String>) -> Self {
        let value = value.into();
        let cursor = value.chars().count();
        Self { value, cursor }
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.value
    }

    pub(crate) fn set(&mut self, value: impl Into<String>) {
        self.value = value.into();
        self.cursor = self.value.chars().count();
    }

    pub(crate) fn clear(&mut self) {
        self.value.clear();
        self.cursor = 0;
    }

    pub(crate) fn take(&mut self) -> String {
        self.cursor = 0;
        std::mem::take(&mut self.value)
    }

    pub(crate) fn end(&mut self) {
        self.cursor = self.value.chars().count();
    }

    /// 渲染为带 `█` 光标的字符串。
    pub(crate) fn display(&self) -> String {
        let mut value = self.value.clone();
        let index = self.byte_index(self.cursor);
        value.insert_str(index, "█");
        value
    }

    /// 密码等字段用遮罩字符渲染，光标仍显示在正确位置。
    pub(crate) fn display_masked(&self, mask: char) -> String {
        let len = self.value.chars().count();
        let mut rendered = String::new();
        for index in 0..=len {
            if index == self.cursor {
                rendered.push('█');
            }
            if index < len {
                rendered.push(mask);
            }
        }
        rendered
    }

    pub(crate) fn handle_key(&mut self, key: &KeyEvent) -> bool {
        match key.code {
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.clear();
                true
            }
            KeyCode::Char(ch)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                let index = self.byte_index(self.cursor);
                self.value.insert(index, ch);
                self.cursor += 1;
                true
            }
            KeyCode::Backspace => {
                if self.cursor == 0 {
                    return false;
                }
                let start = self.byte_index(self.cursor - 1);
                let end = self.byte_index(self.cursor);
                self.value.replace_range(start..end, "");
                self.cursor -= 1;
                true
            }
            KeyCode::Delete => {
                if self.cursor >= self.value.chars().count() {
                    return false;
                }
                let start = self.byte_index(self.cursor);
                let end = self.byte_index(self.cursor + 1);
                self.value.replace_range(start..end, "");
                true
            }
            KeyCode::Left => {
                self.cursor = self.cursor.saturating_sub(1);
                true
            }
            KeyCode::Right => {
                self.cursor = (self.cursor + 1).min(self.value.chars().count());
                true
            }
            KeyCode::Home => {
                self.cursor = 0;
                true
            }
            KeyCode::End => {
                self.end();
                true
            }
            _ => false,
        }
    }

    fn byte_index(&self, char_index: usize) -> usize {
        self.value
            .char_indices()
            .nth(char_index)
            .map(|(index, _)| index)
            .unwrap_or(self.value.len())
    }
}

impl std::ops::Deref for TextInput {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn arrows_home_end_and_delete_edit_at_the_cursor() {
        let mut input = TextInput::new("晴天");

        input.handle_key(&key(KeyCode::Left));
        input.handle_key(&key(KeyCode::Char('a')));
        assert_eq!(input.as_str(), "晴a天");
        assert_eq!(input.display(), "晴a█天");

        input.handle_key(&key(KeyCode::Home));
        input.handle_key(&key(KeyCode::Char('x')));
        assert_eq!(input.as_str(), "x晴a天");
        assert_eq!(input.display(), "x█晴a天");

        input.handle_key(&key(KeyCode::End));
        input.handle_key(&key(KeyCode::Backspace));
        assert_eq!(input.as_str(), "x晴a");

        input.handle_key(&key(KeyCode::Home));
        input.handle_key(&key(KeyCode::Delete));
        assert_eq!(input.as_str(), "晴a");
    }

    #[test]
    fn ctrl_u_clears_and_masked_input_tracks_the_cursor() {
        let mut input = TextInput::new("secret");
        input.handle_key(&KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(input.display_masked('●'), "●●●●●█●");

        input.handle_key(&KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(input.as_str(), "");
        assert_eq!(input.display_masked('●'), "█");
    }
}
