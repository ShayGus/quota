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
use crate::tokens::TokenService;

/// Reads the same owners `get_snapshot` reads.
pub(crate) struct HostSource {
    pub(crate) app: tauri::AppHandle,
    pub(crate) registry: Arc<RwLock<AccountRegistry>>,
    pub(crate) snapshots: Arc<Mutex<SnapshotBuilder>>,
    pub(crate) monitoring: Arc<RwLock<MonitoringState>>,
    pub(crate) preferences: Arc<RwLock<Preferences>>,
    pub(crate) tokens: Arc<TokenService>,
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
            // A page without counts is better than no page.
            let tokens = self.tokens.usage().await;
            let tokens = tokens.map_or_else(|_| Vec::new(), |usage| usage.readings);
            phone_page(&snapshot, &preferences, &tokens)
        })
    }

    fn file(&self, name: &str) -> Option<Vec<u8>> {
        page_file(name, |path| {
            let asset = self.app.asset_resolver().get(path)?;
            Some((asset.mime_type, asset.bytes))
        })
    }
}

/// A file's content type and bytes.
type Found = (String, Vec<u8>);

/// One of the page's files, through `find`, the app's own asset lookup.
///
/// That lookup answers an unknown path with the desktop window's page. A build
/// without the phone page would send that page to a phone, so HTML is refused
/// for every other file, and the page itself is sent only beside its script.
///
/// The lookup also calls a file HTML when it does not know the name's ending,
/// so every file needs an ending it knows: `.webmanifest` is not one.
fn page_file(name: &str, find: impl Fn(String) -> Option<Found>) -> Option<Vec<u8>> {
    let is_html = |found: &Found| found.0.starts_with("text/html");
    let find = |name: &str| find(format!("phone/{name}"));
    let found = if name == "index.html" {
        find("app.js").filter(|script| !is_html(script))?;
        find(name)
    } else {
        find(name).filter(|file| !is_html(file))
    };
    found.map(|(_, bytes)| bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers as Tauri's lookup does: a path it lacks gets the desktop page.
    fn lookup(with_phone_page: bool) -> impl Fn(String) -> Option<Found> {
        move |path| {
            let (mime_type, text) = match path.as_str() {
                "phone/index.html" if with_phone_page => ("text/html", "the phone page"),
                "phone/app.js" if with_phone_page => ("text/javascript", "its script"),
                _ => ("text/html", "the desktop window"),
            };
            Some((mime_type.to_owned(), text.as_bytes().to_vec()))
        }
    }

    /// Intent: a phone is sent the phone page or nothing, never the desktop's.
    #[test]
    fn a_build_without_the_phone_page_never_sends_the_desktop_window() {
        let page = page_file("index.html", lookup(true));
        assert_eq!(page.as_deref(), Some(b"the phone page".as_slice()));
        let script = page_file("app.js", lookup(true));
        assert_eq!(script.as_deref(), Some(b"its script".as_slice()));

        for name in ["index.html", "app.js"] {
            assert_eq!(page_file(name, lookup(false)), None, "{name}");
        }
    }
}
