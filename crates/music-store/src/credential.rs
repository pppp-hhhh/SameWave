//! 账号凭据的安全存储。
//!
//! 默认优先使用系统钥匙串；钥匙串不可用时回退到本机加密文件。明文文件必须
//! 由调用方显式授权，并在 `CredentialStore::warning()` 中始终给出告警。
//!
//! 本模块只保存平台登录所需字段，不保存整条原始 Cookie，也不会把字段值写入
//! `Debug`、日志或错误信息。

use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use anyhow::{bail, Context, Result};
use fs2::FileExt;
use music_core::{AccountSlot, PlatformId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::config_dir;

const BACKEND_FILE_VERSION: u8 = 1;
const INDEX_VERSION: u8 = 1;
const KEYCHAIN_SERVICE: &str = "samewave";
const KEYCHAIN_PROBE: &str = "__samewave_probe__";
const INDEX_FILE: &str = "credentials-index.json";
const LOCK_FILE: &str = "credentials.lock";
const ENCRYPTED_FILE: &str = "credentials.enc";
const ENCRYPTION_KEY_FILE: &str = "credentials.key";
const PLAINTEXT_FILE: &str = "credentials-plaintext.json";

const WARN_ENCRYPTED: &str =
    "系统钥匙串不可用，凭据已回退到本机加密文件；密钥与密文同目录，权限均为 0600";
const WARN_PLAINTEXT: &str = "明文凭据存储已由调用方显式启用；本机其他用户或备份可能读取该文件";

const NETEASE_FIELDS: &[&str] = &["MUSIC_U", "__csrf", "NMTID"];
const KUGOU_FIELDS: &[&str] = &[
    "token",
    "userid",
    "dfid",
    "mid",
    "uuid",
    "vip_token",
    "vip_type",
    "t1",
    "KUGOU_API_GUID",
    "KUGOU_API_MAC",
    "KUGOU_API_DEV",
];
const QQ_FIELDS: &[&str] = &[
    "uin",
    "p_uin",
    "qqmusic_uin",
    "wxuin",
    "pt2gguin",
    "qm_keyst",
    "qqmusic_key",
    "musickey",
    "skey",
    "p_skey",
    "guid",
    "euin",
    "tmeLoginType",
    "tme_login_type",
    "login_type",
    "musicid",
    "str_musicid",
    "openid",
    "unionid",
    "refresh_token",
    "refresh_key",
    "access_token",
    "expired_at",
    "expires_at",
];

/// 实际选中的凭据后端。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialBackend {
    Keychain,
    EncryptedFile,
    Plaintext,
}

impl CredentialBackend {
    pub fn is_secure(self) -> bool {
        !matches!(self, CredentialBackend::Plaintext)
    }
}

/// 调用方对后端的选择。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CredentialBackendPreference {
    #[default]
    Auto,
    Keychain,
    EncryptedFile,
    Plaintext,
}

/// 凭据存储选项。
#[derive(Debug, Clone)]
pub struct CredentialStoreOptions {
    /// 默认使用配置目录下的 `credentials/`。
    pub root: Option<PathBuf>,
    pub backend: CredentialBackendPreference,
    /// 选择明文后端或自动降级到明文前必须显式置为 `true`。
    pub allow_plaintext: bool,
}

impl Default for CredentialStoreOptions {
    fn default() -> Self {
        Self {
            root: None,
            backend: CredentialBackendPreference::Auto,
            allow_plaintext: false,
        }
    }
}

/// 一条账号凭据。一个槽位对应一个账号，不混存同一平台的多份登录态。
#[derive(Clone, Serialize, Deserialize)]
pub struct StoredCredential {
    pub slot: AccountSlot,
    pub fields: BTreeMap<String, String>,
    #[serde(default = "now_ms")]
    pub updated_at_ms: u64,
    #[serde(default)]
    pub expired: bool,
}

impl StoredCredential {
    pub fn new(slot: AccountSlot, fields: BTreeMap<String, String>) -> Self {
        Self {
            slot,
            fields,
            updated_at_ms: now_ms(),
            expired: false,
        }
    }

    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields.get(name).map(String::as_str)
    }
}

