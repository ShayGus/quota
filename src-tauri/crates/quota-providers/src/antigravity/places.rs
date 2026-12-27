//! Where Antigravity's program and its sign-in are on this computer.

use std::path::{Path, PathBuf};

use crate::platform::{self, Lookup, Platform};

/// The folder in a home that Antigravity keeps everything of its own in.
pub(super) const STATE_FOLDER: &str = ".gemini";

/// The empty entry whose presence tells the program, from 1.5.30, that this
/// home's sign-in is in the system credential store.
pub(super) const UNIFIED_MARKER: &str = "antigravity-unified-session";

/// The parts of the environment a run depends on.
#[derive(Clone, Debug)]
pub(super) struct Places {
    path: Option<String>,
    profile: Option<PathBuf>,
    /// Where the installer puts the program, from the documented folder.
    installed: Option<PathBuf>,
}

impl Places {
    /// Reads the places from an environment.
    pub(super) fn of(platform: &dyn Platform, lookup: Lookup<'_>) -> Self {
        let profile = platform.user_profile(lookup);
        let installed = if cfg!(windows) {
            platform::variable(lookup, "LOCALAPPDATA").map(|data| data.join("agy").join("bin"))
        } else {
            profile.as_ref().map(|home| home.join(".local").join("bin"))
        };
        Self {
            path: lookup("PATH"),
            profile,
            installed,
        }
    }

    /// The program, from `PATH` first and then the installer's folder. A
    /// relative entry is skipped: it would name a different file per folder.
    pub(super) fn program(&self, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
        let name = if cfg!(windows) { "agy.exe" } else { "agy" };
        let on_path = self.path.iter().flat_map(std::env::split_paths);
        on_path
            .chain(self.installed.clone())
            .map(|folder| folder.join(name))
            .find(|candidate| candidate.is_absolute() && exists(candidate))
    }

    /// The person's own home.
    pub(super) fn profile(&self) -> Option<&Path> {
        self.profile.as_deref()
    }

    /// The person's home, when the program keeps a sign-in as a file there.
    /// Only the file's presence is looked at.
    pub(super) fn home_with_sign_in_file(&self) -> Option<&Path> {
        self.profile().filter(|home| {
            home.join(STATE_FOLDER)
                .join("antigravity-cli")
                .join("antigravity-oauth-token")
                .is_file()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        PathBuf::from(if cfg!(windows) {
            r"C:\home"
        } else {
            "/home/person"
        })
    }

    fn name() -> &'static str {
        if cfg!(windows) { "agy.exe" } else { "agy" }
    }

    fn places(path: Option<&Path>) -> Places {
        let path = path.map(|folder| folder.to_string_lossy().into_owned());
        let lookup = move |key: &str| match key {
            "PATH" => path.clone(),
            "HOME" | "USERPROFILE" => Some(root().to_string_lossy().into_owned()),
            "LOCALAPPDATA" => Some(root().join("Local").to_string_lossy().into_owned()),
            _ => None,
        };
        Places::of(platform::system(), &lookup)
    }

    /// The accepted plan: `PATH` first, then the installer's folder.
    #[test]
    fn the_path_wins_over_the_installer_folder() {
        let tools = root().join("tools");
        assert_eq!(
            places(Some(&tools)).program(|_| true),
            Some(tools.join(name()))
        );
    }

    /// The accepted plan: `%LOCALAPPDATA%\agy\bin` in Windows, `~/.local/bin`
    /// elsewhere.
    #[test]
    fn the_installer_folder_is_the_fallback() {
        let folder = if cfg!(windows) {
            root().join("Local").join("agy").join("bin")
        } else {
            root().join(".local").join("bin")
        };
        let expected = folder.join(name());
        let found = places(Some(&root().join("tools"))).program(|file| file == expected);
        assert_eq!(found, Some(expected));
    }

    /// The accepted plan runs only Google's program: a folder that moves with
    /// the working directory could hold another.
    #[test]
    fn a_relative_path_entry_is_never_run() {
        let found = places(Some(Path::new("tools"))).program(|file| file.starts_with("tools"));
        assert_eq!(found, None);
    }
}
