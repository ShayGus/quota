//! What the phone page's settings may hold.

use std::net::Ipv4Addr;

use quota_contracts::{CommandError, PhonePageSettings};
use quota_core::ports::PhonePageConfig;

use super::invalid;

/// A port no registered service uses, outside the range systems hand out.
const DEFAULT_PORT: u16 = 47_823;
/// Ports below this need an administrator on most systems.
const LOWEST_PORT: u16 = 1024;
const MAX_HOST_NAMES: usize = 5;
/// How many ports after the usual one are tried before the first pairing.
const SPARE_PORTS: u16 = 10;
/// What a typed address keeps in front when it is not HTTPS. One without it is,
/// as every address an earlier version saved was.
const PLAIN: &str = "http://";

/// The settings before the page was ever set up.
pub(super) const fn unset() -> PhonePageConfig {
    PhonePageConfig {
        enabled: false,
        port: DEFAULT_PORT,
        host_names: Vec::new(),
        tailscale_login: None,
    }
}

pub(super) fn shown(config: &PhonePageConfig) -> PhonePageSettings {
    PhonePageSettings {
        enabled: config.enabled,
        port: config.port,
        host_names: config.host_names.clone(),
    }
}

/// The ports to try when the page is turned on. Only a page nobody chose a
/// port for and no phone knows yet may move by itself.
pub(super) fn ports(config: &PhonePageConfig, has_phones: bool) -> std::ops::RangeInclusive<u16> {
    let fresh = config.port == DEFAULT_PORT && config.host_names.is_empty() && !has_phones;
    let spare = if fresh { SPARE_PORTS } else { 0 };
    config.port..=config.port.saturating_add(spare)
}

/// The saved settings with what the person asked for, each typed address
/// reduced to what a browser would keep of it. The sign-in limit, which
/// Settings cannot set, is kept.
pub(super) fn changed(
    old: &PhonePageConfig,
    requested: &PhonePageSettings,
) -> Result<PhonePageConfig, CommandError> {
    if requested.port < LOWEST_PORT {
        return Err(invalid("port", "Use a port from 1024 to 65535."));
    }
    let mut host_names: Vec<String> = Vec::new();
    for typed in &requested.host_names {
        if typed.trim().is_empty() {
            continue;
        }
        let address = address(typed).ok_or_else(|| {
            invalid(
                "host_names",
                "Use an address such as https://quota.example.com.",
            )
        })?;
        if !host_names.contains(&address) {
            host_names.push(address);
        }
    }
    if host_names.len() > MAX_HOST_NAMES {
        return Err(invalid("host_names", "Use at most five addresses."));
    }
    Ok(PhonePageConfig {
        enabled: requested.enabled,
        port: requested.port,
        host_names,
        tailscale_login: old.tailscale_login.clone(),
    })
}

/// The address to save for a typed one, or `None` when it is not one.
///
/// People paste what their browser shows, so a path is dropped rather than
/// refused.
fn address(typed: &str) -> Option<String> {
    let typed = typed.trim().to_ascii_lowercase();
    let (scheme, rest) = typed.split_once("://").unwrap_or(("https", &typed));
    let (prefix, usual_port) = match scheme {
        "https" => ("", 443),
        "http" => (PLAIN, 80),
        _ => return None,
    };
    let authority = rest.split(['/', '?', '#']).next()?;
    let name = name_of(authority)?;
    let port = authority
        .split_once(':')
        .and_then(|(_, port)| port.parse().ok())
        .filter(|port| *port != usual_port)
        .map(|port: u16| format!(":{port}"))
        .unwrap_or_default();
    let valid = name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        });
    valid.then(|| format!("{prefix}{name}{port}"))
}

/// The whole address a phone opens for a saved one.
pub(super) fn url(saved: &str) -> String {
    if saved.starts_with(PLAIN) {
        format!("{saved}/")
    } else {
        format!("https://{saved}/")
    }
}

/// Whether the page answers a request for `name`.
///
/// This stops a web page that points its own name at this computer from asking
/// for the page through the visitor's browser. Such a page needs a name it
/// controls, so a bare number is safe, and so is a name only Tailscale can
/// point anywhere.
pub(super) fn answers_to(config: &PhonePageConfig, name: &str) -> bool {
    name.parse::<Ipv4Addr>().is_ok()
        || is_tailscale_name(&name.to_ascii_lowercase())
        || config
            .host_names
            .iter()
            .filter_map(|saved| name_of(saved.strip_prefix(PLAIN).unwrap_or(saved)))
            .any(|own| own.eq_ignore_ascii_case(name))
}

/// Whether `name`, in lowercase, is one Tailscale gives a computer.
pub(super) fn is_tailscale_name(name: &str) -> bool {
    name.ends_with(".ts.net")
}

/// The name in `authority`, a host with or without a port, or `None` when what
/// follows the name is not a port.
pub(super) fn name_of(authority: &str) -> Option<&str> {
    let Some((name, port)) = authority.split_once(':') else {
        return Some(authority);
    };
    // Parsing alone would take a sign, as in `+443`.
    let digits = port.bytes().all(|byte| byte.is_ascii_digit());
    (digits && port.parse::<u16>().is_ok_and(|port| port > 0)).then_some(name)
}

/// Why the page could not be served, in words a person can act on.
pub(super) fn listen_failure(error: &std::io::Error, port: u16) -> String {
    if error.kind() == std::io::ErrorKind::AddrInUse {
        format!("Another program is using port {port}. Choose another port.")
    } else {
        format!("This computer would not open port {port}. Choose another port.")
    }
}
