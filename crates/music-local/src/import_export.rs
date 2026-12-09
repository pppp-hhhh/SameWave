//! 播放列表导入导出。
//!
//! 支持 M3U / M3U8（`#EXTINF` + 路径）与纯文本（歌名 + 歌手）。导出只写引用，
//! 不复制音频文件；导入时相对路径按播放列表文件所在目录解析。

use crate::library::{LocalLibrary, LocalTrack};
use anyhow::{Context, Result};
use music_core::{PlatformId, Track};
use std::fs;
use std::path::{Path, PathBuf};

/// 播放列表格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistFormat {
    M3u,
    M3u8,
    PlainText,
}

impl PlaylistFormat {
    pub fn label(self) -> &'static str {
        match self {
            PlaylistFormat::M3u => "M3U",
            PlaylistFormat::M3u8 => "M3U8",
            PlaylistFormat::PlainText => "纯文本",
        }
    }
}

/// 导入的一条记录。
///
/// 有 `path` 时按文件路径解析；没有路径时用标题与歌手在本地库里匹配。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaylistEntry {
    pub path: Option<PathBuf>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub duration_secs: Option<u32>,
}

/// 导入结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedPlaylist {
    pub format: PlaylistFormat,
    pub entries: Vec<PlaylistEntry>,
    pub warnings: Vec<String>,
}

/// 与本地库匹配后的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedImport<'a> {
    pub tracks: Vec<&'a LocalTrack>,
    pub missing: Vec<PlaylistEntry>,
}

/// 导出结果。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExportReport {
    pub written: usize,
    pub skipped: usize,
}

/// 按扩展名导入播放列表。
pub fn import(path: &Path) -> Result<ImportedPlaylist> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("读取播放列表失败: {}", path.display()))?;
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let format = format_from_path(path);
    Ok(match format {
        PlaylistFormat::M3u | PlaylistFormat::M3u8 => {
            let mut parsed = parse_m3u(&text, base_dir);
            parsed.format = format;
            parsed
        }
        PlaylistFormat::PlainText => parse_plain_text(&text, base_dir),
    })
}

/// 解析 M3U / M3U8 文本。
pub fn parse_m3u(text: &str, base_dir: &Path) -> ImportedPlaylist {
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    let mut pending: Option<PlaylistEntry> = None;

    for (index, raw_line) in text.lines().enumerate() {
        let line = strip_bom(raw_line, index == 0).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(payload) = line.strip_prefix("#EXTINF:") {
            pending = Some(parse_extinf(payload));
            continue;
        }
        if line.starts_with('#') {
            continue;
        }

        let Some(path) = path_from_line(line, base_dir, &mut warnings) else {
            continue;
        };
        let mut entry = pending.take().unwrap_or_default();
        if entry.title.is_none() {
            entry.title = file_stem_text(&path);
        }
        entry.path = Some(path);
        entries.push(entry);
    }

    ImportedPlaylist {
        format: PlaylistFormat::M3u8,
        entries,
        warnings,
    }
}

/// 解析纯文本。含音频扩展名且存在（或为绝对路径）的行按路径解析，其余按
/// 「歌手 - 歌名」匹配本地库。
pub fn parse_plain_text(text: &str, base_dir: &Path) -> ImportedPlaylist {
    let mut entries = Vec::new();
    let mut warnings = Vec::new();

    for (index, raw_line) in text.lines().enumerate() {
        let line = strip_bom(raw_line, index == 0).trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let as_path = PathBuf::from(line);
        let resolved = if as_path.is_absolute() {
            Some(as_path)
        } else {
            let joined = base_dir.join(&as_path);
            if joined.exists() {
                Some(joined)
            } else {
                None
            }
        };
        if let Some(path) = resolved {
            entries.push(PlaylistEntry {
                title: file_stem_text(&path),
                path: Some(path),
                ..PlaylistEntry::default()
            });
            continue;
        }

        let (artist, title) = split_artist_title(line);
        if title.is_empty() {
            warnings.push(format!("忽略无法解析的文本行: {line}"));
            continue;
        }
        entries.push(PlaylistEntry {
            path: None,
            artist,
            title: Some(title),
            duration_secs: None,
        });
    }

    ImportedPlaylist {
        format: PlaylistFormat::PlainText,
        entries,
        warnings,
    }
}

