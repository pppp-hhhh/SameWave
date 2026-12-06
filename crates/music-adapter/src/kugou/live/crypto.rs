//! 酷狗云歌单与账号接口的封装加密。
//!
//! 这里只实现协议形态；所有真实盐值、token、设备标识仍来自配置或会话。
//! `Debug` 不输出密钥与明文。

use super::config::{Edition, LiveConfig};
use super::register::{public_key_pem, public_key_pem_for};
use super::sign::md5_hex;
use super::ID;
use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use music_core::PlatformError;
use rand::Rng;
use rsa::pkcs8::DecodePublicKey;
use rsa::traits::PublicKeyParts;
use rsa::{BigUint, Pkcs1v15Encrypt, RsaPublicKey};
use serde_json::Value;

type Aes128CbcEnc = cbc::Encryptor<aes::Aes128>;
type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;

/// 云歌单请求用的随机 AES 材料。
pub struct CloudCipher {
    pub key: String,
    pub ciphertext: Vec<u8>,
    pub ciphertext_base64: String,
}

impl std::fmt::Debug for CloudCipher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CloudCipher")
            .field("key", &"<redacted>")
            .field("ciphertext_bytes", &self.ciphertext.len())
            .field("ciphertext", &"<redacted>")
            .finish()
    }
}

/// 云歌单 AES-CBC 加密：随机 6 位 key，MD5 前 16 字节作 key、后 16 字节作 IV。
pub fn cloud_encrypt(value: &Value) -> Result<CloudCipher, PlatformError> {
    let key = random_key();
    let digest = md5_hex(&key);
    let plaintext = value.to_string();
    let mut buffer = vec![0u8; plaintext.len() + 16];
    let ciphertext = Aes128CbcEnc::new(
        digest.as_bytes()[..16].into(),
        digest.as_bytes()[16..32].into(),
    )
    .encrypt_padded_b2b_mut::<Pkcs7>(plaintext.as_bytes(), &mut buffer)
    .map_err(|_| PlatformError::bad_response(ID, "酷狗云歌单请求加密失败"))?;
    Ok(CloudCipher {
        key,
        ciphertext: ciphertext.to_vec(),
        ciphertext_base64: BASE64.encode(ciphertext),
    })
}

/// 云歌单响应 AES 解密；兼容 JSON 与纯文本。
pub fn cloud_decrypt(ciphertext_base64: &str, key: &str) -> Result<Value, PlatformError> {
    let digest = md5_hex(key);
    let mut ciphertext = BASE64
        .decode(ciphertext_base64.trim())
        .map_err(|_| PlatformError::bad_response(ID, "酷狗云歌单响应不是合法 base64"))?;
    let plaintext = Aes128CbcDec::new(
        digest.as_bytes()[..16].into(),
        digest.as_bytes()[16..32].into(),
    )
    .decrypt_padded_mut::<Pkcs7>(&mut ciphertext)
    .map_err(|_| PlatformError::bad_response(ID, "酷狗云歌单响应解密失败"))?;
    let text = String::from_utf8_lossy(plaintext);
    serde_json::from_str(text.trim()).map_err(|error| {
        PlatformError::bad_response(ID, format!("酷狗云歌单响应不是 JSON: {error}"))
    })
}

/// 解密原始二进制响应；失败时保留明文 JSON。
pub fn cloud_decrypt_bytes(ciphertext: &[u8], key: &str) -> Result<Value, PlatformError> {
    let digest = md5_hex(key);
    let mut buffer = ciphertext.to_vec();
    if let Ok(plaintext) = Aes128CbcDec::new(
        digest.as_bytes()[..16].into(),
        digest.as_bytes()[16..32].into(),
    )
    .decrypt_padded_mut::<Pkcs7>(&mut buffer)
    {
        let text = String::from_utf8_lossy(plaintext);
        if let Ok(value) = serde_json::from_str(text.trim()) {
            return Ok(value);
        }
    }
    serde_json::from_slice(ciphertext).map_err(|_| {
        PlatformError::bad_response(ID, "酷狗云歌单响应既不是可解密的密文，也不是 JSON")
    })
}

/// 标准 PKCS#1 v1.5 RSA；用于云歌单的 `p` 字段。
pub fn rsa_encrypt(data: &Value, config: &LiveConfig) -> Result<String, PlatformError> {
    let public_key = RsaPublicKey::from_public_key_pem(public_key_pem(config))
        .map_err(|error| PlatformError::config(ID, format!("酷狗 RSA 公钥解析失败: {error}")))?;
    let mut rng = rand::thread_rng();
    let encrypted = public_key
        .encrypt(&mut rng, Pkcs1v15Encrypt, data.to_string().as_bytes())
        .map_err(|_| PlatformError::bad_response(ID, "酷狗 RSA 加密失败"))?;
    Ok(hex_upper(&encrypted))
}

/// 无填充 RSA。账号详情与设备登出使用这套协议：正文放在块首，尾部补零。
pub fn rsa_raw_encrypt(data: &str, config: &LiveConfig) -> Result<String, PlatformError> {
    rsa_raw_encrypt_pem(data, public_key_pem(config))
}