impl std::fmt::Debug for StoredCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredCredential")
            .field("slot", &self.slot)
            .field("fields", &self.fields.keys().collect::<Vec<_>>())
            .field("updated_at_ms", &self.updated_at_ms)
            .field("expired", &self.expired)
            .finish()
    }
}

/// 凭据存储句柄。
pub struct CredentialStore {
    root: PathBuf,
    index_path: PathBuf,
    lock_path: PathBuf,
    backend: SecretBackend,
    backend_kind: CredentialBackend,
    warning: Option<&'static str>,
}

impl std::fmt::Debug for CredentialStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CredentialStore")
            .field("root", &self.root)
            .field("backend", &self.backend_kind)
            .field("warning", &self.warning)
            .finish()
    }
}

impl CredentialStore {
    /// 默认根目录为配置目录下的 `credentials/`。
    pub fn open() -> Result<Self> {
        Self::open_with_options(CredentialStoreOptions::default())
    }

    pub fn open_with_options(options: CredentialStoreOptions) -> Result<Self> {
        let root = options
            .root
            .or_else(|| config_dir().map(|dir| dir.join("credentials")))
            .context("无法确定凭据目录")?;
        fs::create_dir_all(&root)
            .with_context(|| format!("创建凭据目录失败: {}", root.display()))?;
        set_private_permissions(&root, 0o700)?;

        let (backend, backend_kind, warning) = match options.backend {
            CredentialBackendPreference::Keychain => {
                if !keychain_available() {
                    bail!("系统钥匙串不可用；未自动降级，请显式选择加密文件或明文后端");
                }
                (
                    SecretBackend::Keychain(KeychainBackend),
                    CredentialBackend::Keychain,
                    None,
                )
            }
            CredentialBackendPreference::EncryptedFile => (
                SecretBackend::Encrypted(EncryptedFileBackend::open(&root)?),
                CredentialBackend::EncryptedFile,
                Some(WARN_ENCRYPTED),
            ),
            CredentialBackendPreference::Plaintext => {
                if !options.allow_plaintext {
                    bail!("明文凭据存储未获显式授权");
                }
                (
                    SecretBackend::Plaintext(PlaintextBackend::new(root.join(PLAINTEXT_FILE))),
                    CredentialBackend::Plaintext,
                    Some(WARN_PLAINTEXT),
                )
            }
            CredentialBackendPreference::Auto => {
                if keychain_available() {
                    (
                        SecretBackend::Keychain(KeychainBackend),
                        CredentialBackend::Keychain,
                        None,
                    )
                } else {
                    match EncryptedFileBackend::open(&root) {
                        Ok(backend) => (
                            SecretBackend::Encrypted(backend),
                            CredentialBackend::EncryptedFile,
                            Some(WARN_ENCRYPTED),
                        ),
                        Err(error) if options.allow_plaintext => {
                            tracing::warn!("加密凭据文件不可用，按显式授权降级到明文: {error:#}");
                            (
                                SecretBackend::Plaintext(PlaintextBackend::new(
                                    root.join(PLAINTEXT_FILE),
                                )),
                                CredentialBackend::Plaintext,
                                Some(WARN_PLAINTEXT),
                            )
                        }
                        Err(error) => return Err(error),
                    }
                }
            }
        };

        Ok(Self {
            index_path: root.join(INDEX_FILE),
            lock_path: root.join(LOCK_FILE),
            root,
            backend,
            backend_kind,
            warning,
        })
    }

    pub fn backend(&self) -> CredentialBackend {
        self.backend_kind
    }

    pub fn warning(&self) -> Option<&'static str> {
        self.warning
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 保存或覆盖一个槽位的凭据。
    pub fn save(&self, credential: &StoredCredential) -> Result<()> {
        validate(credential)?;
        self.with_lock(|| self.save_locked(credential))
    }

    /// 读取一个槽位的凭据；不存在时返回 `None`。
    pub fn load(&self, slot: &AccountSlot) -> Result<Option<StoredCredential>> {
        self.with_lock(|| self.backend.load(&key_of(slot)))
    }

    /// 查询某个平台已保存的槽位。索引不含任何凭据字段值。
    pub fn list(&self, platform: PlatformId) -> Result<Vec<AccountSlot>> {
        self.with_lock(|| {
            let index = self.load_index()?;
            Ok(index
                .slots
                .values()
                .filter(|slot| slot.platform == platform)
                .cloned()
                .collect())
        })
    }

