//! From a page that is on to a code beside an address that works.
//!
//! The address is found, set up, and opened before anything is shown, so
//! nobody is given one that leads nowhere.

use std::net::IpAddr;
use std::time::Duration;

use quota_contracts::{CommandError, PhonePageState, PhonePairing, PhonePairingCode, PhoneProblem};
use quota_core::ports::PhonePageConfig;
use tokio::net::TcpStream;

use super::serve::{Held, PORTS};
use super::tailscale::{Computer, Refusal};
use super::{MAX_PHONES, PhonePageService, address, invalid, persistence, server, settings};

/// How long another program gets to answer on this computer's own address.
const LOCAL_ANSWER: Duration = Duration::from_millis(500);

/// Why there is no code.
enum Stop {
    /// Something the person can act on, shown in place of the code.
    Problem(PhoneProblem),
    Failed(CommandError),
}

impl From<CommandError> for Stop {
    fn from(error: CommandError) -> Self {
        Self::Failed(error)
    }
}

impl From<PhoneProblem> for Stop {
    fn from(problem: PhoneProblem) -> Self {
        Self::Problem(problem)
    }
}

impl From<Refusal> for Stop {
    fn from(refusal: Refusal) -> Self {
        Self::Problem(refusal.into())
    }
}

impl PhonePageService {
    /// Makes sure a phone can open the page, then issues a one-time code, which
    /// replaces any code still waiting. A save ends the attempt.
    ///
    /// # Errors
    /// `ValidationFailed` when the page is off or no more phones fit.
    pub async fn start_pairing(&self) -> Result<PhonePairing, CommandError> {
        let mut saves = self.saves.subscribe();
        tokio::select! {
            biased;
            _ = saves.changed() => Ok(PhonePairing::Withdrawn),
            paired = self.set_up() => match paired {
                Ok(code) => Ok(PhonePairing::Ready(code)),
                Err(Stop::Problem(problem)) => Ok(PhonePairing::NotReady(problem)),
                Err(Stop::Failed(error)) => Err(error),
            },
        }
    }

    async fn set_up(&self) -> Result<PhonePairingCode, Stop> {
        let _setup = self.setup.lock().await;
        let config = self.running.lock().await.config.clone();
        if !config.enabled {
            return Err(invalid("phone_page", "Turn the phone page on first.").into());
        }
        let phones = self
            .repository
            .phones()
            .await
            .map_err(|error| persistence(&error))?;
        if phones.len() >= MAX_PHONES {
            return Err(invalid("phones", "Remove a phone before pairing another.").into());
        }
        let address = if let Some(typed) = settings::typed_address(&config) {
            self.serve_at(config.port, config.tailscale_address.as_deref())
                .await?;
            typed.to_owned()
        } else {
            self.tailscale_address(&config).await?
        };
        let (code, expires_at) =
            self.pairing
                .lock()
                .await
                .start(self.clock.now())
                .map_err(|_| CommandError::Internal {
                    code: "random_source_unavailable".to_owned(),
                })?;
        Ok(PhonePairingCode {
            address: format!("https://{address}/"),
            code,
            expires_at,
        })
    }

    /// Finds, sets up, and opens this computer's private address.
    async fn tailscale_address(&self, config: &PhonePageConfig) -> Result<String, Stop> {
        let tailscale = &self.reach.tailscale;
        let computer = tailscale.computer().await?;
        let held = tailscale.held().await?;
        let page_port = self.page_port(config).await;
        if held.publishes(page_port) {
            return Err(self.withdraw_public_address(page_port).await);
        }
        let kept = config.tailscale_address.as_deref();
        let ours = held.ours(&computer.name, page_port);
        let mut addresses = ours
            .iter()
            .map(|port| settings::joined(&computer.name, *port));
        let known = addresses
            .clone()
            .find(|address| Some(address.as_str()) == kept)
            .or_else(|| addresses.next());
        let address = if let Some(address) = known {
            self.serve_at(page_port, Some(&address)).await?;
            address
        } else {
            let port = free_port(&held, &computer)
                .await
                .ok_or_else(address::ports_taken)?;
            self.carry(&computer.name, port, page_port, kept).await?
        };
        if self.reach.answers(&address).await {
            Ok(address)
        } else {
            Err(address::no_answer().into())
        }
    }

