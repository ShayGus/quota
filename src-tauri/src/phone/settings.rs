//! What the phone page's settings may hold.

use quota_contracts::{CommandError, PhonePageSettings};
use quota_core::ports::PhonePageConfig;

use super::invalid;

/// A port no registered service uses, outside the range systems hand out.
const DEFAULT_PORT: u16 = 47_823;
/// Ports below this need an administrator on most systems.
const LOWEST_PORT: u16 = 1024;
const MAX_HOST_NAMES: usize = 5;
const MAX_LOGIN: usize = 254;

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
        tailscale_login: config.tailscale_login.clone(),
    }
}

/// Checks what the person typed and reduces each address to its name.
pub(super) fn validated(settings: PhonePageSettings) -> Result<PhonePageConfig, CommandError> {
    if settings.port < LOWEST_PORT {
        return Err(invalid("port", "Use a port from 1024 to 65535."));
    }
    let mut host_names: Vec<String> = Vec::new();
    for typed in &settings.host_names {
        if typed.trim().is_empty() {
            continue;
        }
        let name = host_name(typed).ok_or_else(|| {
            invalid(
                "host_names",
                "Use an address such as my-computer.example.ts.net.",
            )
        })?;
        if !host_names.contains(&name) {
            host_names.push(name);
        }
    }
    if host_names.len() > MAX_HOST_NAMES {
        return Err(invalid("host_names", "Use at most five addresses."));
    }
    let tailscale_login = settings
        .tailscale_login
        .map(|login| login.trim().to_owned())
        .filter(|login| !login.is_empty());
    let readable = tailscale_login.as_deref().is_none_or(|login| {
        login.len() <= MAX_LOGIN && login.bytes().all(|b| b.is_ascii_graphic())
    });
    if !readable {
        return Err(invalid(
            "tailscale_login",
            "Use the sign-in name Tailscale shows, without spaces.",
        ));
    }
    Ok(PhonePageConfig {
        enabled: settings.enabled,
        port: settings.port,
        host_names,
        tailscale_login,
    })
}

/// The bare lowercase name in a typed address, or `None` when there is none.
///
/// People paste what their browser shows, so a scheme, port, and path are
/// dropped rather than refused.
fn host_name(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let address = typed.split_once("://").map_or(typed, |(_, rest)| rest);
    let authority = address.split(['/', '?', '#']).next()?;
    let name = name_of(authority)?.to_ascii_lowercase();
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
    valid.then_some(name)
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
