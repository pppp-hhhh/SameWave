//! 酷狗设备注册。
//!
//! 扫码 token 是账号凭据；取流接口还要求设备通过酷狗的设备注册。
//! 本模块只调用官方设备注册接口换取 `dfid`，不伪造 SSA 通过结果，也不
//! 修改风控响应。注册成功后把 `dfid` 合并回登录会话文件。

use super::client::KugouClient;
use super::config::{load_session, save_session, Edition, LiveConfig, StoredSession};
use super::sign::md5_hex;
use super::ID;
use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use music_core::PlatformError;
use rand::Rng;
use rsa::pkcs8::DecodePublicKey;
use rsa::{Pkcs1v15Encrypt, RsaPublicKey};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const REGISTER_BASE_URL: &str = "https://userservice.kugou.com";
pub const ENDPOINT_REGISTER_DEV: &str = "/risk/v3/r_register_dev";

pub(crate) const STANDARD_PUBLIC_KEY: &str = "-----BEGIN PUBLIC KEY-----\n\
MIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQDIAG7QOELSYoIJvTFJhMpe1s/g\n\
bjDJX51HBNnEl5HXqTW6lQ7LC8jr9fWZTwusknp+sVGzwd40MwP6U5yDE27M/X1+\n\
UR4tvOGOqp94TJtQ1EPnWGWXngpeIW5GxoQGao1rmYWAu6oi1z9XkChrsUdC6DJE\n\
5E221wf/4WLFxwAtRQIDAQAB\n\
-----END PUBLIC KEY-----";
pub(crate) const LITE_PUBLIC_KEY: &str = "-----BEGIN PUBLIC KEY-----\n\
MIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQDECi0Np2UR87scwrvTr72L6oO0\n\
1rBbbBPriSDFPxr3Z5syug0O24QyQO8bg27+0+4kBzTBTBOZ/WWU0WryL1JSXRTX\n\
LgFVxtzIY41Pe7lPOgsfTCn5kZcvKhYKJesKnnJDNr5/abvTGf+rHG3YRwsCHcQ0\n\
8/q6ifSioBszvb3QiwIDAQAB\n\
-----END PUBLIC KEY-----";

type Aes128CbcEnc = cbc::Encryptor<aes::Aes128>;
type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;

/// 设备注册结果。`Debug` 不输出完整 dfid。
pub struct RegisterReport {
    pub dfid: String,
}

impl RegisterReport {
    /// 用于 CLI 展示的脱敏 dfid。
    pub fn masked_dfid(&self) -> String {
        mask_secret(&self.dfid)
    }
}

impl std::fmt::Debug for RegisterReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RegisterReport")
            .field("dfid", &mask_secret(&self.dfid))
            .finish()
    }
}

/// 为当前登录会话注册设备，并把新 `dfid` 写回会话文件。
pub async fn register_device() -> Result<RegisterReport, PlatformError> {
    let config = LiveConfig::from_env()
        .map_err(|error| PlatformError::config(ID, format!("酷狗设备注册配置不完整: {error}")))?;
    register_device_with(&config).await
}

async fn register_device_with(config: &LiveConfig) -> Result<RegisterReport, PlatformError> {
    if config
        .token
        .as_deref()
        .map_or(true, |token| token.trim().is_empty())
    {
        return Err(PlatformError::Unauthorized { platform: ID });
    }
    if config.sign_salt.trim().is_empty() {
        return Err(PlatformError::config(
            ID,
            "设备注册需要网关签名材料，请先运行 `music kugou-salt sync`",
        ));
    }
    let client = KugouClient::new(config)?;
    let (aes_key, ciphertext) = aes_encrypt(&device_payload(config))?;
    let p = rsa_encrypt(&aes_key, config)?;
    let params = BTreeMap::from([
        ("part".to_string(), "1".to_string()),
        ("platid".to_string(), "1".to_string()),
        ("p".to_string(), p),
    ]);
    let bytes = client
        .post_raw_at(
            REGISTER_BASE_URL,
            ENDPOINT_REGISTER_DEV,
            params,
            ciphertext.as_bytes(),
            "application/x-www-form-urlencoded",
            None,
        )
        .await?;
    let plaintext = decode_register_payload(&bytes, &aes_key)?;
    let value: Value = serde_json::from_slice(&plaintext)
        .map_err(|_| PlatformError::bad_response(ID, "设备注册响应不是合法 JSON"))?;
    tracing::debug!(
        status = ?value.get("status"),
        data_keys = ?value
            .get("data")
            .and_then(|data| data.as_object())
            .map(|map| map.keys().cloned().collect::<Vec<_>>()),
        "酷狗设备注册响应"
    );
    let dfid = parse_register_response(&value)?;
    save_dfid(config, &dfid)?;
    Ok(RegisterReport { dfid })
}

