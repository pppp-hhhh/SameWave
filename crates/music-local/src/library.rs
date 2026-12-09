//! 本地库索引。
//!
//! 索引以 JSON 保存到用户配置目录，只包含曲目元数据、文件路径与
//! `(大小, 修改时间)` 文件戳，不缓存音频内容。重复扫描时文件戳未变化的条目
//! 直接复用，只有新增或变更的文件才重新解析标签。

use crate::scan::{self, FileStamp, ScanOptions};
use crate::tag::{self, AudioMetadata};
use anyhow::{bail, Context, Result};
use music_core::{Artist, PlatformId, Track};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const INDEX_VERSION: u32 = 1;
const APP_DIR: &str = "music-player";
const INDEX_FILE: &str = "local-library.json";

/// 本地曲目：统一 `Track` + 文件路径与文件戳。
///
/// `track.source` 恒为 `PlatformId::Local`，`track.source_id` 恒为绝对路径
/// 字符串，因此可以直接放进 `music_player::queue::PlayQueue`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalTrack {
    pub track: Track,
    pub path: PathBuf,
    pub file_stamp: FileStamp,
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub track_number: Option<u32>,
    #[serde(default)]
    pub genre: Option<String>,
}

impl LocalTrack {
    pub fn new(path: PathBuf, file_stamp: FileStamp, metadata: AudioMetadata) -> Self {
        let source_id = path.to_string_lossy().to_string();
        Self {
            track: Track {
                source: PlatformId::Local,
                source_id,
                title: metadata.title,
                artists: metadata.artists.into_iter().map(Artist::new).collect(),
                album: metadata.album,
                album_id: None,
                duration_secs: metadata.duration_secs,
                cover_url: None,
                credits: Default::default(),
            },
            path,
            file_stamp,
            year: metadata.year,
            track_number: metadata.track_number,
            genre: metadata.genre,
        }
    }

    pub fn key(&self) -> String {
        self.track.key()
    }

    pub fn title(&self) -> &str {
        &self.track.title
    }

    pub fn artist_names(&self) -> String {
        self.track.artist_names()
    }

    pub fn display_artist(&self) -> String {
        let artists = self.artist_names();
        if artists.is_empty() {
            "未知歌手".to_string()
        } else {
            artists
        }
    }

    pub fn album(&self) -> Option<&str> {
        self.track.album.as_deref()
    }

    pub fn duration_secs(&self) -> u32 {
        self.track.duration_secs
    }

    fn sort_key(&self) -> (String, String, u32, String, String) {
        (
            self.display_artist().to_lowercase(),
            self.track.album.clone().unwrap_or_default().to_lowercase(),
            self.track_number.unwrap_or(u32::MAX),
            self.track.title.to_lowercase(),
            self.path.to_string_lossy().to_lowercase(),
        )
    }
}

/// 单次扫描结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub scanned: usize,
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub removed: usize,
    pub errors: Vec<ScanError>,
}

/// 单个文件的扫描错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanError {
    pub path: PathBuf,
    pub message: String,
}

/// 本地库索引。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalLibrary {
    index_path: Option<PathBuf>,
    roots: Vec<PathBuf>,
    tracks: Vec<LocalTrack>,
}

#[derive(Debug, Serialize, Deserialize)]
struct IndexFile {
    #[serde(default = "index_version")]
    version: u32,
    #[serde(default)]
    roots: Vec<PathBuf>,
    #[serde(default)]
    tracks: Vec<LocalTrack>,
}

impl LocalLibrary {
    pub fn new() -> Self {
        Self::default()
    }