    pub fn list_all(&self) -> Result<Vec<AccountSlot>> {
        self.with_lock(|| {
            let index = self.load_index()?;
            Ok(index.slots.values().cloned().collect())
        })
    }

    /// 只更新失效标记，不自动删除凭据。
    pub fn mark_expired(&self, slot: &AccountSlot, expired: bool) -> Result<()> {
        self.with_lock(|| {
            let key = key_of(slot);
            let mut credential = self
                .backend
                .load(&key)?
                .with_context(|| format!("没有找到槽位 {} 的凭据", slot.slot_id))?;
            credential.expired = expired;
            credential.updated_at_ms = now_ms();
            self.save_locked(&credential)
        })
    }

    /// 删除一个槽位；不存在时视为成功。
    pub fn remove(&self, slot: &AccountSlot) -> Result<()> {
        self.with_lock(|| self.remove_locked(&key_of(slot)))?;
        Ok(())
    }

    pub fn clear_platform(&self, platform: PlatformId) -> Result<usize> {
        self.with_lock(|| {
            let index = self.load_index()?;
            let keys: Vec<String> = index
                .slots
                .values()
                .filter(|slot| slot.platform == platform)
                .map(key_of)
                .collect();
            let count = keys.len();
            for key in keys {
                self.remove_locked(&key)?;
            }
            Ok(count)
        })
    }

    pub fn clear_all(&self) -> Result<usize> {
        self.with_lock(|| {
            let index = self.load_index()?;
            let keys: Vec<String> = index.slots.values().map(key_of).collect();
            let count = keys.len();
            for key in keys {
                self.remove_locked(&key)?;
            }
            Ok(count)
        })
    }

    fn save_locked(&self, credential: &StoredCredential) -> Result<()> {
        validate(credential)?;
        self.backend.save(&key_of(&credential.slot), credential)?;
        let mut index = self.load_index()?;
        index
            .slots
            .insert(key_of(&credential.slot), credential.slot.clone());
        self.save_index(&index)
    }

    fn remove_locked(&self, key: &str) -> Result<()> {
        self.backend.delete(key)?;
        let mut index = self.load_index()?;
        index.slots.remove(key);
        self.save_index(&index)
    }

    fn load_index(&self) -> Result<CredentialIndex> {
        let bytes = match fs::read(&self.index_path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(CredentialIndex::default());
            }
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("读取凭据索引失败: {}", self.index_path.display()));
            }
        };
        let index: CredentialIndex = serde_json::from_slice(&bytes)
            .with_context(|| format!("解析凭据索引失败: {}", self.index_path.display()))?;
        if index.version > INDEX_VERSION {
            bail!(
                "凭据索引版本 {} 高于当前支持版本 {INDEX_VERSION}",
                index.version
            );
        }
        Ok(index)
    }

    fn save_index(&self, index: &CredentialIndex) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(index)?;
        atomic_write(&self.index_path, &bytes, 0o600)
    }

    fn with_lock<T>(&self, operation: impl FnOnce() -> Result<T>) -> Result<T> {
        fs::create_dir_all(&self.root)
            .with_context(|| format!("创建凭据目录失败: {}", self.root.display()))?;
        let lock_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.lock_path)
            .with_context(|| format!("打开凭据锁失败: {}", self.lock_path.display()))?;
        set_private_permissions(&self.lock_path, 0o600)?;
        lock_file
            .lock_exclusive()
            .with_context(|| format!("锁定凭据失败: {}", self.lock_path.display()))?;
        let result = operation();
        let unlock = lock_file
            .unlock()
            .with_context(|| format!("释放凭据锁失败: {}", self.lock_path.display()));
        match (result, unlock) {
            (Err(error), _) => Err(error),
            (Ok(_), Err(error)) => Err(error),
            (Ok(value), Ok(())) => Ok(value),
        }
    }
}

/// 平台允许持久化的字段名。调用方不得自行扩展成整条 Cookie。
pub fn known_fields(platform: PlatformId) -> &'static [&'static str] {
    match platform {
        PlatformId::Netease => NETEASE_FIELDS,
        PlatformId::Kugou => KUGOU_FIELDS,
        PlatformId::QQ => QQ_FIELDS,
        PlatformId::Local => &[],
    }
}

