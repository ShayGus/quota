//! Where the tools keep their logs, and which of those folders exist.
//!
//! Only a folder that is there is suggested. Inside WSL that is asked of a
//! distribution only while it runs: reading one of its files would start it.

pub mod wsl;

use std::path::{Path, PathBuf};

use quota_domain::tokens::TokenLogSource;

use crate::credentials::process_lookup;
use crate::platform::{self, Lookup};

/// Every log folder found on this computer: in the person's home, where the
/// tools' own environment variables point, and in the homes of each running WSL
/// distribution.
pub async fn found() -> Vec<(TokenLogSource, PathBuf)> {
    let running = wsl::running().await;
    tokio::task::spawn_blocking(move || {
        let home = platform::system().user_profile(&process_lookup);
        let mut places = home.map_or_else(Vec::new, |home| at_home(&process_lookup, &home));
        for home in running.iter().flat_map(|name| wsl::homes(name)) {
            // The variables are this system's, not the distribution's.
            places.extend(at_home(&|_| None, &home));
        }
        places.retain(|(_, folder)| folder.is_dir());
        places
    })
    .await
    .unwrap_or_default()
}

/// Every folder the tools could log to for one home.
fn at_home(lookup: Lookup<'_>, home: &Path) -> Vec<(TokenLogSource, PathBuf)> {
    use TokenLogSource::{ClaudeCode, Grok, Kimi, Opencode};
    let or_home = |name: &str, inside: &[&str]| {
        platform::variable(lookup, name).unwrap_or_else(|| {
            inside
                .iter()
                .fold(home.to_owned(), |at, part| at.join(part))
        })
    };
    let mut places = vec![
        (ClaudeCode, home.join(".claude").join("projects")),
        (
            ClaudeCode,
            or_home("XDG_CONFIG_HOME", &[".config"])
                .join("claude")
                .join("projects"),
        ),
        (
            Opencode,
            or_home("XDG_DATA_HOME", &[".local", "share"]).join("opencode"),
        ),
        (Kimi, home.join(".kimi").join("sessions")),
        (Kimi, home.join(".kimi-code").join("sessions")),
        (Grok, or_home("GROK_HOME", &[".grok"]).join("sessions")),
    ];
    for (source, name, inside) in [
        (ClaudeCode, "CLAUDE_CONFIG_DIR", Some("projects")),
        (Opencode, "OPENCODE_DATA_DIR", None),
        (Kimi, "KIMI_DATA_DIR", Some("sessions")),
    ] {
        let listed = lookup(name).unwrap_or_default();
        for folder in listed.split(',').map(str::trim).filter(|at| !at.is_empty()) {
            let folder = PathBuf::from(folder);
            places.push((
                source,
                match inside {
                    Some(inside) if !folder.ends_with(inside) => folder.join(inside),
                    _ => folder,
                },
            ));
        }
    }
    let mut unique = Vec::with_capacity(places.len());
    for place in places {
        if !unique.contains(&place) {
            unique.push(place);
        }
    }
    unique
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ask: suggest the folders each tool logs to, its own variables first.
    #[test]
    fn a_tool_s_own_variable_adds_its_folder_beside_the_default() {
        let lookup = |name: &str| match name {
            "CLAUDE_CONFIG_DIR" => Some("/work/claude, /old/projects".to_owned()),
            "GROK_HOME" => Some("/work/grok".to_owned()),
            _ => None,
        };
        let places = at_home(&lookup, Path::new("/home/person"));
        let of = |wanted| {
            places
                .iter()
                .filter(|(source, _)| *source == wanted)
                .map(|(_, folder)| folder.as_path())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            of(TokenLogSource::ClaudeCode),
            [
                "/home/person/.claude/projects",
                "/home/person/.config/claude/projects",
                "/work/claude/projects",
                "/old/projects"
            ]
            .map(Path::new)
        );
        assert_eq!(of(TokenLogSource::Grok), [Path::new("/work/grok/sessions")]);
        assert_eq!(
            of(TokenLogSource::Opencode),
            [Path::new("/home/person/.local/share/opencode")]
        );
    }
}
