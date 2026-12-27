//! The running app as the phone page's source.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use quota_contracts::{PhonePage, Preferences};
use quota_core::accounts::AccountRegistry;
use quota_core::clock::Clock;
use quota_core::snapshots::SnapshotBuilder;
use quota_domain::snapshot::{MonitoringState, PersistenceStatus};
use tokio::sync::{Mutex, RwLock};

use super::PhonePageSource;
use super::payload::phone_page;

/// Reads the same owners `get_snapshot` reads.
pub(crate) struct HostSource {
    pub(crate) app: tauri::AppHandle,
    pub(crate) registry: Arc<RwLock<AccountRegistry>>,
    pub(crate) snapshots: Arc<Mutex<SnapshotBuilder>>,
    pub(crate) monitoring: Arc<RwLock<MonitoringState>>,
    pub(crate) preferences: Arc<RwLock<Preferences>>,
    pub(crate) clock: Arc<dyn Clock>,
}

impl PhonePageSource for HostSource {
    fn page(&self) -> Pin<Box<dyn Future<Output = PhonePage> + Send + '_>> {
        Box::pin(async move {
            let monitoring = self.monitoring.read().await.clone();
            let preferences = self.preferences.read().await.clone();
            let registry = self.registry.read().await;
            let snapshot = self.snapshots.lock().await.build(
                &registry,
                &monitoring,
                &PersistenceStatus::Available,
                self.clock.now(),
            );
            drop(registry);
            phone_page(&snapshot, &preferences)
        })
    }

    fn file(&self, name: &str) -> Option<Vec<u8>> {
        // An unknown path answers with the desktop window's page, so a build
        // without the phone page must not reach it: `server` names every file,
        // and only the page itself may be HTML.
        let asset = self.app.asset_resolver().get(format!("phone/{name}"))?;
        let is_page = asset.mime_type.starts_with("text/html");
        (is_page == (name == "index.html")).then_some(asset.bytes)
    }
}
