//! Which WSL distributions run now. Asking starts none of them.

use std::path::{Path, PathBuf};

/// The names of the running distributions; none on a system without WSL.
pub async fn running() -> Vec<String> {
    #[cfg(windows)]
    {
        ask().await.unwrap_or_default()
    }
    #[cfg(not(windows))]
    {
        std::future::ready(Vec::new()).await
    }
}

#[cfg(windows)]
async fn ask() -> Option<Vec<String>> {
    let program = PathBuf::from(std::env::var_os("SystemRoot")?)
        .join("System32")
        .join("wsl.exe");
    let mut command = tokio::process::Command::new(program);
    command
        .args(["--list", "--running", "--quiet"])
        .env("WSL_UTF8", "1")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0);
    let limit = std::time::Duration::from_secs(10);
    let output = tokio::time::timeout(limit, command.output())
        .await
        .ok()?
        .ok()?;
    output.status.success().then(|| names(&output.stdout))
}

/// The names in `wsl.exe`'s list, which older versions write as UTF-16.
#[cfg(any(windows, test))]
fn names(output: &[u8]) -> Vec<String> {
    let text: Vec<u8> = output.iter().copied().filter(|byte| *byte != 0).collect();
    String::from_utf8_lossy(&text)
        .lines()
        .map(|line| line.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}'))
        .filter(|name| !name.is_empty() && !name.contains(['\\', '/']))
        .map(str::to_owned)
        .collect()
}

/// The distribution a path is in, when it is one Windows reaches into WSL by.
#[must_use]
pub fn distribution_of(path: &Path) -> Option<String> {
    let text = path.to_str()?.replace('/', "\\");
    let mut parts = text.strip_prefix("\\\\")?.split('\\');
    let host = parts.next()?;
    let name = parts.next().filter(|name| !name.is_empty())?;
    ["wsl.localhost", "wsl$"]
        .iter()
        .any(|known| host.eq_ignore_ascii_case(known))
        .then(|| name.to_owned())
}

/// Whether a folder can be read without starting a distribution.
#[must_use]
pub fn is_awake(path: &Path, running: &[String]) -> bool {
    distribution_of(path).is_none_or(|name| {
        running
            .iter()
            .any(|other| other.eq_ignore_ascii_case(&name))
    })
}

/// The homes in a running distribution.
pub(super) fn homes(name: &str) -> Vec<PathBuf> {
    let root = PathBuf::from(format!("\\\\wsl.localhost\\{name}"));
    let mut homes: Vec<PathBuf> = std::fs::read_dir(root.join("home"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    homes.push(root.join("root"));
    homes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ask: read the WSL home only while WSL already runs.
    #[test]
    fn a_folder_in_a_stopped_distribution_is_not_read() {
        let running = names(b"U\0b\0u\0n\0t\0u\0\r\0\n\0");
        assert_eq!(running, ["Ubuntu"]);
        for awake in [
            r"\\wsl.localhost\Ubuntu\home\person\.claude\projects",
            r"\\wsl$\ubuntu\home\person\.claude\projects",
            r"C:\Users\person\.claude\projects",
            "/home/person/.claude/projects",
        ] {
            assert!(is_awake(Path::new(awake), &running), "{awake}");
        }
        let stopped = Path::new(r"\\wsl.localhost\Debian\home\person\.claude\projects");
        assert!(!is_awake(stopped, &running));
    }
}