/// 无填充 RSA；登录接口使用登录侧的 Edition，而不是数据网关 Edition。
pub fn rsa_raw_encrypt_login(data: &str, edition: Edition) -> Result<String, PlatformError> {
    rsa_raw_encrypt_pem(data, public_key_pem_for(edition))
}

fn rsa_raw_encrypt_pem(data: &str, pem: &str) -> Result<String, PlatformError> {
    let public_key = RsaPublicKey::from_public_key_pem(pem)
        .map_err(|error| PlatformError::config(ID, format!("酷狗 RSA 公钥解析失败: {error}")))?;
    let size = public_key.size();
    let payload = data.as_bytes();
    if payload.len() > size {
        return Err(PlatformError::bad_response(ID, "酷狗 RSA 明文超过密钥长度"));
    }
    let mut block = vec![0u8; size];
    block[..payload.len()].copy_from_slice(payload);
    let message = BigUint::from_bytes_be(&block);
    let encrypted = message.modpow(public_key.e(), public_key.n());
    let bytes = encrypted.to_bytes_be();
    let mut output = vec![0u8; size.saturating_sub(bytes.len())];
    output.extend_from_slice(&bytes);
    Ok(hex_upper(&output))
}

/// 登录接口的 AES-CBC 十六进制封装。
///
/// 不传固定 key 时随机生成临时 key，并返回给调用方用于解密响应；
/// 传固定 key/iv 时按协议直接使用（登录 token 刷新使用这种方式）。
pub struct HexCipher {
    pub key: String,
    pub ciphertext: String,
}

impl std::fmt::Debug for HexCipher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HexCipher")
            .field("key", &"<redacted>")
            .field("ciphertext", &"<redacted>")
            .finish()
    }
}

pub fn aes_hex_encrypt(
    value: &Value,
    fixed_key: Option<&str>,
    fixed_iv: Option<&str>,
) -> Result<HexCipher, PlatformError> {
    let temp_key = if fixed_key.is_some() {
        fixed_key.unwrap_or_default().to_string()
    } else {
        random_key_16()
    };
    let (key, iv) = match (fixed_key, fixed_iv) {
        (Some(key), Some(iv)) => (key.as_bytes().to_vec(), iv.as_bytes().to_vec()),
        _ => {
            let digest = md5_hex(&temp_key);
            (
                digest.as_bytes()[..16].to_vec(),
                digest.as_bytes()[16..32].to_vec(),
            )
        }
    };
    let plaintext = value.to_string();
    let mut buffer = vec![0u8; plaintext.len() + 16];
    let ciphertext = Aes128CbcEnc::new(key.as_slice().into(), iv.as_slice().into())
        .encrypt_padded_b2b_mut::<Pkcs7>(plaintext.as_bytes(), &mut buffer)
        .map_err(|_| PlatformError::bad_response(ID, "酷狗登录请求加密失败"))?;
    Ok(HexCipher {
        key: temp_key,
        ciphertext: hex_upper(ciphertext),
    })
}

pub fn aes_hex_decrypt(ciphertext_hex: &str, temp_key: &str) -> Result<Value, PlatformError> {
    let digest = md5_hex(temp_key);
    let mut ciphertext = hex_decode(ciphertext_hex)
        .ok_or_else(|| PlatformError::bad_response(ID, "酷狗登录响应不是合法十六进制密文"))?;
    let plaintext = Aes128CbcDec::new(
        digest.as_bytes()[..16].into(),
        digest.as_bytes()[16..32].into(),
    )
    .decrypt_padded_mut::<Pkcs7>(&mut ciphertext)
    .map_err(|_| PlatformError::bad_response(ID, "酷狗登录响应解密失败"))?;
    let text = String::from_utf8_lossy(plaintext);
    Ok(serde_json::from_str(text.trim()).unwrap_or_else(|_| Value::String(text.to_string())))
}

fn hex_decode(value: &str) -> Option<Vec<u8>> {
    let value = value.trim();
    if value.len() % 2 != 0 {
        return None;
    }
    (0..value.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&value[index..index + 2], 16).ok())
        .collect()
}

fn hex_upper(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<String>()
        .to_uppercase()
}

fn random_key() -> String {
    const CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::thread_rng();
    (0..6)
        .map(|_| char::from(CHARSET[rng.gen_range(0..CHARSET.len())]))
        .collect()
}

fn random_key_16() -> String {
    const CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::thread_rng();
    (0..16)
        .map(|_| char::from(CHARSET[rng.gen_range(0..CHARSET.len())]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kugou::live::test_support::test_config;
    use serde_json::json;

    #[test]
    fn cloud_roundtrip() {
        let payload = json!({"listid": 1, "name": "测试"});
        let encrypted = cloud_encrypt(&payload).unwrap();
        let raw = cloud_decrypt(&encrypted.ciphertext_base64, &encrypted.key).unwrap();
        assert_eq!(raw, payload);
    }

    #[test]
    fn raw_rsa_output_is_key_sized() {
        let config = test_config("http://localhost", None);
        let encrypted = rsa_raw_encrypt("token", &config).unwrap();
        assert_eq!(encrypted.len(), 256);
    }
}
