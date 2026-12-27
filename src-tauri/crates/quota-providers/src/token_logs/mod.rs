//! Counting tokens from the logs coding tools keep on this computer.
//!
//! Each reader takes four things from a log: token numbers, the model, the
//! time, and the identity that tells one reply from another, which is hashed
//! before it leaves this module. The types a line is decoded into have no field
//! for a prompt, a reply or a path, so none can be kept, logged or shown.
//! Nothing is estimated from the length of any text.
//!
//! The formats are the tools' own and undocumented; `docs/providers.md` says
//! where each was learned. A line a reader does not know is passed over.

mod claude_code;
mod grok;
mod kimi;
mod lines;
mod opencode;
pub mod places;

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use chrono::{DateTime, Utc};
use quota_domain::tokens::{TokenCounts, TokenLogSource};
use ring::digest;

/// How deep below its folder a tool keeps a log. It bounds a walk.
const MAX_DEPTH: usize = 8;

/// One log file. Its path stays in this crate.
#[derive(Clone)]
pub struct LogFile {
    /// A hash of its path, to know it again by.
    pub key: String,
    /// Its size in bytes.
    pub size: u64,
    /// When it last changed, in milliseconds since the Unix epoch.
    pub modified_ms: i64,
    path: PathBuf,
}

impl std::fmt::Debug for LogFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LogFile")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

/// One counted reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogRecord {
    /// A hash of the identity the tool gave it.
    pub key: String,
    /// When it was made.
    pub at: DateTime<Utc>,
    /// The model that made it.
    pub model: Option<String>,
    /// Its tokens.
    pub counts: TokenCounts,
}

/// What one read of one file gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogRead {
    /// The replies it counted.
    pub records: Vec<LogRecord>,
    /// Where the next read starts.
    pub offset: u64,
}

/// Why a folder or a file could not be read. It names no path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LogError {
    /// The folder is not there.
    #[error("the log folder does not exist")]
    Missing,
    /// It is there and could not be read.
    #[error("the log could not be read")]
    Unreadable,
}

/// Every log file in a tool's folder.
///
/// # Errors
/// [`LogError`] when the folder is missing or cannot be listed. A folder inside
/// it that cannot be listed is passed over.
pub async fn files(source: TokenLogSource, folder: &Path) -> Result<Vec<LogFile>, LogError> {
    let folder = folder.to_owned();
    blocking(move || {
        if !folder.is_dir() {
            return Err(LogError::Missing);
        }
        std::fs::read_dir(&folder).map_err(|_| LogError::Unreadable)?;
        let mut found = Vec::new();
        if source == TokenLogSource::Opencode {
            opencode::files(&folder, &mut found);
        } else {
            let wanted: fn(&str) -> bool = match source {
                TokenLogSource::Kimi => |name| name == "wire.jsonl",
                TokenLogSource::Grok => |name| name == "updates.jsonl",
                _ => |name| {
                    Path::new(name)
                        .extension()
                        .is_some_and(|end| end == "jsonl")
                },
            };
            walk(&folder, MAX_DEPTH, wanted, &mut found);
        }
        Ok(found)
    })
    .await
}

/// Counts what a file gained since `from`, an offset an earlier read gave.
///
/// A database is read whole from `since` on, because it changes in place.
///
/// # Errors
/// [`LogError`] when the file cannot be opened or read.
pub async fn read(
    source: TokenLogSource,
    file: &LogFile,
    from: u64,
    since: DateTime<Utc>,
) -> Result<LogRead, LogError> {
    let path = file.path.clone();
    if opencode::is_database(source, &path) {
        return Ok(LogRead {
            records: opencode::read(&path, since).await?,
            offset: file.size,
        });
    }
    blocking(move || match source {
        TokenLogSource::ClaudeCode => lines::read(&path, from, claude_code::records),
        TokenLogSource::Kimi => {
            let session = kimi::session(&path);
            lines::read(&path, from, |line, out| kimi::records(line, &session, out))
        }
        TokenLogSource::Grok => lines::read(&path, from, grok::records),
        TokenLogSource::Opencode => opencode::read_message(&path),
    })
    .await
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, LogError> + Send + 'static,
) -> Result<T, LogError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| LogError::Unreadable)?
}

/// Collects matching files, never following a link out of the folder.
fn walk(folder: &Path, depth: usize, wanted: fn(&str) -> bool, found: &mut Vec<LogFile>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if depth > 0 {
                walk(&entry.path(), depth - 1, wanted, found);
            }
        } else if kind.is_file() && entry.file_name().to_str().is_some_and(wanted) {
            found.extend(log_file(entry.path()));
        }
    }
}

fn log_file(path: PathBuf) -> Option<LogFile> {
    let data = std::fs::metadata(&path).ok()?;
    let modified = data.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(LogFile {
        key: hashed(&[&path.to_string_lossy()]),
        size: data.len(),
        modified_ms: i64::try_from(modified.as_millis()).ok()?,
        path,
    })
}

/// A short hash of the parts of an identity. The parts are kept apart, so two
/// identities that only join to the same text stay two.
fn hashed(parts: &[&str]) -> String {
    let mut context = digest::Context::new(&digest::SHA256);
    for part in parts {
        context.update(part.as_bytes());
        context.update(&[0]);
    }
    context
        .finish()
        .as_ref()
        .iter()
        .take(16)
        .fold(String::with_capacity(32), |mut text, byte| {
            for nibble in [byte >> 4, byte & 15] {
                text.extend(char::from_digit(u32::from(nibble), 16));
            }
            text
        })
}

/// A model's name, without surrounding space, or `None` for an empty one.
fn model_name(name: Option<String>) -> Option<String> {
    name.map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
}