/// 把导入记录匹配到本地库。路径优先，其次标题 + 歌手。
pub fn resolve<'a>(playlist: &ImportedPlaylist, library: &'a LocalLibrary) -> ResolvedImport<'a> {
    let mut tracks = Vec::new();
    let mut missing = Vec::new();

    for entry in &playlist.entries {
        if let Some(found) = resolve_entry(entry, library) {
            tracks.push(found);
        } else {
            missing.push(entry.clone());
        }
    }

    ResolvedImport { tracks, missing }
}

/// 按扩展名导出。支持 `.m3u` / `.m3u8` / `.txt`。
pub fn export(path: &Path, tracks: &[Track]) -> Result<ExportReport> {
    match format_from_path(path) {
        PlaylistFormat::M3u | PlaylistFormat::M3u8 => export_m3u(path, tracks),
        PlaylistFormat::PlainText => export_plain_text(path, tracks),
    }
}

/// 导出 M3U8。
pub fn export_m3u(path: &Path, tracks: &[Track]) -> Result<ExportReport> {
    let mut body = String::from("#EXTM3U\n");
    let mut report = ExportReport::default();
    for track in tracks {
        let Some(file_path) = local_path_of(track) else {
            report.skipped += 1;
            continue;
        };
        let artist = track.artist_names();
        let label = if artist.is_empty() {
            track.title.clone()
        } else {
            format!("{artist} - {}", track.title)
        };
        body.push_str(&format!("#EXTINF:{},{label}\n", track.duration_secs));
        body.push_str(&file_path.to_string_lossy());
        body.push('\n');
        report.written += 1;
    }
    write_playlist(path, &body)?;
    Ok(report)
}

/// 导出纯文本（每行「歌手 - 歌名」）。
pub fn export_plain_text(path: &Path, tracks: &[Track]) -> Result<ExportReport> {
    let mut body = String::new();
    let mut report = ExportReport::default();
    for track in tracks {
        if !matches!(track.source, PlatformId::Local) {
            report.skipped += 1;
            continue;
        }
        let artist = track.artist_names();
        if artist.is_empty() {
            body.push_str(&track.title);
        } else {
            body.push_str(&format!("{artist} - {}", track.title));
        }
        body.push('\n');
        report.written += 1;
    }
    write_playlist(path, &body)?;
    Ok(report)
}

fn resolve_entry<'a>(entry: &PlaylistEntry, library: &'a LocalLibrary) -> Option<&'a LocalTrack> {
    if let Some(path) = &entry.path {
        if let Some(track) = library.find_by_path(path) {
            return Some(track);
        }
        if let Ok(canonical) = fs::canonicalize(path) {
            if let Some(track) = library.find_by_path(&canonical) {
                return Some(track);
            }
        }
        if let Some(name) = path.file_name() {
            return library
                .tracks()
                .iter()
                .find(|track| track.path.file_name() == Some(name));
        }
        return None;
    }

    let title = entry.title.as_deref().unwrap_or("").trim();
    if title.is_empty() {
        return None;
    }
    let keyword = match entry.artist.as_deref().map(str::trim) {
        Some(artist) if !artist.is_empty() => format!("{artist} {title}"),
        _ => title.to_string(),
    };
    library
        .search(&keyword, 20)
        .into_iter()
        .find(|track| {
            let title_matches = track.title().eq_ignore_ascii_case(title);
            let artist_matches = entry.artist.as_deref().map_or(true, |artist| {
                artist.is_empty()
                    || track
                        .track
                        .artists
                        .iter()
                        .any(|value| value.name.eq_ignore_ascii_case(artist))
            });
            title_matches && artist_matches
        })
        .or_else(|| library.search(&keyword, 1).into_iter().next())
}

fn parse_extinf(payload: &str) -> PlaylistEntry {
    let (duration, label) = payload
        .split_once(',')
        .map(|(duration, label)| (duration.trim(), label.trim()))
        .unwrap_or(("", payload.trim()));
    let duration_secs = duration.parse::<u32>().ok();
    let (artist, title) = split_artist_title(label);
    PlaylistEntry {
        path: None,
        title: (!title.is_empty()).then_some(title),
        artist,
        duration_secs,
    }
}

fn split_artist_title(label: &str) -> (Option<String>, String) {
    let label = label.trim();
    for separator in [" - ", " – ", " — "] {
        if let Some((left, right)) = label.split_once(separator) {
            let left = left.trim();
            let right = right.trim();
            if !left.is_empty() && !right.is_empty() {
                return (Some(left.to_string()), right.to_string());
            }
        }
    }
    (None, label.to_string())
}