    /// Adds Quota's entry at a free port, and proves that it is there and
    /// private.
    async fn carry(
        &self,
        name: &str,
        port: u16,
        page_port: u16,
        kept: Option<&str>,
    ) -> Result<String, Stop> {
        let tailscale = &self.reach.tailscale;
        let address = settings::joined(name, port);
        // Saved first: if Quota ends here, it still knows what to remove.
        self.serve_at(page_port, Some(&address)).await?;
        let refused = tailscale.carry(port, page_port).await.err();
        let held = match tailscale.held().await {
            Ok(held) => held,
            Err(unread) => return Err(refused.unwrap_or(unread).into()),
        };
        if held.publishes(page_port) {
            if tailscale.release(port).await.is_err() {
                tracing::warn!("a public Tailscale entry could not be removed");
            }
            return Err(self.withdraw_public_address(page_port).await);
        }
        // What Tailscale holds decides, not what the program said: it can be
        // stopped after it has made the change.
        if held.ours(name, page_port).contains(&port) {
            return Ok(address);
        }
        self.serve_at(page_port, kept).await?;
        Err(refused.unwrap_or(Refusal::Other).into())
    }

    /// Stops answering at an address the whole internet can open.
    async fn withdraw_public_address(&self, page_port: u16) -> Stop {
        match self.keep(page_port, None, Vec::new()).await {
            Ok(_) => address::public().into(),
            Err(error) => error.into(),
        }
    }

    /// The port the page listens on, or the first free one it may move to.
    async fn page_port(&self, config: &PhonePageConfig) -> u16 {
        if self.running.lock().await.server.is_some() {
            return config.port;
        }
        for port in settings::ports(config) {
            if server::listen(port).await.is_ok() {
                return port;
            }
        }
        config.port
    }

    /// Serves the page on `port` and lets it answer at `address`.
    async fn serve_at(&self, port: u16, address: Option<&str>) -> Result<(), Stop> {
        let host_names = self.running.lock().await.config.host_names.clone();
        match self.keep(port, address, host_names).await? {
            PhonePageState::Failed { reason } => Err(address::unusable(&reason).into()),
            _ => Ok(()),
        }
    }

    /// Saves where the page is, and restarts it only when that changed or it
    /// is not running: a phone may be reading it.
    async fn keep(
        &self,
        port: u16,
        address: Option<&str>,
        host_names: Vec<String>,
    ) -> Result<PhonePageState, CommandError> {
        let mut running = self.running.lock().await;
        let config = PhonePageConfig {
            port,
            host_names,
            tailscale_address: address.map(str::to_owned),
            ..running.config.clone()
        };
        if config != running.config {
            self.store(&config).await?;
        } else if running.server.is_some() {
            return Ok(running.state.clone());
        }
        self.apply(&mut running, config).await;
        Ok(running.state.clone())
    }

    /// Removes Quota's own entry from Serve, as `old` settings set it up. When
    /// Tailscale does not answer, the address stays saved, and the next start
    /// tries again.
    pub(super) async fn give_up_address(&self, old: &PhonePageConfig) {
        let Some(name) = settings::tailscale_name(old) else {
            return;
        };
        if !self.release(name, old.port).await {
            tracing::warn!("Quota's Tailscale entry could not be removed yet");
            return;
        }
        let mut running = self.running.lock().await;
        if running.config.tailscale_address.is_none() || running.config.port != old.port {
            return;
        }
        let config = PhonePageConfig {
            tailscale_address: None,
            ..running.config.clone()
        };
        if self.store(&config).await.is_ok() {
            running.config = config;
        }
    }

    /// Whether no entry of Quota's is left under `name`.
    async fn release(&self, name: &str, page_port: u16) -> bool {
        let tailscale = &self.reach.tailscale;
        let held = match tailscale.held().await {
            Ok(held) => held,
            // Without Tailscale there is no entry either.
            Err(refusal) => return refusal == Refusal::Missing,
        };
        for port in held.ours(name, page_port) {
            if tailscale.release(port).await.is_err() {
                return false;
            }
        }
        true
    }
}

/// The first port that neither Serve nor another program on this computer uses.
async fn free_port(held: &Held, computer: &Computer) -> Option<u16> {
    for port in PORTS {
        if !held.uses(port) && !is_answered(&computer.addresses, port).await {
            return Some(port);
        }
    }
    None
}

/// Whether a program answers at `port` on this computer's private addresses.
/// Serve would take its visitors without a word.
async fn is_answered(addresses: &[IpAddr], port: u16) -> bool {
    for address in addresses {
        let connected = tokio::time::timeout(LOCAL_ANSWER, TcpStream::connect((*address, port)));
        if matches!(connected.await, Ok(Ok(_))) {
            return true;
        }
    }
    false
}