fn decode_register_payload(bytes: &[u8], key: &str) -> Result<Vec<u8>, PlatformError> {
    if let Ok(plaintext) = aes_decrypt(bytes, key) {
        return Ok(plaintext);
    }
    if let Ok(decoded) = BASE64.decode(bytes) {
        if let Ok(plaintext) = aes_decrypt(&decoded, key) {
            return Ok(plaintext);
        }
    }
    // 风控或参数错误时服务端可能直接返回明文 JSON；保留原始响应便于报错。
    if serde_json::from_slice::<Value>(bytes).is_ok() {
        return Ok(bytes.to_vec());
    }
    Err(PlatformError::bad_response(ID, "设备注册响应解密失败"))
}

fn parse_register_response(value: &Value) -> Result<String, PlatformError> {
    let status = value.get("status").and_then(super::client::value_i64);
    if status != Some(1) {
        let code = value
            .get("error_code")
            .or_else(|| value.get("errcode"))
            .and_then(super::client::value_i64)
            .unwrap_or(0);
        let message = value
            .get("error")
            .or_else(|| value.get("error_msg"))
            .or_else(|| value.get("msg"))
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty())
            .unwrap_or("未知错误");
        let status_text = value
            .get("status")
            .map(Value::to_string)
            .unwrap_or_else(|| "null".into());
        return Err(PlatformError::bad_response(
            ID,
            format!("设备注册失败（status={status_text} error_code={code}: {message}）"),
        ));
    }

    value
        .get("data")
        .and_then(|data| data.get("dfid"))
        .and_then(Value::as_str)
        .filter(|dfid| !dfid.trim().is_empty())
        .map(str::to_string)
        .ok_or_else(|| PlatformError::bad_response(ID, "设备注册响应缺少 dfid"))
}

fn save_dfid(config: &LiveConfig, dfid: &str) -> Result<(), PlatformError> {
    let mut session = load_session().unwrap_or_else(|| StoredSession {
        token: config.token.clone().unwrap_or_default(),
        userid: config.userid.clone(),
        nickname: config.nickname.clone(),
        vip_token: config.vip_token.clone(),
        vip_type: config.vip_type.clone(),
        dfid: None,
        mid: Some(config.device.mid.clone()),
        uuid: Some(config.device.uuid.clone()),
    });
    session.dfid = Some(dfid.to_string());
    save_session(&session).map_err(|error| {
        PlatformError::bad_response(ID, format!("设备已注册，但会话保存失败: {error}"))
    })
}

fn device_payload(config: &LiveConfig) -> Value {
    let uuid = {
        let value = config.device.uuid.trim();
        if value.is_empty() || value == "-" {
            config.device.mid.as_str()
        } else {
            value
        }
    };
    json!({
        "availableRamSize": 4_983_533_568u64,
        "availableRomSize": 48_114_719u64,
        "availableSDSize": 48_114_717u64,
        "basebandVer": "",
        "batteryLevel": 100,
        "batteryStatus": 3,
        "brand": "Redmi",
        "buildSerial": "unknown",
        "device": "marble",
        "imei": uuid,
        "imsi": "",
        "manufacturer": "Xiaomi",
        "uuid": uuid,
        "accelerometer": false,
        "accelerometerValue": "",
        "gravity": false,
        "gravityValue": "",
        "gyroscope": false,
        "gyroscopeValue": "",
        "light": false,
        "lightValue": "",
        "magnetic": false,
        "magneticValue": "",
        "orientation": false,
        "orientationValue": "",
        "pressure": false,
        "pressureValue": "",
        "step_counter": false,
        "step_counterValue": "",
        "temperature": false,
        "temperatureValue": "",
    })
}

fn aes_encrypt(payload: &Value) -> Result<(String, String), PlatformError> {
    let key: String = {
        const CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
        let mut rng = rand::thread_rng();
        (0..6)
            .map(|_| char::from(CHARSET[rng.gen_range(0..CHARSET.len())]))
            .collect()
    };
    let digest = md5_hex(&key);
    let mut buffer = vec![0u8; payload.to_string().len() + 16];
    let ciphertext = Aes128CbcEnc::new(
        digest.as_bytes()[..16].into(),
        digest.as_bytes()[16..32].into(),
    )
    .encrypt_padded_b2b_mut::<Pkcs7>(payload.to_string().as_bytes(), &mut buffer)
    .map_err(|_| PlatformError::bad_response(ID, "设备注册请求加密失败"))?;
    Ok((key, BASE64.encode(ciphertext)))
}

