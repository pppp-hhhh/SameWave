//! 账号会话巡检。
//!
//! 凭据的落盘与加密由各自适配器或 `music-store` 负责；本模块只做启动时的
//! 统一状态检查，明确区分匿名、已登录、已过期与检查失败，供上层决定降级策略。

use futures::future::join_all;
use music_adapter::PlatformMap;
use music_core::{PlatformId, PlatformStatus};
use std::collections::HashSet;

/// 一个平台会话的检查结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformSession {
    pub platform: PlatformId,
    pub status: Result<PlatformStatus, String>,
}

impl PlatformSession {
    pub fn is_logged_in(&self) -> bool {
        matches!(self.status, Ok(PlatformStatus::LoggedIn { .. }))
    }

    pub fn is_expired(&self) -> bool {
        matches!(self.status, Ok(PlatformStatus::Expired))
    }

    pub fn is_anonymous(&self) -> bool {
        !self.is_logged_in()
    }

    /// 启动日志用的一行摘要。错误只含平台错误文本，不含凭据。
    pub fn summary(&self) -> String {
        match &self.status {
            Ok(PlatformStatus::LoggedIn { account, vip }) => {
                if *vip {
                    format!("{}: 已登录 {account} (VIP)", self.platform.display_name())
                } else {
                    format!("{}: 已登录 {account}", self.platform.display_name())
                }
            }
            Ok(PlatformStatus::LoggedOut) => {
                format!("{}: 匿名", self.platform.display_name())
            }
            Ok(PlatformStatus::Expired) => {
                format!(
                    "{}: 登录态已过期，已降级到匿名",
                    self.platform.display_name()
                )
            }
            Err(error) => format!(
                "{}: 检查失败，已降级到匿名（{error}）",
                self.platform.display_name()
            ),
        }
    }
}

/// 一次启动巡检的完整快照。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSnapshot {
    pub sessions: Vec<PlatformSession>,
}

impl SessionSnapshot {
    pub fn logged_in(&self) -> Vec<&PlatformSession> {
        self.sessions
            .iter()
            .filter(|session| session.is_logged_in())
            .collect()
    }

    pub fn expired(&self) -> Vec<&PlatformSession> {
        self.sessions
            .iter()
            .filter(|session| session.is_expired())
            .collect()
    }

    pub fn has_degraded(&self) -> bool {
        self.sessions.iter().any(|session| !session.is_logged_in())
    }
}

/// 并发检查给定平台的会话状态。
pub async fn inspect(platforms: &PlatformMap, order: &[PlatformId]) -> SessionSnapshot {
    let mut seen = HashSet::new();
    let futures = order.iter().filter_map(|id| {
        if !seen.insert(*id) {
            return None;
        }
        platforms.get(id).map(|platform| async move {
            PlatformSession {
                platform: *id,
                status: platform.status().await.map_err(|error| error.to_string()),
            }
        })
    });
    SessionSnapshot {
        sessions: join_all(futures).await,
    }
}

/// 检查单个平台；未注册时返回错误文本而不是伪造状态。
pub async fn inspect_one(
    platforms: &PlatformMap,
    platform: PlatformId,
) -> Result<PlatformStatus, String> {
    let Some(adapter) = platforms.get(&platform) else {
        return Err(format!("{} 适配器缺失", platform.display_name()));
    };
    adapter.status().await.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use music_adapter::build_platforms_with_overrides;
    use music_core::{
        Availability, Platform, PlatformCategorySupport, PlatformError, PlayUrl, Quality,
        SearchHit, SearchQuery, Track,
    };

    struct FakePlatform {
        id: PlatformId,
        status: Result<PlatformStatus, PlatformError>,
    }

    #[async_trait]
    impl Platform for FakePlatform {
        fn id(&self) -> PlatformId {
            self.id
        }

        fn category_support(&self) -> Vec<PlatformCategorySupport> {
            Vec::new()
        }

        async fn status(&self) -> Result<PlatformStatus, PlatformError> {
            match &self.status {
                Ok(status) => Ok(status.clone()),
                Err(PlatformError::Network { platform, message }) => Err(PlatformError::Network {
                    platform: *platform,
                    message: message.clone(),
                }),
                Err(_) => Err(PlatformError::bad_response(self.id, "fake")),
            }
        }

        async fn search(&self, _query: &SearchQuery) -> Result<Vec<SearchHit>, PlatformError> {
            Ok(Vec::new())
        }

        async fn probe(&self, _track: &Track) -> Result<Availability, PlatformError> {
            Ok(Availability::Playable)
        }

        async fn play_url(
            &self,
            _track: &Track,
            _quality: Quality,
        ) -> Result<PlayUrl, PlatformError> {
            Err(PlatformError::NotImplemented {
                platform: self.id,
                feature: "测试",
            })
        }
    }

    fn platforms() -> PlatformMap {
        build_platforms_with_overrides(
            Some(Box::new(FakePlatform {
                id: PlatformId::Netease,
                status: Ok(PlatformStatus::LoggedIn {
                    account: "测试用户".into(),
                    vip: true,
                }),
            })),
            Some(Box::new(FakePlatform {
                id: PlatformId::QQ,
                status: Ok(PlatformStatus::Expired),
            })),
            Some(Box::new(FakePlatform {
                id: PlatformId::Kugou,
                status: Err(PlatformError::network(PlatformId::Kugou, "离线")),
            })),
        )
    }

    #[tokio::test]
    async fn snapshot_reports_login_expiry_and_anonymous_fallback() {
        let platforms = platforms();
        let snapshot = inspect(&platforms, &PlatformId::all()).await;
        assert_eq!(snapshot.sessions.len(), 3);
        assert!(snapshot.sessions[0].is_logged_in());
        assert!(snapshot.sessions[1].status.is_err());
        assert!(snapshot.sessions[2].is_expired());
        assert!(snapshot.sessions[2].is_anonymous());
        assert!(snapshot.has_degraded());
        assert_eq!(snapshot.logged_in().len(), 1);
        assert_eq!(snapshot.expired().len(), 1);
        assert!(snapshot.sessions[1].summary().contains("已降级到匿名"));
    }

    #[tokio::test]
    async fn inspect_one_rejects_missing_platform() {
        let platforms = build_platforms_with_overrides(None, None, None);
        let error = inspect_one(&platforms, PlatformId::Netease)
            .await
            .expect_err("缺失平台应报错");
        assert!(error.contains("适配器缺失"));
    }
}
