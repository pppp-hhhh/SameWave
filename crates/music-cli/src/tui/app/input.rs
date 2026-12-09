//! TUI 单行文本输入：字符串值与字符光标。

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// 单个字符在终端中的显示宽度：CJK 汉字、假名、全角符号与 emoji 占 2 列。
///
/// 与 ratatui 内部使用的 unicode-width 判定保持一致。
pub(crate) const fn char_width(ch: char) -> usize {
    let code = ch as u32;
    let wide = matches!(
        code,
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA000..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1F64F
            | 0x1F900..=0x1F9FF
            | 0x20000..=0x3FFFD
    );
    if wide {
        2
    } else {
        1
    }
}

pub(crate) fn text_width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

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

    /// 按终端列宽渲染：放不下时以光标为中心滚动，行首用 `…` 表示前面还有内容。
    ///
    /// 输入框不会自动换行，若直接渲染整串，长关键词会把光标挤出框外。
    pub(crate) fn display_windowed(&self, width: usize) -> String {
        if width == 0 {
            return String::new();
        }
        let mut chars: Vec<char> = self.value.chars().collect();
        let cursor = self.cursor.min(chars.len());
        chars.insert(cursor, '█');
        if text_width(&chars.iter().collect::<String>()) <= width {
            return chars.into_iter().collect();
        }

        // 留一列给行首省略号。
        let budget = width.saturating_sub(1);
        let before = text_width(&chars[..cursor].iter().collect::<String>());
        let start_col = before.saturating_sub(budget / 2);
        let mut acc = 0usize;
        let mut start = 0usize;
        while start < chars.len() && acc < start_col {
            acc += char_width(chars[start]);
            start += 1;
        }
        let mut out = String::new();
        let mut used = 0usize;
        let mut index = start;
        while index < chars.len() {
            let width = char_width(chars[index]);
            if used + width > budget {
                break;
            }
            out.push(chars[index]);
            used += width;
            index += 1;
        }
        if start > 0 {
            format!("…{out}")
        } else {
            out
        }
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
        assert_eq!(input.display_windowed(80), "晴a█天");

        input.handle_key(&key(KeyCode::Home));
        input.handle_key(&key(KeyCode::Char('x')));
        assert_eq!(input.as_str(), "x晴a天");
        assert_eq!(input.display_windowed(80), "x█晴a天");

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

    #[test]
    fn windowed_display_scrolls_to_keep_the_cursor_visible() {
        let mut input = TextInput::new("abcdefghijklmnop");
        assert_eq!(input.display_windowed(20), "abcdefghijklmnop█");

        let shown = input.display_windowed(8);
        assert!(text_width(&shown) <= 8, "渲染宽度不应超过框宽：{shown}");
        assert!(shown.ends_with('█'), "光标必须在可见区内：{shown}");
        assert!(shown.starts_with('…'), "前面还有内容时应留省略号：{shown}");

        // 光标回到开头后，窗口也应回到头部。
        input.handle_key(&key(KeyCode::Home));
        let shown = input.display_windowed(8);
        assert!(shown.starts_with('█'), "光标在开头时应从头部显示：{shown}");
    }

    #[test]
    fn windowed_display_measures_wide_characters() {
        let input = TextInput::new("晴天故事的小黄花");
        assert_eq!(text_width("晴天"), 4);

        let shown = input.display_windowed(10);
        assert!(text_width(&shown) <= 10, "渲染宽度不应超过框宽：{shown}");
        assert!(shown.contains('█'));
    }
}