    /// 打开指定索引文件；文件不存在时返回空库。
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    index_path: Some(path.to_path_buf()),
                    ..Self::default()
                });
            }
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("读取本地库索引失败: {}", path.display()));
            }
        };
        let file: IndexFile = serde_json::from_slice(&bytes)
            .with_context(|| format!("解析本地库索引失败: {}", path.display()))?;
        if file.version > INDEX_VERSION {
            bail!(
                "本地库索引版本 {} 高于当前支持版本 {INDEX_VERSION}",
                file.version
            );
        }
        let mut tracks = file.tracks;
        for track in &mut tracks {
            track.track.source = PlatformId::Local;
            track.track.source_id = track.path.to_string_lossy().to_string();
        }
        tracks.sort_by_key(LocalTrack::sort_key);
        Ok(Self {
            index_path: Some(path.to_path_buf()),
            roots: file.roots,
            tracks,
        })
    }

    /// 打开默认索引：`~/.config/music-player/local-library.json`。
    pub fn load_default() -> Result<Self> {
        let path = default_index_path()
            .ok_or_else(|| anyhow::anyhow!("无法确定用户配置目录（HOME/USERPROFILE 未设置）"))?;
        Self::load(&path)
    }

    pub fn index_path(&self) -> Option<&Path> {
        self.index_path.as_deref()
    }

    pub fn set_index_path(&mut self, path: Option<PathBuf>) {
        self.index_path = path;
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    pub fn tracks(&self) -> &[LocalTrack] {
        &self.tracks
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    /// 写入当前索引路径。
    pub fn save(&self) -> Result<()> {
        let path = self
            .index_path
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("本地库索引未设置路径"))?;
        self.save_to(path)
    }

    /// 原子写入指定路径；Unix 下权限 `0600`，新建父目录 `0700`。
    pub fn save_to(&self, path: &Path) -> Result<()> {
        let Some(parent) = path.parent() else {
            bail!("本地库索引路径缺少父目录: {}", path.display());
        };
        let parent_existed = parent.exists();
        fs::create_dir_all(parent)
            .with_context(|| format!("创建本地库目录失败: {}", parent.display()))?;
        if !parent_existed {
            set_private_permissions(parent, 0o700)?;
        }

        let file = IndexFile {
            version: INDEX_VERSION,
            roots: self.roots.clone(),
            tracks: self.tracks.clone(),
        };
        let temp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(&file)?;
        fs::write(&temp, bytes)
            .with_context(|| format!("写入本地库索引失败: {}", temp.display()))?;
        set_private_permissions(&temp, 0o600)?;
        if let Err(error) = fs::rename(&temp, path) {
            if cfg!(windows) && error.kind() == std::io::ErrorKind::AlreadyExists {
                fs::remove_file(path)
                    .with_context(|| format!("替换本地库索引失败: {}", path.display()))?;
                fs::rename(&temp, path)
                    .with_context(|| format!("替换本地库索引失败: {}", path.display()))?;
            } else {
                return Err(error)
                    .with_context(|| format!("替换本地库索引失败: {}", path.display()));
            }
        }
        Ok(())
    }

    /// 扫描目录并增量更新索引。
    pub fn scan(&mut self, roots: &[PathBuf]) -> Result<ScanReport> {
        if roots.is_empty() {
            bail!("至少需要提供一个扫描目录");
        }

        let canonical_roots = roots
            .iter()
            .map(|root| {
                fs::canonicalize(root)
                    .with_context(|| format!("扫描根路径不存在或不可读: {}", root.display()))
            })
            .collect::<Result<Vec<_>>>()?;
        let discovered = scan::collect_from_roots(&canonical_roots, ScanOptions::default())?;

        let mut report = ScanReport {
            scanned: discovered.len(),
            ..ScanReport::default()
        };
        let old_by_path = self
            .tracks
            .iter()
            .cloned()
            .map(|track| (track.path.clone(), track))
            .collect::<HashMap<_, _>>();
        let mut seen = HashSet::new();
        let mut next_tracks = Vec::new();

        for path in discovered {
            let canonical = match fs::canonicalize(&path) {
                Ok(path) => path,
                Err(error) => {
                    report.errors.push(ScanError {
                        path,
                        message: format!("规范化路径失败: {error}"),
                    });
                    continue;
                }
            };
            if !seen.insert(canonical.clone()) {
                continue;
            }

            let stamp = match scan::file_stamp(&canonical) {
                Ok(stamp) => stamp,
                Err(error) => {
                    report.errors.push(ScanError {
                        path: canonical,
                        message: error.to_string(),
                    });
                    continue;
                }
            };

            if let Some(old) = old_by_path.get(&canonical) {
                if old.file_stamp == stamp {
                    report.unchanged += 1;
                    next_tracks.push(old.clone());
                    continue;
                }
            }

            let metadata = match tag::read(&canonical) {
                Ok(metadata) => metadata,
                Err(error) => {
                    report.errors.push(ScanError {
                        path: canonical.clone(),
                        message: error.to_string(),
                    });
                    tag::from_file_name(&canonical)
                }
            };
            if old_by_path.contains_key(&canonical) {
                report.updated += 1;
            } else {
                report.added += 1;
            }
            next_tracks.push(LocalTrack::new(canonical, stamp, metadata));
        }

        for (path, old) in &old_by_path {
            if seen.contains(path) {
                continue;
            }
            if canonical_roots.iter().any(|root| path_is_under(path, root)) {
                report.removed += 1;
            } else {
                next_tracks.push(old.clone());
            }
        }

        let mut roots_all = self.roots.clone();
        for root in canonical_roots {
            if !roots_all.contains(&root) {
                roots_all.push(root);
            }
        }
        next_tracks.sort_by_key(LocalTrack::sort_key);
        self.roots = roots_all;
        self.tracks = next_tracks;
        Ok(report)
    }

    /// 按标题 / 歌手 / 专辑 / 路径模糊搜索。大小写不敏感，空格分词后要求全部命中。
    pub fn search(&self, keyword: &str, limit: usize) -> Vec<&LocalTrack> {
        let keyword = keyword.trim().to_lowercase();
        if keyword.is_empty() {
            return self.tracks.iter().take(limit_or_all(limit)).collect();
        }
        let terms = keyword.split_whitespace().collect::<Vec<_>>();
        let mut hits = self
            .tracks
            .iter()
            .filter_map(|track| {
                let score = match_score(track, &keyword, &terms)?;
                Some((score, track))
            })
            .collect::<Vec<_>>();
        hits.sort_by(|(score_a, track_a), (score_b, track_b)| {
            score_a
                .cmp(score_b)
                .then_with(|| track_a.sort_key().cmp(&track_b.sort_key()))
        });
        hits.into_iter()
            .take(limit_or_all(limit))
            .map(|(_, track)| track)
            .collect()
    }

    pub fn find_by_path(&self, path: &Path) -> Option<&LocalTrack> {
        self.tracks.iter().find(|track| track.path == path)
    }

    pub fn by_album(&self, album: &str) -> Vec<&LocalTrack> {
        self.tracks
            .iter()
            .filter(|track| {
                track
                    .album()
                    .is_some_and(|value| value.eq_ignore_ascii_case(album))
            })
            .collect()
    }

    pub fn by_artist(&self, artist: &str) -> Vec<&LocalTrack> {
        self.tracks
            .iter()
            .filter(|track| {
                track
                    .track
                    .artists
                    .iter()
                    .any(|value| value.name.eq_ignore_ascii_case(artist))
            })
            .collect()
    }

    pub fn grouped_by_album(&self) -> BTreeMap<String, Vec<&LocalTrack>> {
        let mut groups = BTreeMap::new();
        for track in &self.tracks {
            let album = track
                .album()
                .filter(|album| !album.is_empty())
                .unwrap_or("未知专辑")
                .to_string();
            groups.entry(album).or_insert_with(Vec::new).push(track);
        }
        groups
    }

    pub fn grouped_by_artist(&self) -> BTreeMap<String, Vec<&LocalTrack>> {
        let mut groups = BTreeMap::new();
        for track in &self.tracks {
            let artists = if track.track.artists.is_empty() {
                vec!["未知歌手".to_string()]
            } else {
                track
                    .track
                    .artists
                    .iter()
                    .map(|artist| artist.name.clone())
                    .collect()
            };
            for artist in artists {
                groups.entry(artist).or_insert_with(Vec::new).push(track);
            }
        }
        groups
    }
}

