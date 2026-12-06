//! 目录扫描。
//!
//! 递归收集常见音频文件，跳过隐藏项与常见构建/版本控制目录。默认不跟随
//! 符号链接，避免循环遍历；需要时可显式打开。扫描只负责发现文件与记录
//! `(大小, 修改时间)`，标签解析与增量判断在 `library` 里完成。

use anyhow::{bail, Context, Result};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::{DirEntry, WalkDir};

/// 支持扫描的音频扩展名（小写，不含点）。
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "m4a", "m4b", "aac", "ogg", "opus", "wav", "wave", "ape", "wv", "aiff", "aif",
    "alac", "wma", "tak", "dsf", "dff",
];

/// 扫描时直接跳过的目录名。
const SKIP_DIRS: &[&str] = &["node_modules", "target", ".git", ".svn", ".hg"];

/// 扫描选项。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanOptions {
    /// 跟随符号链接。默认关闭，避免循环与重复。
    pub follow_links: bool,
    /// 包含隐藏文件与隐藏目录。默认关闭。
    pub include_hidden: bool,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            follow_links: false,
            include_hidden: false,
        }
    }
}

/// 文件戳：用于增量扫描判断是否需要重新解析标签。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileStamp {
    pub file_size: u64,
    pub modified_ms: u64,
}

impl Default for FileStamp {
    fn default() -> Self {
        Self {
            file_size: 0,
            modified_ms: 0,
        }
    }
}

/// 是否是可扫描的音频文件。
pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
        .is_some_and(|extension| AUDIO_EXTENSIONS.contains(&extension.as_str()))
}

/// 读取文件戳。文件不存在或不可读时返回错误。
pub fn file_stamp(path: &Path) -> Result<FileStamp> {
    let metadata =
        fs::metadata(path).with_context(|| format!("读取文件元数据失败: {}", path.display()))?;
    let modified_ms = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_millis() as u64)
                .unwrap_or(0)
        });
    Ok(FileStamp {
        file_size: metadata.len(),
        modified_ms,
    })
}

/// 递归收集一个根路径下的音频文件。
///
/// 根路径可以是目录或单个音频文件。单个子项的权限错误会跳过并记录 warning，
/// 不会让整次扫描失败。
pub fn collect_audio_files(root: &Path, options: ScanOptions) -> Result<Vec<PathBuf>> {
    let metadata = fs::metadata(root)
        .with_context(|| format!("扫描根路径不存在或不可读: {}", root.display()))?;
    if metadata.is_file() {
        if is_audio_file(root) {
            return Ok(vec![root.to_path_buf()]);
        }
        bail!("不是音频文件: {}", root.display());
    }
    if !metadata.is_dir() {
        bail!("扫描根路径不是文件或目录: {}", root.display());
    }

    let mut files = Vec::new();
    let walker = WalkDir::new(root)
        .follow_links(options.follow_links)
        .into_iter()
        .filter_entry(|entry| should_visit(entry, options));

    for entry in walker {
        match entry {
            Ok(entry) if entry.file_type().is_file() && is_audio_file(entry.path()) => {
                files.push(entry.into_path());
            }
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(path = %root.display(), "扫描子项失败: {error}");
            }
        }
    }
    Ok(files)
}

/// 扫描多个根路径并去重。
pub fn collect_from_roots(roots: &[PathBuf], options: ScanOptions) -> Result<Vec<PathBuf>> {
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for root in roots {
        for path in collect_audio_files(root, options)? {
            if seen.insert(path.clone()) {
                files.push(path);
            }
        }
    }
    Ok(files)
}

fn should_visit(entry: &DirEntry, options: ScanOptions) -> bool {
    if entry.depth() == 0 {
        return true;
    }
    let name = entry.file_name().to_string_lossy();
    if !options.include_hidden && name.starts_with('.') {
        return false;
    }
    if entry.file_type().is_dir() && SKIP_DIRS.contains(&name.as_ref()) {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间应有效")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "music-local-scan-{}-{nonce}-{name}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("创建测试目录");
        path
    }

    #[test]
    fn recognizes_common_extensions_case_insensitively() {
        assert!(is_audio_file(Path::new("song.MP3")));
        assert!(is_audio_file(Path::new("song.flac")));
        assert!(is_audio_file(Path::new("song.m4a")));
        assert!(!is_audio_file(Path::new("cover.jpg")));
        assert!(!is_audio_file(Path::new("readme")));
    }

    #[test]
    fn scans_recursively_and_skips_hidden_items() {
        let root = temp_dir("tree");
        fs::create_dir_all(root.join("album")).expect("创建子目录");
        fs::create_dir_all(root.join(".hidden")).expect("创建隐藏目录");
        fs::create_dir_all(root.join("target")).expect("创建构建目录");
        fs::write(root.join("album/01.flac"), b"x").expect("写入测试文件");
        fs::write(root.join("album/cover.jpg"), b"x").expect("写入测试文件");
        fs::write(root.join(".hidden/secret.mp3"), b"x").expect("写入测试文件");
        fs::write(root.join("target/build.mp3"), b"x").expect("写入测试文件");

        let files = collect_audio_files(&root, ScanOptions::default()).expect("扫描应成功");
        assert_eq!(files.len(), 1);
        assert!(files[0].ends_with("album/01.flac"));

        let files = collect_audio_files(
            &root,
            ScanOptions {
                include_hidden: true,
                ..ScanOptions::default()
            },
        )
        .expect("扫描应成功");
        assert_eq!(files.len(), 2);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn single_audio_file_is_accepted() {
        let root = temp_dir("single");
        let file = root.join("song.mp3");
        fs::write(&file, b"x").expect("写入测试文件");
        let files = collect_audio_files(&file, ScanOptions::default()).expect("扫描应成功");
        assert_eq!(files, vec![file]);
        let _ = fs::remove_dir_all(root);
    }
}
