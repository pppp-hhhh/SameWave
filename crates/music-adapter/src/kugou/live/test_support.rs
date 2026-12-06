//! 测试专用配置。盐值、设备标识、token 都是假值，不会进入生产路径。

use super::config::{DeviceConfig, Edition, LiveConfig};

pub fn test_config(base_url: impl Into<String>, token: Option<&str>) -> LiveConfig {
    let base_url = base_url.into();
    let base_url = base_url.trim_end_matches('/').to_string();
    LiveConfig {
        base_url: base_url.clone(),
        mobile_base_url: base_url.clone(),
        songinfo_base_url: base_url.clone(),
        lyric_base_url: base_url.clone(),
        vip_base_url: base_url.clone(),
        similar_base_url: base_url.clone(),
        cloud_base_url: base_url.clone(),
        user_base_url: base_url.clone(),
        relation_base_url: base_url,
        edition: Edition::Standard,
        appid: "1005".into(),
        clientver: "20489".into(),
        search_clientver: None,
        url_clientver: "11430".into(),
        sign_salt: "test-sign-salt".into(),
        url_key_salt: "test-url-key-salt".into(),
        page_id: "151369488".into(),
        pid: "2".into(),
        ppage_id: "463467626,350369493,788954147".into(),
        device: DeviceConfig {
            dfid: "test-dfid".into(),
            mid: "test-mid".into(),
            uuid: "test-uuid".into(),
        },
        token: token.map(str::to_string),
        userid: Some("42".into()),
        vip_token: None,
        vip_type: None,
        nickname: Some("测试用户".into()),
        user_agent: "test-agent".into(),
    }
}

/// 不提供签名材料的公开接口配置。
pub fn public_test_config(base_url: impl Into<String>, token: Option<&str>) -> LiveConfig {
    let mut config = test_config(base_url, token);
    config.sign_salt.clear();
    config.url_key_salt.clear();
    config
}

pub fn test_lite_config(base_url: impl Into<String>, token: Option<&str>) -> LiveConfig {
    let mut config = test_config(base_url, token);
    config.edition = Edition::Lite;
    config.appid = "3116".into();
    config.clientver = "11440".into();
    config.search_clientver = Some("201".into());
    config.page_id = "967177915".into();
    config.pid = "411".into();
    config.ppage_id = "356753938,823673182,967485191".into();
    config
}