fn path_from_line(line: &str, base_dir: &Path, warnings: &mut Vec<String>) -> Option<PathBuf> {
    let line = line.trim();
    if line.starts_with("http://") || line.starts_with("https://") || line.starts_with("rtsp://") {
        warnings.push(format!("跳过网络曲目: {line}"));
        return None;
    }
    let raw = line.strip_prefix("file://").unwrap_or(line);
    let path = PathBuf::from(raw);
    Some(if path.is_absolute() {
        path
    } else {
        base_dir.join(path)
    })
}

fn file_stem_text(path: &Path) -> Option<String> {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .map(ToString::to_string)
}

fn local_path_of(track: &Track) -> Option<PathBuf> {
    if !matches!(track.source, PlatformId::Local) {
        return None;
    }
    let path = PathBuf::from(&track.source_id);
    Some(path)
}

fn format_from_path(path: &Path) -> PlaylistFormat {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
        .as_deref()
    {
        Some("m3u") => PlaylistFormat::M3u,
        Some("m3u8") => PlaylistFormat::M3u8,
        _ => PlaylistFormat::PlainText,
    }
}

fn write_playlist(path: &Path, body: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .with_context(|| format!("创建播放列表目录失败: {}", parent.display()))?;
        }
    }
    fs::write(path, body).with_context(|| format!("写入播放列表失败: {}", path.display()))?;
    Ok(())
}

fn strip_bom(line: &str, first: bool) -> &str {
    if first {
        line.strip_prefix('\u{feff}').unwrap_or(line)
    } else {
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LocalLibrary;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间应有效")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "music-local-playlist-{}-{nonce}-{name}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("创建测试目录");
        path
    }

    fn library_with(root: &Path, names: &[&str]) -> LocalLibrary {
        for name in names {
            let path = root.join(name);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("创建子目录");
            }
            fs::write(&path, b"x").expect("写入测试文件");
        }
        let mut library = LocalLibrary::new();
        library.scan(&[root.to_path_buf()]).expect("扫描应成功");
        library
    }

    #[test]
    fn m3u8_export_and_import_resolve_paths() {
        let root = temp_dir("m3u");
        let library = library_with(&root, &["周杰伦 - 晴天.flac", "五月天 - 温柔.mp3"]);
        let tracks = library
            .tracks()
            .iter()
            .map(|track| track.track.clone())
            .collect::<Vec<_>>();
        let playlist = root.join("mix.m3u8");

        let report = export_m3u(&playlist, &tracks).expect("导出应成功");
        assert_eq!(report.written, 2);

        let imported = import(&playlist).expect("导入应成功");
        assert_eq!(imported.format, PlaylistFormat::M3u8);
        assert_eq!(imported.entries.len(), 2);
        let resolved = resolve(&imported, &library);
        assert_eq!(resolved.tracks.len(), 2);
        assert!(resolved.missing.is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn plain_text_matches_library_metadata() {
        let root = temp_dir("plain");
        let library = library_with(&root, &["周杰伦 - 晴天.flac"]);
        let text = "周杰伦 - 晴天\n";
        let imported = parse_plain_text(text, &root);
        assert_eq!(imported.entries.len(), 1);
        let resolved = resolve(&imported, &library);
        assert_eq!(resolved.tracks.len(), 1);
        assert!(resolved.missing.is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn m3u_skips_network_tracks_with_warning() {
        let text = "#EXTM3U\nhttp://example.com/a.mp3\n";
        let imported = parse_m3u(text, Path::new("."));
        assert!(imported.entries.is_empty());
        assert_eq!(imported.warnings.len(), 1);
    }

    #[test]
    fn plain_text_export_skips_non_local_tracks() {
        let root = temp_dir("skip");
        let path = root.join("out.txt");
        let remote = Track {
            source: PlatformId::Netease,
            source_id: "1".into(),
            title: "在线歌曲".into(),
            artists: Vec::new(),
            album: None,
            album_id: None,
            duration_secs: 1,
            cover_url: None,
            credits: Default::default(),
        };
        let report = export_plain_text(&path, &[remote]).expect("导出应成功");
        assert_eq!(report.written, 0);
        assert_eq!(report.skipped, 1);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn unknown_extension_uses_plain_text() {
        assert_eq!(
            format_from_path(Path::new("mix.txt")),
            PlaylistFormat::PlainText
        );
        assert_eq!(
            format_from_path(Path::new("mix.M3U8")),
            PlaylistFormat::M3u8
        );
    }
}