fn validate(credential: &StoredCredential) -> Result<()> {
    let slot = &credential.slot;
    if slot.platform == PlatformId::Local {
        bail!("本地音乐不需要账号凭据");
    }
    if slot.slot_id.trim().is_empty() {
        bail!("账号槽位 id 不能为空");
    }
    if slot.method_id.trim().is_empty() {
        bail!("登录方式 id 不能为空");
    }
    if credential.fields.is_empty() {
        bail!("凭据字段不能为空");
    }

    let known = known_fields(slot.platform);
    let mut total_bytes = 0usize;
    for (name, value) in &credential.fields {
        if !known.contains(&name.as_str()) {
            bail!("字段 {name} 不属于 {} 的必要凭据字段", slot.platform);
        }
        if value.trim().is_empty() {
            bail!("凭据字段 {name} 为空");
        }
        total_bytes += name.len() + value.len();
    }
    if total_bytes > 32 * 1024 {
        bail!("凭据字段总长度过大；请只保存必要字段");
    }

    match slot.platform {
        PlatformId::Netease if !credential.fields.contains_key("MUSIC_U") => {
            bail!("网易云凭据缺少 MUSIC_U")
        }
        PlatformId::Kugou if !credential.fields.contains_key("token") => {
            bail!("酷狗凭据缺少 token")
        }
        PlatformId::QQ
            if !credential.fields.contains_key("uin")
                || !(credential.fields.contains_key("qm_keyst")
                    || credential.fields.contains_key("qqmusic_key")
                    || credential.fields.contains_key("musickey")
                    || credential.fields.contains_key("skey")) =>
        {
            bail!("QQ 凭据缺少 uin 或音乐票据")
        }
        _ => {}
    }
    Ok(())
}

fn key_of(slot: &AccountSlot) -> String {
    account_name(slot)
}

