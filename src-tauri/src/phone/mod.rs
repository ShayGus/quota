//! The optional phone page: a read-only copy of the overview for a phone.
//!
//! It is off until the person turns it on, and then answers on this computer
//! alone, as an earlier version always did. Picking one of the computer's
//! addresses for a phone lets it answer on every private network the computer is
//! on, and on Tailscale. It never answers at a public address.
//! Quota owns its lock. No route changes anything but the list of paired
//! phones.

mod addresses;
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
    CommandError, PairedPhone, PhoneAddress, PhoneAddressKind, PhonePage, PhonePageSettings,
    PhonePageState, PhonePageStatus, PhonePairingCode,
};
use quota_core::clock::Clock;
use quota_core::ports::{PhonePageConfig, PhonePageRepository, RepositoryError};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, watch};
use tokio::task::JoinHandle;

use addresses::{Tailnet, Tailscale};
use pairing::Pairing;
pub(crate) use source::HostSource;
#[cfg(feature = "sample-data")]
pub use stand_in::retarget_for_tests;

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
    tailnet: Arc<Tailnet>,
    /// Held while settings change, so two changes never fight over the port.
    running: Mutex<Running>,
}

struct Running {
    config: PhonePageConfig,
    state: PhonePageState,
    /// Open on the port and the networks `config` names.
    server: Option<Server>,
}

struct Server {
    /// What it answers from. Dropping this stops it.
    site: watch::Sender<Arc<server::Site>>,
    task: JoinHandle<()>,
}

