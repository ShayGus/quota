//! The addresses of this computer that a phone could open.
//!
//! Tailscale's come from the program a person installed. Quota asks it one
//! thing, its status without the person's other devices, and changes nothing.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use quota_contracts::{PhoneAddress, PhoneAddressKind};
use quota_core::ports::PhonePageConfig;
use serde::Deserialize;
use tokio::process::Command;
use tokio::sync::Mutex;

use super::settings;

/// The person waits on this answer, and a healthy Tailscale gives it at once.
const LIMIT: Duration = Duration::from_secs(5);

/// How soon a request for another Tailscale name may ask Tailscale again. Any
/// visitor can write such a request, and each asking starts a program.
const ASK_AGAIN: Duration = Duration::from_secs(10);

/// Where the Tailscale program is looked for, again at every call: it may be
/// installed meanwhile.
#[derive(Clone, Debug, Default)]
pub(super) enum Tailscale {
    #[default]
    Installed,
    /// The real-app suite's stand-in, or a path where there is none.
    #[cfg(any(test, feature = "sample-data"))]
    At(PathBuf),
}

/// One private network this computer is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Network {
    /// What this computer calls its connection, such as `Wi-Fi` or `eth0`.
    connection: String,
    pub(super) address: Ipv4Addr,
}

/// The host and port of an address made by [`all`] for this computer itself.
pub(super) fn authority(url: &str) -> &str {
    url.trim_start_matches("http://").trim_end_matches('/')
}

/// Every address the page can be opened at, the simplest first. Picking one of
/// this computer's own is what lets the page answer on every network.
pub(super) async fn all(
    networks: &[Network],
    tailnet: &Tailnet,
    config: &PhonePageConfig,
) -> Vec<PhoneAddress> {
    let own = config.host_names.iter().map(|typed| PhoneAddress {
        kind: PhoneAddressKind::Own,
        connection: None,
        url: settings::url(typed),
    });
    // Tailscale Serve alone says who a visitor is, and it carries none of the
    // addresses below, so a limit would refuse every phone there.
    if config.tailscale_login.is_some() {
        return own.collect();
    }
    let direct = |kind, connection, host: String| PhoneAddress {
        kind,
        connection,
        url: format!("http://{host}:{}/", config.port),
    };
    let here = tailnet.computer().await;
    let mut found: Vec<_> = networks
        .iter()
        .map(|network| {
            direct(
                PhoneAddressKind::LocalNetwork,
                Some(network.connection.clone()),
                network.address.to_string(),
            )
        })
        .chain(
            here.name
                .map(|name| direct(PhoneAddressKind::TailscaleName, None, name)),
        )
        .chain(
            here.address
                .map(|ip| direct(PhoneAddressKind::TailscaleAddress, None, ip.to_string())),
        )
        .collect();
    // One a person typed that is this computer's own stays the computer's: a
    // pick of it has to open the page to other networks.
    let typed: Vec<_> = own
        .filter(|typed| found.iter().all(|address| address.url != typed.url))
        .collect();
    found.extend(typed);
    found
}

/// The private networks this computer is on now.
pub(super) fn networks() -> Vec<Network> {
    match if_addrs::get_if_addrs() {
        Ok(found) => private(
            found
                .into_iter()
                .filter(if_addrs::Interface::is_oper_up)
                .filter_map(|interface| match interface.ip() {
                    IpAddr::V4(address) => Some(Network {
                        connection: interface.name,
                        address,
                    }),
                    IpAddr::V6(_) => None,
                }),
            outbound(),
        ),
        Err(error) => {
            tracing::warn!(kind = ?error.kind(), "this computer's networks could not be listed");
            Vec::new()
        }
    }
}

/// Keeps the private networks, the one that carries this computer's traffic
/// first. A VPN can be that one, so the others are kept too: only the person
/// knows which their phone is on.
fn private(found: impl Iterator<Item = Network>, outbound: Option<Ipv4Addr>) -> Vec<Network> {
    // A public address would put the page's front door on the internet, and
    // Tailscale's, which is not a private one, is listed as Tailscale's.
    let mut kept: Vec<_> = found
        .filter(|network| network.address.is_private())
        .collect();
    kept.sort_by_key(|network| Some(network.address) != outbound);
    kept
}

/// This computer's address on the network its traffic leaves through.
///
/// Connecting a UDP socket sends nothing. It only makes the system choose the
/// route.
fn outbound() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // Reserved for documentation, so it is nobody's.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) => Some(ip),
        IpAddr::V6(_) => None,
    }
}

/// What Tailscale last said this computer is called.
#[derive(Debug)]
pub(super) struct Tailnet {
    tailscale: Tailscale,
    /// Held while Tailscale is asked, so that many visitors ask it once.
    name: Mutex<Option<Named>>,
}

#[derive(Debug)]
struct Named {
    name: Option<String>,
    asked: Instant,
}

impl Tailnet {
    pub(super) fn new(tailscale: Tailscale) -> Self {
        Self {
            tailscale,
            name: Mutex::new(None),
        }
    }

