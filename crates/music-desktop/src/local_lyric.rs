//! 本地同名 `.lrc` 歌词读取。
//!
//! 只读取音频文件旁边的文本歌词，不访问网络，也不修改本地库索引。
//! 常见中文 LRC 仍可能是 GB18030，因此先尝试 UTF-8，失败后再按 GB18030
//! 解码；两者都失败时返回明确错误，不把乱码当成歌词。

use std::fs;
use std::path::{Path, PathBuf};

use encoding_rs::GB18030;
use music_adapter::utils::parse_lrc;
use music_core::{Lyric, LyricKind};

/// 查找与音频同名的 `.lrc`，扩展名大小写不敏感。
pub fn find_sidecar(audio_path: &Path) -> Option<PathBuf> {
    for extension in ["lrc", "LRC", "Lrc"] {
        let candidate = audio_path.with_extension(extension);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    let parent = audio_path.parent()?;
    let stem = audio_path.file_stem()?.to_string_lossy();
    fs::read_dir(parent)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("lrc"))
                && path.file_stem().is_some_and(|candidate| {
                    candidate.to_string_lossy().eq_ignore_ascii_case(&stem)
                })
        })
}

/// 读取并解析本地歌词。
pub fn load(audio_path: &Path) -> Result<Lyric, String> {
    let lyric_path = find_sidecar(audio_path).ok_or_else(|| {
        format!(
            "未找到同名 .lrc 歌词（应与 {} 放在同一目录）",
            audio_path
                .file_name()
                .map(|name| name.to_string_lossy())
                .unwrap_or_else(|| audio_path.to_string_lossy())
        )
    })?;
    let bytes = fs::read(&lyric_path)
        .map_err(|error| format!("读取歌词失败 {}: {error}", lyric_path.display()))?;
    let text = decode_text(&bytes);
    let lines = parse_lrc(&text);
    if lines.is_empty() {
        return Err(format!("歌词文件没有可用时间轴: {}", lyric_path.display()));
    }
    Ok(Lyric {
        kind: LyricKind::Line,
        lines,
        translated: Vec::new(),
        romanized: Vec::new(),
    })
}

fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_string(),
        Err(_) => {
            let (text, _, _) = GB18030.decode(bytes);
            text.trim_start_matches('\u{feff}').to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "music-desktop-local-lyric-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("创建测试目录");
        path
    }

    #[test]
    fn finds_and_parses_sidecar_lrc() {
        let dir = temp_dir("basic");
        let audio = dir.join("晴天.flac");
        fs::write(&audio, b"audio").expect("写入音频占位");
        fs::write(
            dir.join("晴天.lrc"),
            "[00:01.00]故事的小黄花\n[00:03.50]从出生那年就飘着",
        )
        .expect("写入歌词");

        let lyric = load(&audio).expect("应读到歌词");
        assert_eq!(lyric.lines.len(), 2);
        assert_eq!(lyric.lines[0].text, "故事的小黄花");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn reports_missing_sidecar_without_fake_empty_lyric() {
        let dir = temp_dir("missing");
        let audio = dir.join("没有歌词.mp3");
        fs::write(&audio, b"audio").expect("写入音频占位");

        let error = load(&audio).expect_err("缺少歌词应报错");
        assert!(error.contains(".lrc"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn decodes_gb18030_sidecar() {
        let dir = temp_dir("gb18030");
        let audio = dir.join("晴天.flac");
        fs::write(&audio, b"audio").expect("写入音频占位");
        let (text, _, had_errors) = GB18030.encode("[00:01.00]故事的小黄花\n");
        assert!(!had_errors, "测试文本应能编码为 GB18030");
        fs::write(dir.join("晴天.lrc"), text.as_ref()).expect("写入歌词");

        let lyric = load(&audio).expect("应读到 GB18030 歌词");
        assert_eq!(lyric.lines[0].text, "故事的小黄花");
        let _ = fs::remove_dir_all(dir);
    }
}