/// 默认索引路径：`~/.config/music-player/local-library.json`。
///
/// 可用 `MUSIC_LOCAL_INDEX` 覆盖，便于测试或把索引放到外置盘。
pub fn default_index_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("MUSIC_LOCAL_INDEX") {
        if !path.is_empty() {
            return Some(PathBuf::from(path));
        }
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)?;
    Some(home.join(".config").join(APP_DIR).join(INDEX_FILE))
}

fn match_score(track: &LocalTrack, keyword: &str, terms: &[&str]) -> Option<u8> {
    let title = track.track.title.to_lowercase();
    let artists = track.artist_names().to_lowercase();
    let album = track.album().unwrap_or_default().to_lowercase();
    let path = track.path.to_string_lossy().to_lowercase();
    let haystack = format!("{title}\n{artists}\n{album}\n{path}");
    if !terms.iter().all(|term| haystack.contains(*term)) {
        return None;
    }

    Some(if title == keyword {
        0
    } else if title.starts_with(keyword) {
        1
    } else if title.contains(keyword) {
        2
    } else if artists.contains(keyword) {
        3
    } else if album.contains(keyword) {
        4
    } else {
        5
    })
}

fn limit_or_all(limit: usize) -> usize {
    if limit == 0 {
        usize::MAX
    } else {
        limit
    }
}

