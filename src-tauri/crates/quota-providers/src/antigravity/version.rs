//! Whether the installed program is new enough to be asked for usage.

use std::path::Path;

use quota_core::ports::{ClientProblem, ProviderError};
use tokio::time::Instant;

use super::home::{EmptyHome, Home};
use super::{problem, run};

/// The first version with `agy usage --json`. An older one takes those words
/// for a prompt and would spend the plan on answering them.
const MINIMUM: semver::Version = semver::Version::new(1, 5, 22);

/// Refuses a program that is older than Quota needs.
pub(super) async fn check(
    program: &Path,
    home: &EmptyHome,
    limit: Instant,
) -> Result<(), ProviderError> {
    let finished = run::run(program, &["--version"], Home::Empty(home), limit).await?;
    let text = String::from_utf8_lossy(&finished.output);
    let version = text
        .split_whitespace()
        .find_map(|word| semver::Version::parse(word.trim_start_matches('v')).ok())
        .filter(|_| finished.success)
        .ok_or_else(|| ProviderError::UnsupportedSchema {
            detail: "Antigravity's program did not say its version".to_owned(),
        })?;
    if version < MINIMUM {
        return Err(problem(ClientProblem::Outdated));
    }
    Ok(())
}
