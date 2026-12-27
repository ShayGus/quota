//! What the phone page's settings may hold.

use quota_contracts::{CommandError, PhonePageSettings};
use quota_core::ports::PhonePageConfig;

use super::invalid;

/// A port no registered service uses, outside the range systems hand out.
const DEFAULT_PORT: u16 = 47_823;
/// Ports below this need an administrator on most systems.
const LOWEST_PORT: u16 = 1024;
/// The port of an address that names none.
const HTTPS_PORT: u16 = 443;
const MAX_HOST_NAMES: usize = 5;
/// How many ports after the usual one are tried before the first setup.
const SPARE_PORTS: u16 = 10;
/// What every name Tailscale gives a computer ends with.
const TAILSCALE_SUFFIX: &str = ".ts.net";

/// The settings before the page was ever set up.
pub(super) const fn unset() -> PhonePageConfig {
    PhonePageConfig {
        enabled: false,
        port: DEFAULT_PORT,
        host_names: Vec::new(),
        tailscale_login: None,
        tailscale_address: None,
    }
}

/// Whether Tailscale gives the address. An earlier version asked people to type
/// the name Tailscale printed, so such a name alone means Tailscale too.
fn on_tailscale(config: &PhonePageConfig) -> bool {
    typed_address(config).is_none()
}

/// Whether the page is on and Tailscale carries it.
pub(super) fn uses_tailscale(config: &PhonePageConfig) -> bool {
    config.enabled && on_tailscale(config)
}

/// The address of the person's own network that a phone opens.
pub(super) fn typed_address(config: &PhonePageConfig) -> Option<&str> {
    config
        .host_names
        .iter()
        .map(String::as_str)
        .find(|address| !is_tailscale(address))
}

fn is_tailscale(address: &str) -> bool {
    name_of(address).is_some_and(|name| name.ends_with(TAILSCALE_SUFFIX))
}

/// The name Tailscale may hold an entry of Quota's under.
pub(super) fn tailscale_name(config: &PhonePageConfig) -> Option<&str> {
    let typed = config.host_names.iter().find(|name| is_tailscale(name));
    config
        .tailscale_address
        .as_ref()
        .or(typed)
        .and_then(|address| name_of(address))
}

/// Every address the page answers at.
pub(super) fn addresses(config: &PhonePageConfig) -> Vec<&str> {
    let found = config
        .tailscale_address
        .as_deref()
        .filter(|_| on_tailscale(config));
    config
        .host_names
        .iter()
        .map(String::as_str)
        .chain(found)
        .collect()
}

/// The ports the page may take, the first free one winning. Only a page that
/// never had an address moves by itself: nothing points at its port yet.
pub(super) fn ports(config: &PhonePageConfig) -> std::ops::RangeInclusive<u16> {
    let fresh = config.port == DEFAULT_PORT && addresses(config).is_empty();
    let spare = if fresh { SPARE_PORTS } else { 0 };
    config.port..=config.port.saturating_add(spare)
}

pub(super) fn shown(config: &PhonePageConfig) -> PhonePageSettings {
    PhonePageSettings {
        enabled: config.enabled,
        port: config.port,
        host_names: if on_tailscale(config) {
            Vec::new()
        } else {
            config.host_names.clone()
        },
    }
}

/// The saved settings with what the person asked for. What Settings cannot
/// change is kept: the sign-in limit, and the address Tailscale holds.
pub(super) fn changed(old: &PhonePageConfig, requested: PhonePageSettings) -> PhonePageConfig {
    PhonePageConfig {
        enabled: requested.enabled,
        port: requested.port,
        host_names: requested.host_names,
        tailscale_login: old.tailscale_login.clone(),
        tailscale_address: old.tailscale_address.clone(),
    }
}

/// Checks what the person typed and reduces each address to its name and port.
pub(super) fn validated(settings: &PhonePageSettings) -> Result<PhonePageSettings, CommandError> {
    if settings.port < LOWEST_PORT {
        return Err(invalid("port", "Use a port from 1024 to 65535."));
    }
    let mut host_names: Vec<String> = Vec::new();
    for typed in &settings.host_names {
        if typed.trim().is_empty() {
            continue;
        }
        let address = address(typed)
            .ok_or_else(|| invalid("host_names", "Use an address such as quota.example.com."))?;
        if !host_names.contains(&address) {
            host_names.push(address);
        }
    }
    if host_names.len() > MAX_HOST_NAMES {
        return Err(invalid("host_names", "Use at most five addresses."));
    }
    Ok(PhonePageSettings {
        enabled: settings.enabled,
        port: settings.port,
        host_names,
    })
}

/// The lowercase name in a typed address, with its port when a browser would
/// show it, or `None` when there is none.
///
/// People paste what their browser shows, so a scheme and path are dropped
/// rather than refused.
fn address(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let address = typed.split_once("://").map_or(typed, |(_, rest)| rest);
    let authority = address.split(['/', '?', '#']).next()?;
    let name = name_of(authority)?.to_ascii_lowercase();
    let port = authority
        .split_once(':')
        .and_then(|(_, port)| port.parse().ok())
        .unwrap_or(HTTPS_PORT);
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
    valid.then(|| joined(&name, port))
}

/// `name` with `port`, which is left out when it is the one a browser assumes.
pub(super) fn joined(name: &str, port: u16) -> String {
    if port == HTTPS_PORT {
        name.to_owned()
    } else {
        format!("{name}:{port}")
    }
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