    /// A computer Tailscale has just called `name`.
    #[cfg(test)]
    pub(super) fn named(name: &str) -> Self {
        Self {
            tailscale: Tailscale::At(PathBuf::new()),
            name: Mutex::new(Some(Named {
                name: Some(name.to_owned()),
                asked: Instant::now(),
            })),
        }
    }

    async fn computer(&self) -> OnTailnet {
        let mut last = self.name.lock().await;
        self.ask(&mut last).await
    }

    /// Whether `name`, in lowercase, is this computer's. After a restart nobody
    /// has asked Tailscale yet, so a paired phone's visit does.
    pub(super) async fn is_named(&self, name: &str) -> bool {
        let mut last = self.name.lock().await;
        let settled = last.as_ref().is_some_and(|last| {
            last.name.as_deref() == Some(name) || last.asked.elapsed() < ASK_AGAIN
        });
        if !settled {
            self.ask(&mut last).await;
        }
        last.as_ref().and_then(|last| last.name.as_deref()) == Some(name)
    }

    async fn ask(&self, last: &mut Option<Named>) -> OnTailnet {
        let here = self.tailscale.computer().await;
        *last = Some(Named {
            name: here.name.clone(),
            asked: Instant::now(),
        });
        here
    }
}

/// This computer in the person's Tailscale network. Nothing when it is not
/// connected to one.
#[derive(Debug, Default, PartialEq, Eq)]
struct OnTailnet {
    /// Its whole name, when the network's devices can look names up.
    name: Option<String>,
    address: Option<Ipv4Addr>,
}

impl Tailscale {
    async fn computer(&self) -> OnTailnet {
        let Some(program) = self.program() else {
            return OnTailnet::default();
        };
        let mut command = Command::new(program);
        command
            .args(["status", "--peers=false", "--json"])
            // Started outside a terminal, the macOS program opens its window
            // instead of answering unless this is set.
            .env("TAILSCALE_BE_CLI", "1")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        // Keeps a console window from flashing up.
        #[cfg(windows)]
        command.creation_flags(0x0800_0000);
        let answer = tokio::time::timeout(LIMIT, command.output())
            .await
            .unwrap_or_else(|_| Err(std::io::ErrorKind::TimedOut.into()));
        match answer {
            Ok(output) => read_status(&output.stdout),
            Err(error) => {
                tracing::warn!(kind = ?error.kind(), "Tailscale's program did not answer");
                OnTailnet::default()
            }
        }
    }

    fn program(&self) -> Option<PathBuf> {
        match self {
            Self::Installed => installed(),
            #[cfg(any(test, feature = "sample-data"))]
            Self::At(program) => program.is_file().then(|| program.clone()),
        }
    }
}

/// Keeps this computer's name and address from `tailscale status`. Everything
/// else it says, the person's sign-in included, is dropped here.
fn read_status(answer: &[u8]) -> OnTailnet {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Status {
        backend_state: String,
        #[serde(rename = "TailscaleIPs")]
        addresses: Option<Vec<IpAddr>>,
        #[serde(rename = "Self")]
        this: This,
        current_tailnet: Option<Tailnet>,
    }
    #[derive(Deserialize)]
    struct This {
        #[serde(rename = "DNSName", default)]
        name: String,
    }
    #[derive(Deserialize)]
    struct Tailnet {
        #[serde(rename = "MagicDNSEnabled", default)]
        names: bool,
    }
    let Ok(status) = serde_json::from_slice::<Status>(answer) else {
        return OnTailnet::default();
    };
    if status.backend_state != "Running" {
        return OnTailnet::default();
    }
    let name = status.this.name.trim_end_matches('.').to_ascii_lowercase();
    let named = status.current_tailnet.is_some_and(|tailnet| tailnet.names);
    OnTailnet {
        name: (named && settings::is_tailscale_name(&name)).then_some(name),
        address: status
            .addresses
            .into_iter()
            .flatten()
            .find_map(|ip| match ip {
                IpAddr::V4(ip) => Some(ip),
                IpAddr::V6(_) => None,
            }),
    }
}

/// Tailscale's program on this computer, where its installers put it first.
fn installed() -> Option<PathBuf> {
    let (usual, name) = if cfg!(windows) {
        let folder = std::env::var_os("ProgramFiles").unwrap_or_default();
        (
            Path::new(&folder).join("Tailscale").join("tailscale.exe"),
            "tailscale.exe",
        )
    } else if cfg!(target_os = "macos") {
        (
            PathBuf::from("/Applications/Tailscale.app/Contents/MacOS/Tailscale"),
            "tailscale",
        )
    } else {
        (PathBuf::from("/usr/bin/tailscale"), "tailscale")
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::iter::once(usual)
        .chain(std::env::split_paths(&path).map(|folder| folder.join(name)))
        // A relative entry would name a different file in every folder.
        .find(|program| program.is_absolute() && program.is_file())
}

#[cfg(test)]
#[path = "addresses_tests.rs"]
mod tests;
