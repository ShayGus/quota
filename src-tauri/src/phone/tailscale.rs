//! Quota's calls to the Tailscale program on this computer.
//!
//! The program is the one a person installed, found where its installer puts
//! it. Quota asks it four things: whether it is connected, what Serve holds,
//! and to add or remove one entry of Quota's own. It never runs Funnel, asks
//! for its status without the person's other devices, and keeps only this
//! computer's name from the answer.

use std::io::ErrorKind;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use quota_contracts::PhoneProblem;
use serde::Deserialize;
use tokio::process::Command;

use super::serve::{Held, target};

/// How long one call may take. A change that Tailscale wants confirmed in a
/// browser waits for ever otherwise.
const LIMIT: Duration = Duration::from_secs(15);

/// What a call that Tailscale did not carry out means for the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    Missing,
    Disconnected,
    HttpsOff,
    NotPermitted,
    /// It ran and did not do it, for a reason Quota has no words for.
    Other,
}

impl From<Refusal> for PhoneProblem {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Missing => Self::TailscaleMissing,
            Refusal::Disconnected => Self::TailscaleDisconnected,
            Refusal::HttpsOff => Self::HttpsOff,
            Refusal::NotPermitted => Self::NotPermitted,
            Refusal::Other => super::address::no_answer(),
        }
    }
}

/// This computer in the person's Tailscale network.
#[derive(Debug)]
pub(super) struct Computer {
    /// Its whole name, such as `my-computer.example.ts.net`.
    pub(super) name: String,
    /// Its own addresses, to see whether another program answers there.
    pub(super) addresses: Vec<IpAddr>,
}

/// The program, looked for again at every call: it may be installed meanwhile.
#[derive(Clone, Debug, Default)]
pub(super) enum Tailscale {
    #[default]
    Installed,
    /// The real-app suite's stand-in, or a path where there is none.
    #[cfg(any(test, feature = "sample-data"))]
    At(PathBuf),
    /// The same stand-in without a process, over the folder it keeps.
    #[cfg(test)]
    Folder(PathBuf),
}

/// What one call answered.
pub(super) struct Answer {
    pub(super) success: bool,
    pub(super) stdout: Vec<u8>,
    pub(super) stderr: Vec<u8>,
}

impl Tailscale {
    /// Whether this computer is connected, and what it is called.
    pub(super) async fn computer(&self) -> Result<Computer, Refusal> {
        let output = self.run(&["status", "--peers=false", "--json"]).await?;
        // A stopped Tailscale can answer with a failure and still say why.
        let Ok(status) = serde_json::from_slice::<Status>(&output.stdout) else {
            return Err(match refusal(&output) {
                Refusal::Other => Refusal::Disconnected,
                known => known,
            });
        };
        let name = status
            .this
            .dns_name
            .trim_end_matches('.')
            .to_ascii_lowercase();
        if status.backend_state != "Running" || name.is_empty() {
            return Err(Refusal::Disconnected);
        }
        let certified = status
            .cert_domains
            .iter()
            .flatten()
            .any(|domain| domain.eq_ignore_ascii_case(&name));
        if !certified {
            return Err(Refusal::HttpsOff);
        }
        Ok(Computer {
            name,
            addresses: status.tailscale_ips.unwrap_or_default(),
        })
    }

    /// Everything Serve holds now.
    pub(super) async fn held(&self) -> Result<Held, Refusal> {
        let output = self.run(&["serve", "status", "--json"]).await?;
        if !output.success {
            return Err(refusal(&output));
        }
        serde_json::from_slice(&output.stdout).map_err(|_| Refusal::Other)
    }

    /// Carries `port` of this computer's private name to the page. The caller
    /// has read what Serve holds and found the port free.
    pub(super) async fn carry(&self, port: u16, page_port: u16) -> Result<(), Refusal> {
        let https = format!("--https={port}");
        self.change(&["serve", "--bg", &https, &target(page_port)])
            .await
    }

