//! 本地音乐库。
//!
//! 播放自己的音频文件，不涉及任何平台接口 —— 这是风险最低的一条路。
//!
//! 模块：
//! - scan          : 目录扫描与文件戳（增量更新基础）
//! - tag           : 音频标签解析（ID3 / FLAC / MP4 元数据）
//! - library       : 本地库索引与查询
//! - import_export : 播放列表导入导出（m3u8、纯文本）

pub mod import_export;
pub mod library;
pub mod scan;
pub mod tag;

pub use import_export::{
    export, import, resolve, ExportReport, ImportedPlaylist, PlaylistEntry, PlaylistFormat,
    ResolvedImport,
};
pub use library::{default_index_path, LocalLibrary, LocalTrack, ScanError, ScanReport};
pub use scan::{FileStamp, ScanOptions};
pub use tag::{AudioMetadata, CoverArt};