fn aes_decrypt(ciphertext: &[u8], key: &str) -> Result<Vec<u8>, ()> {
    let digest = md5_hex(key);
    let mut buffer = ciphertext.to_vec();
    Aes128CbcDec::new(
        digest.as_bytes()[..16].into(),
        digest.as_bytes()[16..32].into(),
    )
    .decrypt_padded_mut::<Pkcs7>(&mut buffer)
    .map(|plaintext| plaintext.to_vec())
    .map_err(|_| ())
}

fn rsa_encrypt(aes_key: &str, config: &LiveConfig) -> Result<String, PlatformError> {
    let pem = match config.edition {
        Edition::Standard => STANDARD_PUBLIC_KEY,
        Edition::Lite => LITE_PUBLIC_KEY,
    };
    let public_key = RsaPublicKey::from_public_key_pem(pem)
        .map_err(|error| PlatformError::config(ID, format!("酷狗设备注册公钥解析失败: {error}")))?;
    let uid = config.userid.as_deref().unwrap_or("0");
    let token = config.token.as_deref().unwrap_or_default();
    let payload = json!({"aes": aes_key, "uid": uid, "token": token}).to_string();
    let mut rng = rand::thread_rng();
    let encrypted = public_key
        .encrypt(&mut rng, Pkcs1v15Encrypt, payload.as_bytes())
        .map_err(|_| PlatformError::bad_response(ID, "设备注册 RSA 加密失败"))?;
    Ok(encrypted.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub(crate) fn public_key_pem(config: &LiveConfig) -> &'static str {
    public_key_pem_for(config.edition)
}

pub(crate) fn public_key_pem_for(edition: Edition) -> &'static str {
    match edition {
        Edition::Standard => STANDARD_PUBLIC_KEY,
        Edition::Lite => LITE_PUBLIC_KEY,
    }
}

pub(crate) fn mask_secret(value: &str) -> String {
    if value.len() <= 6 {
        return "***".into();
    }
    format!("{}***", &value[..6])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aes_roundtrip_keeps_payload() {
        let payload = json!({"brand": "Redmi", "batteryLevel": 100});
        let (key, ciphertext) = aes_encrypt(&payload).unwrap();
        let raw = BASE64.decode(ciphertext).unwrap();
        let plaintext = aes_decrypt(&raw, &key).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&plaintext).unwrap(),
            payload
        );
    }

    #[test]
    fn rsa_encrypts_short_payload_for_both_editions() {
        for edition in [Edition::Standard, Edition::Lite] {
            let config =
                crate::kugou::live::test_support::test_config("http://localhost", Some("t"));
            let mut config = config;
            config.edition = edition;
            let encrypted = rsa_encrypt("abc123", &config).unwrap();
            assert_eq!(encrypted.len(), 256);
            assert!(encrypted.chars().all(|ch| ch.is_ascii_hexdigit()));
        }
    }

    #[test]
    fn device_payload_uses_local_device_ids() {
        let config = crate::kugou::live::test_support::test_config("http://localhost", Some("t"));
        let payload = device_payload(&config);
        assert_eq!(payload["imei"], "test-uuid");
        assert_eq!(payload["uuid"], "test-uuid");
    }

    #[test]
    fn device_payload_falls_back_to_mid_when_uuid_missing() {
        let mut config =
            crate::kugou::live::test_support::test_config("http://localhost", Some("t"));
        config.device.uuid = "-".into();
        let payload = device_payload(&config);
        assert_eq!(payload["imei"], "test-mid");
        assert_eq!(payload["uuid"], "test-mid");
    }

    #[test]
    fn parses_success_response_with_string_status() {
        let value = json!({"status": "1", "data": {"dfid": "device-123"}});
        assert_eq!(parse_register_response(&value).unwrap(), "device-123");
    }

    #[test]
    fn reports_register_error_message() {
        let value = json!({
            "status": 0,
            "error_code": "20006",
            "error_msg": "err signature"
        });
        let error = parse_register_response(&value).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("20006"));
        assert!(message.contains("err signature"));
    }

    #[test]
    fn accepts_plaintext_json_response() {
        let bytes = br#"{"status":0,"error_msg":"need verify"}"#;
        let plaintext = decode_register_payload(bytes, "abc123").unwrap();
        assert_eq!(plaintext, bytes);
    }
}
