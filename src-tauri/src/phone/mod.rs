//! The optional phone page: a read-only copy of the overview for a phone.
//!
//! It is off until the person turns it on. Quota serves it on this computer
//! only and owns its lock. A phone's request reaches this computer through
//! Tailscale Serve, which Quota sets up, or through a private network of the
//! person's own. No route changes anything but the list of paired phones.

mod address;
mod http;
mod pairing;
mod payload;
mod serve;
mod server;
mod settings;
mod setup;
mod source;
mod tailscale;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use quota_contracts::{
    CommandError, PairedPhone, PhonePage, PhonePageSettings, PhonePageState, PhonePageStatus,
};
use quota_core::clock::Clock;
use quota_core::ports::{PhonePageConfig, PhonePageRepository, RepositoryError};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, watch};
use tokio::task::JoinHandle;

use address::Reach;
#[cfg(feature = "sample-data")]
pub use address::retarget_for_tests;
use pairing::Pairing;
pub(crate) use source::HostSource;

/// How many phones can be paired. It bounds the list, not a household.
const MAX_PHONES: usize = 20;

/// What the page is made from.
pub(crate) trait PhonePageSource: Send + Sync {
    /// The current copy of the overview.
    fn page(&self) -> Pin<Box<dyn Future<Output = PhonePage> + Send + '_>>;

    /// One of the page's built files, or `None` when this build has none.
    fn file(&self, name: &str) -> Option<Vec<u8>>;
}

/// The phone page's one owner: its settings, its server, and its code.
pub struct PhonePageService {
    repository: Arc<dyn PhonePageRepository>,
    source: Arc<dyn PhonePageSource>,
    clock: Arc<dyn Clock>,
    pairing: Arc<Mutex<Pairing>>,
    reach: Reach,
    /// Held through a whole save or address check, so Tailscale is only ever
    /// asked for one change at a time. Taken before `running`.
    setup: Mutex<()>,
    /// Counts the saves. A new one ends the address check still running.
    saves: watch::Sender<u64>,
    /// Held only while the server changes, so reading the status never waits
    /// for Tailscale.
    running: Mutex<Running>,
}

struct Running {
    config: PhonePageConfig,
    state: PhonePageState,
    server: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for PhonePageService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PhonePageService").finish_non_exhaustive()
    }
}