fn account_name(slot: &AccountSlot) -> String {
    format!("{}:{}", slot.platform.as_str(), slot.slot_id)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CredentialIndex {
    #[serde(default = "index_version")]
    version: u8,
    #[serde(default)]
    slots: BTreeMap<String, AccountSlot>,
}

impl Default for CredentialIndex {
    fn default() -> Self {
        Self {
            version: INDEX_VERSION,
            slots: BTreeMap::new(),
        }
    }
}

fn index_version() -> u8 {
    INDEX_VERSION
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CredentialFile {
    #[serde(default = "backend_version")]
    version: u8,
    #[serde(default)]
    records: BTreeMap<String, StoredCredential>,
}

impl Default for CredentialFile {
    fn default() -> Self {
        Self {
            version: BACKEND_FILE_VERSION,
            records: BTreeMap::new(),
        }
    }
}

fn backend_version() -> u8 {
    BACKEND_FILE_VERSION
}

enum SecretBackend {
    Keychain(KeychainBackend),
    Encrypted(EncryptedFileBackend),
    Plaintext(PlaintextBackend),
}

impl SecretBackend {
    fn load(&self, key: &str) -> Result<Option<StoredCredential>> {
        match self {
            Self::Keychain(backend) => backend.load(key),
            Self::Encrypted(backend) => backend.load(key),
            Self::Plaintext(backend) => backend.load(key),
        }
    }

    fn save(&self, key: &str, credential: &StoredCredential) -> Result<()> {
        match self {
            Self::Keychain(backend) => backend.save(key, credential),
            Self::Encrypted(backend) => backend.save(key, credential),
            Self::Plaintext(backend) => backend.save(key, credential),
        }
    }

    fn delete(&self, key: &str) -> Result<()> {
        match self {
            Self::Keychain(backend) => backend.delete(key),
            Self::Encrypted(backend) => backend.delete(key),
            Self::Plaintext(backend) => backend.delete(key),
        }
    }
}

struct PlaintextBackend {
    path: PathBuf,
}

impl PlaintextBackend {
    fn new(path: PathBuf) -> Self {
        Self { path }
    }

    fn load(&self, key: &str) -> Result<Option<StoredCredential>> {
        file_load(&self.path, key)
    }

    fn save(&self, key: &str, credential: &StoredCredential) -> Result<()> {
        file_save(&self.path, key, credential)
    }

    fn delete(&self, key: &str) -> Result<()> {
        file_delete(&self.path, key)
    }
}

struct EncryptedFileBackend {
    path: PathBuf,
    key: [u8; 32],
}

impl EncryptedFileBackend {
    fn open(root: &Path) -> Result<Self> {
        let path = root.join(ENCRYPTED_FILE);
        let key_path = root.join(ENCRYPTION_KEY_FILE);
        let key = load_or_create_key(&key_path)?;
        Ok(Self { path, key })
    }

    fn load(&self, key: &str) -> Result<Option<StoredCredential>> {
        let Some(file) = self.read_file()? else {
            return Ok(None);
        };
        Ok(file.records.get(key).cloned())
    }

    fn save(&self, key: &str, credential: &StoredCredential) -> Result<()> {
        let mut file = self.read_file()?.unwrap_or_default();
        file.records.insert(key.to_string(), credential.clone());
        self.write_file(&file)
    }

    fn delete(&self, key: &str) -> Result<()> {
        let Some(mut file) = self.read_file()? else {
            return Ok(());
        };
        if file.records.remove(key).is_none() {
            return Ok(());
        }
        self.write_file(&file)
    }

    fn read_file(&self) -> Result<Option<CredentialFile>> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("读取加密凭据失败: {}", self.path.display()));
            }
        };
        if bytes.len() < 13 || bytes[0] != BACKEND_FILE_VERSION {
            bail!("加密凭据文件版本或长度无效");
        }

        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.key));
        let nonce = Nonce::from_slice(&bytes[1..13]);
        let plaintext = cipher
            .decrypt(nonce, &bytes[13..])
            .map_err(|_| anyhow::anyhow!("解密凭据文件失败；密钥可能不匹配或文件已损坏"))?;
        let file: CredentialFile =
            serde_json::from_slice(&plaintext).context("解析解密后的凭据失败")?;
        if file.version > BACKEND_FILE_VERSION {
            bail!(
                "加密凭据数据版本 {} 高于当前支持版本 {BACKEND_FILE_VERSION}",
                file.version
            );
        }
        Ok(Some(file))
    }

    fn write_file(&self, file: &CredentialFile) -> Result<()> {
        let plaintext = serde_json::to_vec(file)?;
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.key));
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let ciphertext = cipher
            .encrypt(&nonce, plaintext.as_slice())
            .map_err(|_| anyhow::anyhow!("加密凭据文件失败"))?;
        let mut bytes = Vec::with_capacity(1 + 12 + ciphertext.len());
        bytes.push(BACKEND_FILE_VERSION);
        bytes.extend_from_slice(nonce.as_slice());
        bytes.extend_from_slice(&ciphertext);
        atomic_write(&self.path, &bytes, 0o600)
    }
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn keychain_available() -> bool {
    let Ok(entry) = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_PROBE) else {
        return false;
    };
    matches!(entry.get_password(), Ok(_) | Err(keyring::Error::NoEntry))
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn keychain_available() -> bool {
    false
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
struct KeychainBackend;

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
impl KeychainBackend {
    fn entry(&self, key: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(KEYCHAIN_SERVICE, key).context("打开系统钥匙串失败")
    }

    fn load(&self, key: &str) -> Result<Option<StoredCredential>> {
        let entry = self.entry(key)?;
        match entry.get_password() {
            Ok(value) => Ok(Some(
                serde_json::from_str(&value).context("解析钥匙串凭据失败")?,
            )),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(error).context("读取系统钥匙串失败"),
        }
    }

    fn save(&self, key: &str, credential: &StoredCredential) -> Result<()> {
        let value = serde_json::to_string(credential)?;
        self.entry(key)?
            .set_password(&value)
            .context("写入系统钥匙串失败")
    }

    fn delete(&self, key: &str) -> Result<()> {
        match self.entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(error).context("删除系统钥匙串条目失败"),
        }
    }
}

fn file_load(path: &Path, key: &str) -> Result<Option<StoredCredential>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| format!("读取凭据文件失败: {}", path.display()));
        }
    };
    let file: CredentialFile = serde_json::from_slice(&bytes)
        .with_context(|| format!("解析凭据文件失败: {}", path.display()))?;
    if file.version > BACKEND_FILE_VERSION {
        bail!(
            "凭据数据版本 {} 高于当前支持版本 {BACKEND_FILE_VERSION}",
            file.version
        );
    }
    Ok(file.records.get(key).cloned())
}

