//! 平台状态与后台刷新。

use super::*;

impl App {
    pub(super) fn spawn_status(&mut self, tx: &UnboundedSender<AppEvent>) {
        let platforms = Arc::clone(&self.platforms);
        let order = self.order.clone();
        let tx = tx.clone();
        tokio::spawn(async move {
            let mut out = Vec::new();
            for id in order {
                if let Some(platform) = platforms.get(&id) {
                    let result = platform.status().await.map_err(|error| error.to_string());
                    out.push((id, result));
                }
            }
            let _ = tx.send(AppEvent::StatusDone(out));
        });
    }
}