impl PhonePageService {
    /// Creates the owner. Nothing listens until [`Self::restore`] or
    /// [`Self::save`] finds the page turned on.
    pub(crate) fn new(
        repository: Arc<dyn PhonePageRepository>,
        source: Arc<dyn PhonePageSource>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            repository,
            source,
            clock,
            pairing: Arc::default(),
            reach: Reach::default(),
            setup: Mutex::default(),
            saves: watch::Sender::new(0),
            running: Mutex::new(Running {
                config: settings::unset(),
                state: PhonePageState::Off,
                server: None,
            }),
        }
    }

    /// Starts the page when it was left on, and finishes giving up a Tailscale
    /// address that could not be removed last time.
    pub async fn restore(&self) {
        let _setup = self.setup.lock().await;
        let mut running = self.running.lock().await;
        match self.repository.load_config().await {
            Ok(Some(config)) => {
                self.apply(&mut running, config.clone()).await;
                drop(running);
                if config.tailscale_address.is_some() && !settings::uses_tailscale(&config) {
                    self.give_up_address(&config).await;
                }
            }
            Ok(None) => {}
            Err(error) => {
                running.state = PhonePageState::Failed {
                    reason: "The phone page's settings could not be read.".to_owned(),
                };
                tracing::warn!(owner = %error.owner, "the phone page stays off");
            }
        }
    }

    /// Saves new settings, then starts, moves, or stops the page to match. An
    /// address check still running ends, and a Tailscale address the new
    /// settings no longer use is removed.
    ///
    /// # Errors
    /// `ValidationFailed` for an address or port that cannot work.
    pub async fn save(
        &self,
        requested: PhonePageSettings,
    ) -> Result<PhonePageStatus, CommandError> {
        let requested = settings::validated(&requested)?;
        self.saves.send_modify(|count| *count += 1);
        let _setup = self.setup.lock().await;
        let mut running = self.running.lock().await;
        let old = running.config.clone();
        let mut config = settings::changed(&old, requested);
        let moved = old.port != config.port;
        if moved {
            // The entry found for the old port is of no use on the new one.
            config.tailscale_address = None;
        }
        self.store(&config).await?;
        // A code belongs to the settings it was shown beside.
        self.pairing.lock().await.cancel();
        self.apply(&mut running, config.clone()).await;
        drop(running);
        let had_entry = settings::uses_tailscale(&old) || old.tailscale_address.is_some();
        if had_entry && (moved || !settings::uses_tailscale(&config)) {
            self.give_up_address(&old).await;
        }
        self.status().await
    }

    /// Everything the settings show.
    ///
    /// # Errors
    /// `PersistenceUnavailable` when the paired phones cannot be read.
    pub async fn status(&self) -> Result<PhonePageStatus, CommandError> {
        let phones = self
            .repository
            .phones()
            .await
            .map_err(|error| persistence(&error))?;
        let pairing_expires_at = self.pairing.lock().await.expires_at(self.clock.now());
        let running = self.running.lock().await;
        Ok(PhonePageStatus {
            settings: settings::shown(&running.config),
            tailscale_login: running.config.tailscale_login.clone(),
            state: running.state.clone(),
            pairing_expires_at,
            phones: phones
                .into_iter()
                .map(|phone| PairedPhone {
                    id: phone.id,
                    label: phone.label,
                    paired_at: phone.paired_at,
                    last_seen_at: phone.last_seen_at,
                })
                .collect(),
        })
    }

    /// Withdraws the code still waiting, if any.
    pub async fn cancel_pairing(&self) {
        self.pairing.lock().await.cancel();
    }

    /// Removes a phone. Its next request is refused.
    ///
    /// # Errors
    /// `PersistenceUnavailable` when the phone could not be removed.
    pub async fn remove_phone(&self, id: &str) -> Result<PhonePageStatus, CommandError> {
        self.repository
            .remove_phone(id)
            .await
            .map_err(|error| persistence(&error))?;
        self.status().await
    }

    /// Ends the Tailscale sign-in limit an earlier version saved. A code on
    /// screen keeps working: the person who asked for it is still pairing.
    ///
    /// # Errors
    /// `PersistenceUnavailable` when the change could not be saved.
    pub async fn remove_login_limit(&self) -> Result<PhonePageStatus, CommandError> {
        let mut running = self.running.lock().await;
        let config = PhonePageConfig {
            tailscale_login: None,
            ..running.config.clone()
        };
        self.store(&config).await?;
        self.apply(&mut running, config).await;
        drop(running);
        self.status().await
    }

    async fn store(&self, config: &PhonePageConfig) -> Result<(), CommandError> {
        self.repository
            .save_config(config)
            .await
            .map_err(|error| persistence(&error))
    }

    /// Stops the running server, then starts one for `config` if it asks.
    async fn apply(&self, running: &mut Running, config: PhonePageConfig) {
        running.state = PhonePageState::Off;
        if let Some(server) = running.server.take() {
            server.abort();
            // The port is free only once the task has dropped its listener, so
            // this waits for that end, which an abort reports as an error.
            drop(server.await);
        }
        if config.enabled {
            running.state = self.open(&mut running.server, &config).await;
        }
        running.config = config;
    }

    async fn open(
        &self,
        server: &mut Option<JoinHandle<()>>,
        config: &PhonePageConfig,
    ) -> PhonePageState {
        if settings::addresses(config).is_empty() {
            return PhonePageState::NeedsAddress;
        }
        match server::listen(config.port).await {
            Ok(listener) => {
                *server = Some(self.start(listener, config.clone()));
                PhonePageState::Serving
            }
            Err(error) => PhonePageState::Failed {
                reason: settings::listen_failure(&error, config.port),
            },
        }
    }

    fn start(&self, listener: TcpListener, config: PhonePageConfig) -> JoinHandle<()> {
        let site = server::Site {
            config,
            repository: self.repository.clone(),
            source: self.source.clone(),
            clock: self.clock.clone(),
            pairing: self.pairing.clone(),
        };
        tokio::spawn(server::serve(listener, Arc::new(site)))
    }
}

fn persistence(error: &RepositoryError) -> CommandError {
    CommandError::PersistenceUnavailable {
        owner: error.owner.into(),
    }
}

fn invalid(field: &str, reason: &str) -> CommandError {
    CommandError::ValidationFailed {
        field: field.to_owned(),
        reason: reason.to_owned(),
    }
}

#[cfg(test)]
mod saved_tests;
#[cfg(test)]
mod setup_tests;
#[cfg(test)]
mod tests;