fn file_save(path: &Path, key: &str, credential: &StoredCredential) -> Result<()> {
    let mut file = match fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<CredentialFile>(&bytes)
            .with_context(|| format!("解析凭据文件失败: {}", path.display()))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => CredentialFile::default(),
        Err(error) => {
            return Err(error).with_context(|| format!("读取凭据文件失败: {}", path.display()));
        }
    };
    if file.version > BACKEND_FILE_VERSION {
        bail!(
            "凭据数据版本 {} 高于当前支持版本 {BACKEND_FILE_VERSION}",
            file.version
        );
    }
    file.records.insert(key.to_string(), credential.clone());
    let bytes = serde_json::to_vec_pretty(&file)?;
    atomic_write(path, &bytes, 0o600)
}

fn file_delete(path: &Path, key: &str) -> Result<()> {
    let mut file = match fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<CredentialFile>(&bytes)
            .with_context(|| format!("解析凭据文件失败: {}", path.display()))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(error).with_context(|| format!("读取凭据文件失败: {}", path.display()));
        }
    };
    if file.records.remove(key).is_none() {
        return Ok(());
    }
    let bytes = serde_json::to_vec_pretty(&file)?;
    atomic_write(path, &bytes, 0o600)
}

fn load_or_create_key(path: &Path) -> Result<[u8; 32]> {
    match fs::read(path) {
        Ok(bytes) => {
            if bytes.len() != 32 {
                bail!("加密密钥长度无效");
            }
            let mut key = [0u8; 32];
            key.copy_from_slice(&bytes);
            Ok(key)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let key = Aes256Gcm::generate_key(&mut OsRng);
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(path) {
                Ok(mut file) => {
                    file.write_all(key.as_slice())
                        .with_context(|| format!("写入加密密钥失败: {}", path.display()))?;
                    let mut result = [0u8; 32];
                    result.copy_from_slice(key.as_slice());
                    Ok(result)
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    load_or_create_key(path)
                }
                Err(error) => {
                    Err(error).with_context(|| format!("创建加密密钥失败: {}", path.display()))
                }
            }
        }
        Err(error) => Err(error).with_context(|| format!("读取加密密钥失败: {}", path.display())),
    }
}

