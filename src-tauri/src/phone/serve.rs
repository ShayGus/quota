//! What Tailscale Serve holds, and which address Quota may use there.
//!
//! Setting an entry replaces whatever used that address, without asking. So
//! the list is read first, and an address that anything else uses is left
//! alone.

use std::collections::BTreeMap;

use serde::Deserialize;

/// The ports Quota asks for, the usual one first. Tailscale hands out a
/// certificate for any port, and these are the two people expect.
pub(super) const PORTS: [u16; 2] = [443, 8443];

/// The part of `tailscale serve status --json` that names addresses.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub(super) struct Held {
    #[serde(rename = "TCP")]
    tcp: BTreeMap<String, TcpEntry>,
    web: BTreeMap<String, WebEntry>,
    allow_funnel: BTreeMap<String, bool>,
    /// What a `tailscale serve` still open in a terminal holds.
    foreground: BTreeMap<String, Held>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct TcpEntry {
    #[serde(rename = "HTTPS")]
    https: bool,
    #[serde(rename = "TCPForward")]
    forward: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct WebEntry {
    handlers: BTreeMap<String, Handler>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Handler {
    proxy: String,
}

impl Held {
    /// The ports of `name` whose whole site is the page on `page_port`.
    pub(super) fn ours(&self, name: &str, page_port: u16) -> Vec<u16> {
        self.web
            .iter()
            .filter_map(|(address, site)| {
                let (host, port) = split(address)?;
                let root = site.handlers.get("/")?;
                let secure = self.tcp.get(&port.to_string())?.https;
                (secure
                    && host.eq_ignore_ascii_case(name)
                    && is_page(&root.proxy, page_port)
                    && !self.is_public(port))
                .then_some(port)
            })
            .collect()
    }

    /// Whether Funnel shows the page on `page_port` to the whole internet, at
    /// any address and by any kind of entry.
    pub(super) fn publishes(&self, page_port: u16) -> bool {
        self.everything().any(|held| {
            held.web.iter().any(|(address, site)| {
                split(address).is_some_and(|(_, port)| self.is_public(port))
                    && site
                        .handlers
                        .values()
                        .any(|handler| reaches(&handler.proxy, page_port))
            }) || held.tcp.iter().any(|(port, entry)| {
                port.parse().is_ok_and(|port| self.is_public(port))
                    && reaches(&entry.forward, page_port)
            })
        })
    }

    /// Whether anything at all uses `port`.
    pub(super) fn uses(&self, port: u16) -> bool {
        self.is_public(port)
            || self.everything().any(|held| {
                held.tcp.contains_key(&port.to_string())
                    || held.web.keys().any(|address| at_port(address, port))
            })
    }

    fn is_public(&self, port: u16) -> bool {
        self.everything().any(|held| {
            held.allow_funnel
                .iter()
                .any(|(address, public)| *public && at_port(address, port))
        })
    }

    fn everything(&self) -> impl Iterator<Item = &Self> {
        std::iter::once(self).chain(self.foreground.values())
    }
}

/// What Tailscale is told to carry to the page.
pub(super) fn target(page_port: u16) -> String {
    format!("http://127.0.0.1:{page_port}")
}

/// Whether `proxy` is exactly the page: this computer, its port, no path.
fn is_page(proxy: &str, page_port: u16) -> bool {
    proxy.strip_prefix("http://").is_some_and(|rest| {
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        split(rest).is_some_and(|(host, port)| {
            port == page_port && matches!(host, "127.0.0.1" | "localhost")
        })
    })
}

/// Whether `target`, in any of the forms Tailscale keeps, ends at the page.
fn reaches(target: &str, page_port: u16) -> bool {
    let rest = target.split_once("://").map_or(target, |(_, rest)| rest);
    rest.split('/')
        .next()
        .and_then(split)
        .is_some_and(|(_, port)| port == page_port)
}

fn at_port(address: &str, port: u16) -> bool {
    split(address).is_some_and(|(_, held)| held == port)
}

fn split(address: &str) -> Option<(&str, u16)> {
    let (host, port) = address.rsplit_once(':')?;
    Some((host, port.parse().ok()?))
}