impl Server {
    /// Its port is free afterwards.
    async fn stop(self) {
        drop(self.site);
        if let Err(error) = self.task.await {
            tracing::warn!(
                panicked = error.is_panic(),
                "the phone page's server failed"
            );
        }
    }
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
            #[cfg(not(feature = "sample-data"))]
            tailnet: Arc::new(Tailnet::new(Tailscale::default())),
            #[cfg(feature = "sample-data")]
            tailnet: Arc::new(Tailnet::new(stand_in::chosen())),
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
            Ok(Some(config)) => self.apply(&mut running, config, None).await,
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
    /// `ValidationFailed` for an address or port that cannot work. The page
    /// then stays as it was. When it cannot, the settings do, and the status
    /// says that the page is down.
    pub async fn save(
        &self,
        requested: PhonePageSettings,
    ) -> Result<PhonePageStatus, CommandError> {
        let mut running = self.running.lock().await;
        let mut config = settings::changed(&running.config, &requested)?;
        let mut held = None;
        if config.enabled && !running.config.enabled {
            held = self.free_port(&config).await?;
            if let Some(address) = held.as_ref().and_then(|held| held.local_addr().ok()) {
                config.port = address.port();
            }
        }
        self.store_and_apply(&mut running, config, held).await?;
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

    /// Every address a phone could open the page at.
    pub async fn addresses(&self) -> Vec<PhoneAddress> {
        // Copied out: Tailscale may take seconds, and the settings stay usable.
        let config = self.running.lock().await.config.clone();
        addresses::all(&addresses::networks(), &self.tailnet, &config).await
    }

    /// Whether the page answers at `url`, listed as `kind` by
    /// [`Self::addresses`], now. An address the person typed leads through a
    /// proxy of theirs, so nothing here can tell.
    pub async fn answers_at(&self, kind: PhoneAddressKind, url: &str) -> bool {
        let listed = self.addresses().await;
        // By its kind too: one this computer has lost can be a typed one still.
        let Some(picked) = listed
            .iter()
            .find(|address| address.kind == kind && address.url == url)
        else {
            return false;
        };
        // The number the name stands for. This computer may not look Tailscale's
        // names up itself, and a phone still can.
        let number = match picked.kind {
            PhoneAddressKind::Own => return true,
            PhoneAddressKind::TailscaleName => listed
                .iter()
                .find(|address| address.kind == PhoneAddressKind::TailscaleAddress),
            PhoneAddressKind::LocalNetwork | PhoneAddressKind::TailscaleAddress => Some(picked),
        };
        match number {
            Some(number) => {
                server::answers(addresses::authority(&number.url), addresses::authority(url)).await
            }
            None => false,
        }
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

    /// Ends the Tailscale sign-in limit an earlier version saved.
    ///
    /// # Errors
    /// `PersistenceUnavailable` when the change could not be saved.
    pub async fn remove_login_limit(&self) -> Result<PhonePageStatus, CommandError> {
        let mut running = self.running.lock().await;
        let config = PhonePageConfig {
            tailscale_login: None,
            ..running.config.clone()
        };
        self.store_and_apply(&mut running, config, None).await?;
        drop(running);
        self.status().await
    }

    /// Holds the first port the page may take that nothing else has. `None`
    /// when all are taken, which opening its own then reports.
    async fn free_port(
        &self,
        config: &PhonePageConfig,
    ) -> Result<Option<TcpListener>, CommandError> {
        let phones = self
            .repository
            .phones()
            .await
            .map_err(|error| persistence(&error))?;
        for port in settings::ports(config, !phones.is_empty()) {
            if server::is_unused(port)
                && let Ok(listener) = server::listen(port, config.every_network)
            {
                return Ok(Some(listener));
            }
        }
        Ok(None)
    }

    async fn store_and_apply(
        &self,
        running: &mut Running,
        config: PhonePageConfig,
        mut held: Option<TcpListener>,
    ) -> Result<(), CommandError> {
        if config.enabled && running.server.is_some() && !same_place(&running.config, &config) {
            // Paired phones know the old place, so it is given up only for one
            // that opened. On the same port it has to close first.
            if config.port == running.config.port
                && let Some(server) = running.server.take()
            {
                server.stop().await;
            }
            match server::listen(config.port, config.every_network) {
                Ok(listener) => held = Some(listener),
                Err(error) => {
                    let reason = settings::listen_failure(&error, config.port);
                    return self.reopen(running, invalid("port", &reason));
                }
            }
        }
        if let Err(error) = self.repository.save_config(&config).await {
            drop(held);
            return self.reopen(running, persistence(&error));
        }
        self.apply(running, config, held).await;
        Ok(())
    }

    /// Opens the page again where it was, if the move that `refusal` ended had
    /// closed it. A page that stays down matters more than the refusal, so the
    /// state then says that instead.
    fn reopen(&self, running: &mut Running, refusal: CommandError) -> Result<(), CommandError> {
        if running.server.is_none() && running.state == PhonePageState::Serving {
            let config = running.config.clone();
            running.state = self.open(&mut running.server, &config, None);
            if running.server.is_none() {
                return Ok(());
            }
        }
        Err(refusal)
    }

    /// Makes the page match `config`, on `held` when its port is open already.
    /// A server that is in the right place stays open and answers by `config`.
    async fn apply(
        &self,
        running: &mut Running,
        config: PhonePageConfig,
        held: Option<TcpListener>,
    ) {
        // A code belongs to the settings it was shown beside.
        self.pairing.lock().await.cancel();
        match &running.server {
            Some(server) if config.enabled && same_place(&running.config, &config) => {
                server.site.send_replace(self.site(config.clone()));
            }
            _ => {
                if let Some(server) = running.server.take() {
                    server.stop().await;
                }
                running.state = if config.enabled {
                    self.open(&mut running.server, &config, held)
                } else {
                    PhonePageState::Off
                };
            }
        }
        running.config = config;
    }

    fn open(
        &self,
        server: &mut Option<Server>,
        config: &PhonePageConfig,
        held: Option<TcpListener>,
    ) -> PhonePageState {
        // A port let go and opened again could be another program's by then.
        let listener = match held {
            Some(held) => Ok(held),
            None => server::listen(config.port, config.every_network),
        };
        match listener {
            Ok(listener) => {
                *server = Some(self.start(listener, config.clone()));
                PhonePageState::Serving
            }
            Err(error) => PhonePageState::Failed {
                reason: settings::listen_failure(&error, config.port),
            },
        }
    }

    fn start(&self, listener: TcpListener, config: PhonePageConfig) -> Server {
        let (site, answered_from) = watch::channel(self.site(config));
        Server {
            site,
            task: tokio::spawn(server::serve(listener, answered_from)),
        }
    }

    fn site(&self, config: PhonePageConfig) -> Arc<server::Site> {
        Arc::new(server::Site {
            config,
            repository: self.repository.clone(),
            source: self.source.clone(),
            clock: self.clock.clone(),
            pairing: self.pairing.clone(),
            tailnet: self.tailnet.clone(),
        })
    }
}

/// Whether one listener serves both.
fn same_place(one: &PhonePageConfig, other: &PhonePageConfig) -> bool {
    one.port == other.port && one.every_network == other.every_network
}

/// A test-only way to put a stand-in where the Tailscale program is.
///
/// Compiled only with the `sample-data` feature, which no release builds.
#[cfg(feature = "sample-data")]
mod stand_in {
    use std::path::PathBuf;
    use std::sync::OnceLock;

    use super::Tailscale;

    static CHOSEN: OnceLock<PathBuf> = OnceLock::new();

    /// Uses `program` as Tailscale, for the real-app suite only. The first call
    /// wins.
    pub fn retarget_for_tests(program: PathBuf) {
        if CHOSEN.set(program).is_err() {
            tracing::debug!("the stand-in for Tailscale was already set");
        }
    }

    pub(super) fn chosen() -> Tailscale {
        CHOSEN
            .get()
            .cloned()
            .map_or_else(Tailscale::default, Tailscale::At)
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
mod reach_tests;
#[cfg(test)]
mod tests;