fn atomic_write(path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    let Some(parent) = path.parent() else {
        bail!("凭据路径缺少父目录: {}", path.display());
    };
    fs::create_dir_all(parent)
        .with_context(|| format!("创建凭据目录失败: {}", parent.display()))?;
    let temp = path.with_extension("tmp");
    fs::write(&temp, bytes).with_context(|| format!("写入临时凭据失败: {}", temp.display()))?;
    set_private_permissions(&temp, mode)?;
    let _ = fs::remove_file(path);
    fs::rename(&temp, path).with_context(|| format!("替换凭据失败: {}", path.display()))?;
    Ok(())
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

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间应有效")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "music-store-credential-{tag}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("临时目录应可创建");
        path
    }

    fn slot(platform: PlatformId, slot_id: &str) -> AccountSlot {
        AccountSlot {
            slot_id: slot_id.into(),
            platform,
            method_id: "web-cookie".into(),
            label: "测试账号".into(),
            active: true,
        }
    }

    fn netease(secret: &str) -> StoredCredential {
        StoredCredential::new(
            slot(PlatformId::Netease, "default"),
            BTreeMap::from([
                ("MUSIC_U".into(), secret.into()),
                ("__csrf".into(), "csrf-secret".into()),
            ]),
        )
    }

    fn encrypted_store(dir: &Path) -> CredentialStore {
        CredentialStore::open_with_options(CredentialStoreOptions {
            root: Some(dir.to_path_buf()),
            backend: CredentialBackendPreference::EncryptedFile,
            allow_plaintext: false,
        })
        .expect("加密后端应可初始化")
    }

    #[test]
    fn encrypted_backend_round_trips_and_lists_slots() {
        let dir = temp_dir("roundtrip");
        let store = encrypted_store(&dir);
        assert_eq!(store.backend(), CredentialBackend::EncryptedFile);
        assert!(store.warning().is_some());

        let credential = netease("music-u-secret");
        store.save(&credential).expect("应保存凭据");
        let loaded = store
            .load(&credential.slot)
            .expect("应读取凭据")
            .expect("凭据应存在");
        assert_eq!(loaded.field("MUSIC_U"), Some("music-u-secret"));
        assert_eq!(
            store.list(PlatformId::Netease).expect("应列出槽位").len(),
            1
        );

        let bytes = fs::read(dir.join(ENCRYPTED_FILE)).expect("应读取密文");
        assert!(!bytes
            .windows("music-u-secret".len())
            .any(|window| window == b"music-u-secret"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn mark_expired_keeps_the_credential() {
        let dir = temp_dir("expired");
        let store = encrypted_store(&dir);
        let credential = netease("secret");
        store.save(&credential).expect("应保存");
        store
            .mark_expired(&credential.slot, true)
            .expect("应标记失效");
        let loaded = store
            .load(&credential.slot)
            .expect("应读取")
            .expect("凭据不应被删除");
        assert!(loaded.expired);
        assert_eq!(loaded.field("MUSIC_U"), Some("secret"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn remove_and_clear_platform_update_index() {
        let dir = temp_dir("remove");
        let store = encrypted_store(&dir);
        let first = netease("one");
        let mut second = first.clone();
        second.slot = slot(PlatformId::QQ, "second");
        second.fields = BTreeMap::from([
            ("uin".into(), "123".into()),
            ("qm_keyst".into(), "key".into()),
        ]);
        store.save(&first).expect("应保存第一个");
        store.save(&second).expect("应保存第二个");

        store.remove(&first.slot).expect("应删除第一个");
        assert!(store.load(&first.slot).expect("应读取").is_none());
        assert_eq!(store.list_all().expect("应列出").len(), 1);
        assert_eq!(store.clear_platform(PlatformId::QQ).expect("应清空 QQ"), 1);
        assert!(store.list_all().expect("应列出").is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_raw_cookie_and_unknown_fields() {
        let mut credential = netease("secret");
        credential
            .fields
            .insert("Cookie".into(), "MUSIC_U=abc; __csrf=def".into());
        let error = validate(&credential).expect_err("原始 Cookie 应被拒绝");
        assert!(error.to_string().contains("不属于"));

        let credential = StoredCredential::new(
            slot(PlatformId::Netease, "default"),
            BTreeMap::from([("unknown".into(), "value".into())]),
        );
        assert!(validate(&credential).is_err());
    }

    #[test]
    fn required_fields_are_platform_specific() {
        let netease = StoredCredential::new(
            slot(PlatformId::Netease, "default"),
            BTreeMap::from([("__csrf".into(), "csrf".into())]),
        );
        assert!(validate(&netease).is_err());

        let kugou = StoredCredential::new(
            slot(PlatformId::Kugou, "default"),
            BTreeMap::from([("userid".into(), "123".into())]),
        );
        assert!(validate(&kugou).is_err());

        let qq = StoredCredential::new(
            slot(PlatformId::QQ, "default"),
            BTreeMap::from([("uin".into(), "123".into())]),
        );
        assert!(validate(&qq).is_err());
    }

    #[test]
    fn plaintext_requires_explicit_authorization() {
        let dir = temp_dir("plaintext");
        let error = CredentialStore::open_with_options(CredentialStoreOptions {
            root: Some(dir.clone()),
            backend: CredentialBackendPreference::Plaintext,
            allow_plaintext: false,
        })
        .expect_err("未授权时不应打开明文后端");
        assert!(error.to_string().contains("未获显式授权"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn debug_redacts_field_values() {
        let credential = netease("very-secret");
        let text = format!("{credential:?}");
        assert!(!text.contains("very-secret"));
        assert!(!text.contains("csrf-secret"));
        assert!(text.contains("MUSIC_U"));
    }

    #[cfg(unix)]
    #[test]
    fn credential_files_are_private() {
        use std::os::unix::fs::PermissionsExt;

        let dir = temp_dir("permissions");
        let store = encrypted_store(&dir);
        store.save(&netease("secret")).expect("应保存");
        for name in [ENCRYPTED_FILE, ENCRYPTION_KEY_FILE, INDEX_FILE, LOCK_FILE] {
            let mode = fs::metadata(dir.join(name))
                .expect("读取元数据")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "{name} 权限应为 0600");
        }
        let _ = fs::remove_dir_all(dir);
    }
}