fn path_is_under(path: &Path, root: &Path) -> bool {
    path == root || path.starts_with(root)
}

fn index_version() -> u32 {
    INDEX_VERSION
}

#[cfg(unix)]
fn set_private_permissions(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .with_context(|| format!("设置文件权限失败: {}", path.display()))
}

#[cfg(not(unix))]
fn set_private_permissions(_path: &Path, _mode: u32) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间应有效")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "music-local-library-{}-{nonce}-{name}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("创建测试目录");
        path
    }

    fn metadata(title: &str, artist: &str, album: &str) -> AudioMetadata {
        AudioMetadata {
            title: title.to_string(),
            artists: vec![artist.to_string()],
            album: Some(album.to_string()),
            duration_secs: 180,
            ..AudioMetadata::default()
        }
    }

    #[test]
    fn scans_files_and_reuses_unchanged_entries() {
        let root = temp_dir("scan");
        let file = root.join("周杰伦 - 晴天.mp3");
        fs::write(&file, b"not-a-real-mp3").expect("写入测试文件");
        let mut library = LocalLibrary::new();

        let report = library.scan(&[root.clone()]).expect("首次扫描应成功");
        assert_eq!(report.scanned, 1);
        assert_eq!(report.added, 1);
        assert_eq!(library.len(), 1);
        assert_eq!(library.tracks()[0].title(), "晴天");
        assert_eq!(library.tracks()[0].display_artist(), "周杰伦");
        assert_eq!(library.tracks()[0].track.source, PlatformId::Local);

        let report = library.scan(&[root.clone()]).expect("二次扫描应成功");
        assert_eq!(report.unchanged, 1);
        assert_eq!(report.added, 0);
        assert_eq!(report.updated, 0);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn saved_library_round_trips_and_search_works() {
        let root = temp_dir("persist");
        let file = root.join("album/01 晴天.flac");
        fs::create_dir_all(file.parent().expect("父目录")).expect("创建子目录");
        fs::write(&file, b"x").expect("写入测试文件");

        let mut library = LocalLibrary::new();
        library.scan(&[root.clone()]).expect("扫描应成功");
        let index = root.join("library.json");
        library.save_to(&index).expect("保存索引应成功");

        let loaded = LocalLibrary::load(&index).expect("读取索引应成功");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded.index_path(), Some(index.as_path()));
        assert_eq!(loaded.search("晴天", 10).len(), 1);
        assert!(loaded.search("不存在的歌", 10).is_empty());
        assert_eq!(loaded.grouped_by_album().len(), 1);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn metadata_constructor_keeps_local_key_in_sync() {
        let path = PathBuf::from("/music/晴天.flac");
        let track = LocalTrack::new(
            path.clone(),
            FileStamp::default(),
            metadata("晴天", "周杰伦", "叶惠美"),
        );
        assert_eq!(track.track.source, PlatformId::Local);
        assert_eq!(track.track.source_id, path.to_string_lossy());
        assert_eq!(track.key(), format!("local:{}", path.to_string_lossy()));
    }

    #[test]
    fn missing_index_is_an_empty_library() {
        let root = temp_dir("missing");
        let index = root.join("does-not-exist.json");
        let library = LocalLibrary::load(&index).expect("缺失索引应返回空库");
        assert!(library.is_empty());
        assert_eq!(library.index_path(), Some(index.as_path()));
        let _ = fs::remove_dir_all(root);
    }
}
