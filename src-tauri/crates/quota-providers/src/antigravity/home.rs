//! The home folder a run of Antigravity's program sees.
//!
//! The program starts every tool server its home configures, only to answer a
//! usage question. An empty home configures none.

use std::path::Path;

use quota_core::ports::ProviderError;
use tempfile::TempDir;

use super::places::{Places, STATE_FOLDER, UNIFIED_MARKER};

/// Which home a run sees. Both start in the empty folder, so no project's
/// settings apply either.
#[derive(Clone, Copy, Debug)]
pub(super) enum Home<'a> {
    /// The empty home.
    Empty(&'a EmptyHome),
    /// The person's own, for a sign-in the program keeps only as a file there.
    Person {
        /// Where the run starts.
        start: &'a EmptyHome,
        /// The person's home.
        home: &'a Path,
    },
}

impl Home<'_> {
    /// The folder the run starts in.
    pub(super) fn folder(&self) -> &Path {
        match self {
            Self::Empty(start) | Self::Person { start, .. } => start.0.path(),
        }
    }

    /// The variables that name the home to the program. In Windows `HOME` is
    /// not the person's own to begin with, so only the empty home sets it.
    pub(super) fn variables(&self) -> impl Iterator<Item = (&'static str, &Path)> {
        let (names, home): (&[&'static str], _) = match self {
            Self::Empty(empty) if cfg!(windows) => (&["USERPROFILE", "HOME"], empty.0.path()),
            Self::Person { home, .. } if cfg!(windows) => (&["USERPROFILE"], *home),
            Self::Empty(empty) => (&["HOME"], empty.0.path()),
            Self::Person { home, .. } => (&["HOME"], *home),
        };
        names.iter().map(move |name| (*name, home))
    }
}

/// A new empty folder only this person can open, removed after the run.
///
/// It is never a fixed path: the program runs the tool servers its home names,
/// so another user of the computer must not be able to prepare that home first.
#[derive(Debug)]
pub(super) struct EmptyHome(TempDir);

impl EmptyHome {
    /// Creates the home for one run.
    pub(super) async fn create(places: &Places) -> Result<Self, ProviderError> {
        let places = places.clone();
        tokio::task::spawn_blocking(move || prepare(&places))
            .await
            .map_err(|_| unusable())?
            .map_err(|_| unusable())
    }

    /// Removes the home, once every process of the run is gone.
    pub(super) async fn remove(self) {
        let removed = tokio::task::spawn_blocking(move || self.0.close()).await;
        if !matches!(removed, Ok(Ok(()))) {
            tracing::warn!("the folder Antigravity's program ran in could not be removed");
        }
    }
}

fn unusable() -> ProviderError {
    ProviderError::Transient {
        detail: "the folder Antigravity's program runs in could not be made".to_owned(),
    }
}

fn prepare(places: &Places) -> std::io::Result<EmptyHome> {
    let home = tempfile::Builder::new()
        .prefix("quota-antigravity-")
        .tempdir()?;
    if let Some(profile) = places.profile() {
        mirror_marker(profile, home.path())?;
        #[cfg(target_os = "macos")]
        link_keychains(profile, home.path())?;
    }
    Ok(EmptyHome(home))
}

/// Repeats the person's marker, empty. Without it the program reports a
/// sign-in kept in the system credential store as signed out.
fn mirror_marker(profile: &Path, home: &Path) -> std::io::Result<()> {
    let Ok(marker) = std::fs::metadata(profile.join(STATE_FOLDER).join(UNIFIED_MARKER)) else {
        return Ok(());
    };
    let state = home.join(STATE_FOLDER);
    std::fs::create_dir(&state)?;
    let copy = state.join(UNIFIED_MARKER);
    if marker.is_dir() {
        std::fs::create_dir(copy)
    } else {
        std::fs::File::create_new(copy).map(drop)
    }
}

/// macOS finds the login keychain through the home folder, so an empty home
/// alone would hide the program's own sign-in from it.
#[cfg(target_os = "macos")]
fn link_keychains(profile: &Path, home: &Path) -> std::io::Result<()> {
    let library = home.join("Library");
    std::fs::create_dir(&library)?;
    std::os::unix::fs::symlink(
        profile.join("Library").join("Keychains"),
        library.join("Keychains"),
    )
}
