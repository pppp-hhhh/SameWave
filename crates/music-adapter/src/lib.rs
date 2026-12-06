//! 平台适配器。
//!
//! 目录结构：
//!   netease/ 网易云、kugou/ 酷狗、qq/ QQ音乐 —— 每个平台一个目录，内含
//!               官方搜索分类映射表 + 平台实现
//!   utils/   与平台无关的公共工具
//!
//! 默认注册网易云网页版、酷狗公开接口与 QQ 社区 Web。酷狗在提供完整
//! 签名材料时会自动改用社区网关；公开通道不要求登录或设备配置。
//! 网易云使用网页版 Cookie 会话。

pub mod kugou;
pub mod netease;
pub mod qq;
pub mod utils;

use music_core::{Platform, PlatformId};
use std::collections::HashMap;

pub type PlatformMap = HashMap<PlatformId, Box<dyn Platform>>;

/// 平台注册表：所有已接入的平台。
///
/// 默认包含网易云网页版、酷狗公开接口与 QQ 社区 Web。
pub fn build_platforms() -> Result<PlatformMap, music_core::PlatformError> {
    let netease = netease::web::NeteaseWebPlatform::from_env()?;
    let kugou = kugou::live::KugouLivePlatform::from_env()?;
    let qq = qq::live::QqLivePlatform::from_env()?;
    Ok(build_platforms_with_overrides(
        Some(Box::new(netease)),
        Some(Box::new(qq)),
        Some(Box::new(kugou)),
    ))
}

/// 用外部构造的平台组装注册表。
///
/// `None` 表示该平台不注册，不会回落到任何模拟数据。
pub fn build_platforms_with_overrides(
    netease_override: Option<Box<dyn Platform>>,
    qq_override: Option<Box<dyn Platform>>,
    kugou_override: Option<Box<dyn Platform>>,
) -> PlatformMap {
    let mut map = PlatformMap::new();
    if let Some(platform) = netease_override {
        map.insert(PlatformId::Netease, platform);
    }
    if let Some(platform) = kugou_override {
        map.insert(PlatformId::Kugou, platform);
    }
    if let Some(platform) = qq_override {
        map.insert(PlatformId::QQ, platform);
    }
    map
}

/// 从已有平台注册表生成分类映射表。
pub fn category_matrix_of(
    platforms: &PlatformMap,
) -> Vec<(PlatformId, Vec<music_core::PlatformCategorySupport>)> {
    let order = [PlatformId::Netease, PlatformId::Kugou, PlatformId::QQ];
    order
        .iter()
        .filter_map(|id| platforms.get(id).map(|p| (*id, p.category_support())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_overrides_do_not_create_platforms() {
        let platforms = build_platforms_with_overrides(None, None, None);
        assert!(platforms.is_empty());
        assert!(category_matrix_of(&platforms).is_empty());
    }

    #[test]
    fn default_registry_contains_all_three_platforms() {
        let platforms = build_platforms().expect("默认平台注册表应可构造");
        assert_eq!(platforms.len(), 3);
        assert!(platforms.contains_key(&PlatformId::Netease));
        assert!(platforms.contains_key(&PlatformId::Kugou));
        assert!(platforms.contains_key(&PlatformId::QQ));
    }

    #[test]
    fn every_platform_declares_qr_and_session_import() {
        let platforms = build_platforms().expect("默认平台注册表应可构造");
        for id in PlatformId::all() {
            let methods = platforms
                .get(&id)
                .expect("三个平台都应注册")
                .login_methods();
            assert!(
                !methods.is_empty(),
                "{} 应声明至少一种登录方式",
                id.display_name()
            );
            let available = methods
                .iter()
                .filter(|method| method.is_available())
                .collect::<Vec<_>>();
            assert!(
                available.len() >= 2,
                "{} 应同时提供扫码与会话导入",
                id.display_name()
            );
            assert!(
                available.iter().any(|method| matches!(
                    method.kind,
                    music_core::LoginMethodKind::QrCodePage
                        | music_core::LoginMethodKind::QrCodeImage
                )),
                "{} 缺少可执行的扫码方式",
                id.display_name()
            );
            assert!(
                available
                    .iter()
                    .any(|method| method.kind == music_core::LoginMethodKind::ImportedCookie),
                "{} 缺少会话导入方式",
                id.display_name()
            );
            assert!(methods.iter().all(|method| method.platform == id));
        }
    }
}
