//! The optional phone page: a read-only copy of the overview for a phone.
//!
//! It is off until the person turns it on. Quota serves it on this computer
//! only and owns its lock; how a phone's request reaches this computer is the
//! person's private network's business. No route changes anything but the list
//! of paired phones.

mod http;
mod pairing;
mod payload;
mod server;
mod settings;
mod source;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use quota_contracts::{
    CommandError, PairedPhone, PhonePage, PhonePageSettings, PhonePageState, PhonePageStatus,
    PhonePairingCode,
};
use quota_core::clock::Clock;
use quota_core::ports::{PhonePageConfig, PhonePageRepository, RepositoryError};
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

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
    /// Held while settings change, so two changes never fight over the port.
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
            running: Mutex::new(Running {
                config: settings::unset(),
                state: PhonePageState::Off,
                server: None,
            }),
        }
    }

    /// Starts the page when it was left on.
    pub async fn restore(&self) {
        let mut running = self.running.lock().await;
        match self.repository.load_config().await {
            Ok(Some(config)) => self.apply(&mut running, config).await,
            Ok(None) => {}
            Err(error) => {
                running.state = PhonePageState::Failed {
                    reason: "The phone page's settings could not be read.".to_owned(),
                };
                tracing::warn!(owner = %error.owner, "the phone page stays off");
            }
        }
    }

    /// Saves new settings, then starts, moves, or stops the page to match.
    ///
    /// # Errors
    /// `ValidationFailed` for an address, port, or sign-in that cannot work.
    pub async fn save(
        &self,
        requested: PhonePageSettings,
    ) -> Result<PhonePageStatus, CommandError> {
        let config = settings::validated(requested)?;
        let mut running = self.running.lock().await;
        self.repository
            .save_config(&config)
            .await
            .map_err(|error| persistence(&error))?;
        self.apply(&mut running, config).await;
        drop(running);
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

    /// Issues a one-time code, replacing any code still waiting.
    ///
    /// # Errors
    /// `ValidationFailed` when the page is not served or no more phones fit.
    pub async fn start_pairing(&self) -> Result<PhonePairingCode, CommandError> {
        if self.running.lock().await.state != PhonePageState::Serving {
            return Err(invalid("phone_page", "Turn the phone page on first."));
        }
        let phones = self
            .repository
            .phones()
            .await
            .map_err(|error| persistence(&error))?;
        if phones.len() >= MAX_PHONES {
            return Err(invalid("phones", "Remove a phone before pairing another."));
        }
        let (code, expires_at) =
            self.pairing
                .lock()
                .await
                .start(self.clock.now())
                .map_err(|_| CommandError::Internal {
                    code: "random_source_unavailable".to_owned(),
                })?;
        Ok(PhonePairingCode { code, expires_at })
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

    /// Stops the running server, then starts one for `config` if it asks.
    async fn apply(&self, running: &mut Running, config: PhonePageConfig) {
        if let Some(server) = running.server.take() {
            server.abort();
            // The port is free only once the task has dropped its listener, so
            // this waits for that end, which an abort reports as an error.
            drop(server.await);
        }
        // A code belongs to the settings it was shown beside.
        self.pairing.lock().await.cancel();
        running.state = PhonePageState::Off;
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
        if config.host_names.is_empty() {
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
mod tests;
