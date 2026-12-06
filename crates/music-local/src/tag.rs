//! 音频标签解析。
//!
//! 使用 `lofty` 统一读取 ID3v1 / ID3v2、FLAC Vorbis Comment、MP4 atom 与 OGG
//! 标签。标签缺失或解析失败时不报错中断扫描，而是回退到文件名
//! 「歌手 - 歌名」推断。内嵌封面按需读取，扫描时不把图片载入索引。

use anyhow::{Context, Result};
use lofty::picture::Picture;
use lofty::prelude::{Accessor, AudioFile, TaggedFileExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 从音频文件读出的标签。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioMetadata {
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_secs: u32,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub genre: Option<String>,
}

/// 内嵌封面。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverArt {
    pub mime: Option<String>,
    pub data: Vec<u8>,
}

/// 读取标签；标签缺失时用文件名补全标题与歌手。
///
/// 单个文件的标签损坏不应让整个目录扫描失败，因此解析错误会被降级为
/// 「没有标签」，只在文件本身不可读时返回错误。
pub fn read(path: &Path) -> Result<AudioMetadata> {
    std::fs::metadata(path).with_context(|| format!("读取音频文件失败: {}", path.display()))?;

    let tagged = lofty::read_from_path(path).ok();
    let duration_secs = tagged
        .as_ref()
        .map(|file| file.properties().duration().as_secs() as u32);
    let tag = tagged
        .as_ref()
        .and_then(|file| file.primary_tag().or_else(|| file.first_tag()));
    let guess = guess_from_file_name(path);

    let tag_title = tag
        .and_then(|tag| tag.title())
        .map(|title| title.trim().to_string())
        .filter(|title| !title.is_empty());
    let tag_artists = tag
        .and_then(|tag| tag.artist())
        .map(|artist| split_artists(artist.as_ref()))
        .unwrap_or_default();

    let title = tag_title
        .or(guess.title)
        .unwrap_or_else(|| "未知曲目".to_string());
    let artists = if tag_artists.is_empty() {
        guess.artists
    } else {
        tag_artists
    };

    Ok(AudioMetadata {
        title,
        artists,
        album: tag
            .and_then(|tag| tag.album())
            .map(|album| album.trim().to_string())
            .filter(|album| !album.is_empty()),
        duration_secs: duration_secs.unwrap_or(0),
        year: tag.and_then(|tag| tag.year()),
        track_number: tag.and_then(|tag| tag.track()),
        genre: tag
            .and_then(|tag| tag.genre())
            .map(|genre| genre.trim().to_string())
            .filter(|genre| !genre.is_empty()),
    })
}

/// 按需读取第一张内嵌封面。大图只在真正需要展示时复制到内存。
pub fn read_cover(path: &Path) -> Result<Option<CoverArt>> {
    let tagged =
        lofty::read_from_path(path).with_context(|| format!("解析封面失败: {}", path.display()))?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
    let picture: Option<&Picture> = tag.and_then(|tag| tag.pictures().first());
    Ok(picture.map(|picture| CoverArt {
        mime: picture.mime_type().map(ToString::to_string),
        data: picture.data().to_vec(),
    }))
}

/// 只按文件名推断元数据。用于标签完全不可读时的兜底。
pub fn from_file_name(path: &Path) -> AudioMetadata {
    let guess = guess_from_file_name(path);
    AudioMetadata {
        title: guess.title.unwrap_or_else(|| "未知曲目".to_string()),
        artists: guess.artists,
        ..AudioMetadata::default()
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct FileNameGuess {
    title: Option<String>,
    artists: Vec<String>,
}

fn guess_from_file_name(path: &Path) -> FileNameGuess {
    let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
        return FileNameGuess::default();
    };
    let stem = strip_track_prefix(stem.trim());
    if stem.is_empty() {
        return FileNameGuess::default();
    }

    for separator in [" - ", " – ", " — "] {
        if let Some((left, right)) = stem.split_once(separator) {
            let left = left.trim();
            let right = right.trim();
            if !left.is_empty() && !right.is_empty() {
                return FileNameGuess {
                    title: Some(right.to_string()),
                    artists: split_artists(left),
                };
            }
        }
    }

    FileNameGuess {
        title: Some(stem.to_string()),
        artists: Vec::new(),
    }
}

fn strip_track_prefix(stem: &str) -> &str {
    let digit_end = stem
        .char_indices()
        .take_while(|(_, ch)| ch.is_ascii_digit())
        .map(|(index, ch)| index + ch.len_utf8())
        .last()
        .unwrap_or(0);
    if digit_end == 0 {
        return stem;
    }
    let rest = &stem[digit_end..];
    let rest = rest.trim_start_matches([' ', '.', '-', '_', '、']);
    if rest.is_empty() {
        stem
    } else {
        rest
    }
}

fn split_artists(value: &str) -> Vec<String> {
    value
        .split([';', '、'])
        .map(str::trim)
        .filter(|artist| !artist.is_empty())
        .map(ToString::to_string)
        .collect()
}

/// 把标签时长转换为播放器使用的 `Duration`。
pub fn duration(metadata: &AudioMetadata) -> Duration {
    Duration::from_secs(u64::from(metadata.duration_secs))
}

/// 当前文件路径（保留给调用方做相对路径展示）。
pub fn display_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_file(name: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("系统时间应有效")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "music-local-tag-{}-{nonce}-{name}",
            std::process::id()
        ))
    }

    #[test]
    fn parses_artist_and_title_from_file_name() {
        let guess = guess_from_file_name(Path::new("周杰伦 - 晴天.flac"));
        assert_eq!(guess.title.as_deref(), Some("晴天"));
        assert_eq!(guess.artists, vec!["周杰伦".to_string()]);

        let guess = guess_from_file_name(Path::new("01. 普通朋友.mp3"));
        assert_eq!(guess.title.as_deref(), Some("普通朋友"));
        assert!(guess.artists.is_empty());

        let guess = guess_from_file_name(Path::new("AC-DC - Back In Black.mp3"));
        assert_eq!(guess.title.as_deref(), Some("Back In Black"));
        assert_eq!(guess.artists, vec!["AC-DC".to_string()]);
    }

    #[test]
    fn splits_multiple_artists() {
        assert_eq!(
            split_artists("周杰伦; 五月天、陈奕迅"),
            vec![
                "周杰伦".to_string(),
                "五月天".to_string(),
                "陈奕迅".to_string()
            ]
        );
    }

    #[test]
    fn reads_duration_from_wav_header() {
        // 8kHz / 8bit / mono，1 秒 PCM WAV。
        let path = temp_file("one-second.wav");
        let mut data = Vec::new();
        data.extend_from_slice(b"RIFF");
        data.extend_from_slice(&(36u32 + 8000).to_le_bytes());
        data.extend_from_slice(b"WAVEfmt ");
        data.extend_from_slice(&16u32.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&8000u32.to_le_bytes());
        data.extend_from_slice(&8000u32.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&8u16.to_le_bytes());
        data.extend_from_slice(b"data");
        data.extend_from_slice(&8000u32.to_le_bytes());
        data.extend_from_slice(&[128u8; 8000]);
        fs::write(&path, data).expect("写入测试 WAV");

        let metadata = read(&path).expect("应能读取 WAV 元数据");
        assert_eq!(metadata.duration_secs, 1);
        assert!(metadata.title.ends_with("one-second"));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn unreadable_file_is_an_error() {
        let path = temp_file("missing.wav");
        assert!(read(&path).is_err());
    }
}
