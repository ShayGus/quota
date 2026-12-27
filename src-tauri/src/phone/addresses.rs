//! The addresses of this computer that a phone could open.
//!
//! Tailscale's come from the program a person installed. Quota asks it one
//! thing, its status without the person's other devices, and changes nothing.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use quota_contracts::{PhoneAddress, PhoneAddressKind};
use quota_core::ports::PhonePageConfig;
use serde::Deserialize;
use tokio::process::Command;

use super::settings;

/// The person waits on this answer, and a healthy Tailscale gives it at once.
const LIMIT: Duration = Duration::from_secs(5);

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

/// Every address the page can be opened at, the simplest first.
pub(super) async fn all(tailscale: &Tailscale, config: &PhonePageConfig) -> Vec<PhoneAddress> {
    let own = config.host_names.iter().map(|typed| PhoneAddress {
        kind: PhoneAddressKind::Own,
        url: settings::url(typed),
    });
    // Tailscale Serve alone says who a visitor is, and it carries none of the
    // addresses below, so a limit would refuse every phone there.
    if config.tailscale_login.is_some() {
        return own.collect();
    }
    let direct = |kind, host: String| PhoneAddress {
        kind,
        url: format!("http://{host}:{}/", config.port),
    };
    let on_tailnet = tailscale.computer().await;
    local_network()
        .map(|ip| direct(PhoneAddressKind::LocalNetwork, ip.to_string()))
        .into_iter()
        .chain(
            on_tailnet
                .name
                .map(|name| direct(PhoneAddressKind::TailscaleName, name)),
        )
        .chain(
            on_tailnet
                .address
                .map(|ip| direct(PhoneAddressKind::TailscaleAddress, ip.to_string())),
        )
        .chain(own)
        .collect()
}

/// This computer's address on the network its traffic leaves through.
///
/// Connecting a UDP socket sends nothing. It only makes the system choose the
/// route, which passes over the virtual networks a computer also has.
pub(super) fn local_network() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // Reserved for documentation, so it is nobody's.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        // A public address would put the page's front door on the internet, and
        // Tailscale's own, when it carries everything, is listed as such.
        IpAddr::V4(ip) if ip.is_private() => Some(ip),
        _ => None,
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