    /// Removes the one entry at the top of `port`, and no other.
    pub(super) async fn release(&self, port: u16) -> Result<(), Refusal> {
        let https = format!("--https={port}");
        self.change(&["serve", &https, "--set-path=/", "off"]).await
    }

    async fn change(&self, arguments: &[&str]) -> Result<(), Refusal> {
        let output = self.run(arguments).await?;
        if output.success {
            Ok(())
        } else {
            Err(refusal(&output))
        }
    }

    async fn run(&self, arguments: &[&str]) -> Result<Answer, Refusal> {
        #[cfg(test)]
        if let Self::Folder(folder) = self {
            return Ok(super::setup_tests::stand_in(folder, arguments));
        }
        let program = self.program().ok_or(Refusal::Missing)?;
        let mut command = Command::new(program);
        command
            .args(arguments)
            // Started outside a terminal, the macOS program opens its window
            // instead of answering unless this is set.
            .env("TAILSCALE_BE_CLI", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW);
        let output = tokio::time::timeout(LIMIT, command.output())
            .await
            .unwrap_or_else(|_| Err(ErrorKind::TimedOut.into()))
            .map_err(|error| unanswered(error.kind()))?;
        Ok(Answer {
            success: output.status.success(),
            stdout: output.stdout,
            stderr: output.stderr,
        })
    }

    fn program(&self) -> Option<PathBuf> {
        match self {
            Self::Installed => found(),
            #[cfg(any(test, feature = "sample-data"))]
            Self::At(program) => program.is_file().then(|| program.clone()),
            #[cfg(test)]
            Self::Folder(_) => None,
        }
    }
}

/// Tailscale's program on this computer, where its installers put it first.
fn found() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "tailscale.exe"
    } else {
        "tailscale"
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    installed()
        .into_iter()
        .chain(std::env::split_paths(&path).map(|folder| folder.join(name)))
        // A relative entry would name a different file in every folder.
        .find(|program| program.is_absolute() && program.is_file())
}

/// Why the program gave no answer at all.
fn unanswered(kind: ErrorKind) -> Refusal {
    if kind == ErrorKind::NotFound {
        return Refusal::Missing;
    }
    tracing::warn!(?kind, "Tailscale's program could not be run");
    Refusal::Other
}

/// Keeps a console window from flashing up at every call.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Where Tailscale's own installers put the program.
fn installed() -> Vec<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("ProgramFiles")
            .map(|folder| Path::new(&folder).join("Tailscale").join("tailscale.exe"))
            .into_iter()
            .collect()
    } else if cfg!(target_os = "macos") {
        vec![PathBuf::from(
            "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
        )]
    } else {
        vec![PathBuf::from("/usr/bin/tailscale")]
    }
}

/// Reads why Tailscale refused. Its program has no codes, only sentences.
fn refusal(output: &Answer) -> Refusal {
    let said = [output.stderr.as_slice(), output.stdout.as_slice()].concat();
    let said = String::from_utf8_lossy(&said).to_ascii_lowercase();
    if cfg!(unix) && (said.contains("access denied") || said.contains("--operator")) {
        Refusal::NotPermitted
    } else if said.contains("not enabled on your tailnet") {
        Refusal::HttpsOff
    } else if said.contains("failed to connect to local tailscale") {
        Refusal::Disconnected
    } else {
        Refusal::Other
    }
}

/// The few facts read from `tailscale status`. Everything else it says, the
/// person's sign-in included, is dropped here.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Status {
    #[serde(default)]
    backend_state: String,
    #[serde(default, rename = "Self")]
    this: ThisComputer,
    cert_domains: Option<Vec<String>>,
    #[serde(rename = "TailscaleIPs")]
    tailscale_ips: Option<Vec<IpAddr>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ThisComputer {
    #[serde(rename = "DNSName")]
    dns_name: String,
}
