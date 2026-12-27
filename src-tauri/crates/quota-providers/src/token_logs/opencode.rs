//! `OpenCode`'s session database, and the message files older versions wrote.
//!
//! The queries take the numbers out of each message inside `SQLite`, so no
//! message reaches this program. A copy of a message in a forked session has a
//! new identity but keeps its model and the millisecond it began, which is what
//! a message is counted by.

use std::path::{Path, PathBuf};
use std::str::FromStr;

use chrono::{DateTime, Utc};
use quota_domain::tokens::{TokenCounts, TokenLogSource};
use serde::Deserialize;
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection, SqliteRow};
use sqlx::{ConnectOptions, Row};

use super::places::wsl;
use super::{LogError, LogFile, LogRead, LogRecord, hashed, log_file, model_name, walk};

/// The provider whose replies Claude Code makes, and logs itself.
const LOGGED_BY_CLAUDE_CODE: &str = "claude-agent";

/// The message tables of the two database versions, each with the columns its
/// numbers are in: provider, model, time, input, output, reasoning, cache read,
/// cache write.
const TABLES: [(&str, &str); 2] = [
    (
        "message",
        "SELECT json_extract(data, '$.providerID'), json_extract(data, '$.modelID'), \
          json_extract(data, '$.time.created'), \
          json_extract(data, '$.tokens.input'), json_extract(data, '$.tokens.output'), \
          json_extract(data, '$.tokens.reasoning'), \
          json_extract(data, '$.tokens.cache.read'), json_extract(data, '$.tokens.cache.write') \
         FROM message \
         WHERE json_valid(data) AND json_extract(data, '$.time.created') >= ?",
    ),
    (
        "session_message",
        "SELECT COALESCE(json_extract(data, '$.model.providerID'), json_extract(data, '$.providerID')), \
          COALESCE(json_extract(data, '$.model.id'), json_extract(data, '$.model.modelID'), \
           json_extract(data, '$.modelID')), \
          json_extract(data, '$.time.created'), \
          json_extract(data, '$.tokens.input'), json_extract(data, '$.tokens.output'), \
          json_extract(data, '$.tokens.reasoning'), \
          json_extract(data, '$.tokens.cache.read'), json_extract(data, '$.tokens.cache.write') \
         FROM session_message \
         WHERE type IN ('assistant', 'compaction') \
          AND json_valid(data) AND json_extract(data, '$.time.created') >= ?",
    ),
];

/// One message's numbers, whichever way it was stored.
struct Numbers {
    provider: Option<String>,
    model: Option<String>,
    created: Option<i64>,
    input: Option<u64>,
    output: Option<u64>,
    reasoning: Option<u64>,
    cache_read: Option<u64>,
    cache_write: Option<u64>,
}

impl Numbers {
    fn record(self) -> Option<LogRecord> {
        if self.provider.as_deref() == Some(LOGGED_BY_CLAUDE_CODE) {
            return None;
        }
        let created = self.created?;
        // Reasoning is written beside the output, not in it.
        let output = self
            .output
            .and_then(|output| output.checked_add(self.reasoning.unwrap_or(0)));
        let counts = TokenCounts::from_parts(self.input, output, self.cache_read, self.cache_write);
        counts.any().then_some(LogRecord {
            key: hashed(&[
                &created.to_string(),
                self.provider.as_deref().unwrap_or_default(),
                self.model.as_deref().unwrap_or_default(),
            ]),
            at: DateTime::from_timestamp_millis(created)?,
            model: model_name(self.model),
            counts,
        })
    }
}

pub(super) fn files(folder: &Path, found: &mut Vec<LogFile>) {
    let is_database_name = |name: &str| {
        name == "opencode.db"
            || (name.starts_with("opencode-")
                && Path::new(name).extension().is_some_and(|end| end == "db"))
    };
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if !entry.file_name().to_str().is_some_and(is_database_name) {
            continue;
        }
        let path = entry.path();
        // New messages wait in the write-ahead log, beside an unchanged file.
        let waiting = log_file(beside(&path, "-wal"));
        found.extend(log_file(path).map(|file| match waiting {
            Some(waiting) => LogFile {
                size: file.size.saturating_add(waiting.size),
                modified_ms: file.modified_ms.max(waiting.modified_ms),
                ..file
            },
            None => file,
        }));
    }
    walk(
        &folder.join("storage").join("message"),
        1,
        |name| Path::new(name).extension().is_some_and(|end| end == "json"),
        found,
    );
}

fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

pub(super) fn is_database(source: TokenLogSource, path: &Path) -> bool {
    source == TokenLogSource::Opencode && path.extension().is_some_and(|end| end == "db")
}

/// Counts every message since `since`, over a connection that cannot write.
pub(super) async fn read(path: &Path, since: DateTime<Utc>) -> Result<Vec<LogRecord>, LogError> {
    let unreadable = |_| LogError::Unreadable;
    let mut connection = SqliteConnectOptions::from_str("sqlite://")
        .map_err(unreadable)?
        .filename(path)
        .read_only(true)
        // Windows cannot share a write-ahead log with a program inside WSL, so
        // such a database is read as its file stands, without the newest
        // messages. OpenCode moves them into the file as it goes.
        .immutable(wsl::distribution_of(path).is_some())
        .create_if_missing(false)
        .connect()
        .await
        .map_err(unreadable)?;
    let records = messages(&mut connection, since).await;
    if sqlx::Connection::close(connection).await.is_err() {
        tracing::debug!("an OpenCode database did not close cleanly");
    }
    records.map_err(unreadable)
}

async fn messages(
    connection: &mut SqliteConnection,
    since: DateTime<Utc>,
) -> Result<Vec<LogRecord>, sqlx::Error> {
    let mut records = Vec::new();
    for (table, query) in TABLES {
        let present: Option<i64> =
            sqlx::query_scalar("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?")
                .bind(table)
                .fetch_optional(&mut *connection)
                .await?;
        if present.is_none() {
            continue;
        }
        let rows = sqlx::query(query)
            .bind(since.timestamp_millis())
            .fetch_all(&mut *connection)
            .await?;
        records.extend(rows.iter().filter_map(|row| numbers(row).record()));
    }
    Ok(records)
}

/// A column of another type than expected is unknown, never zero.
fn numbers(row: &SqliteRow) -> Numbers {
    let text = |index: usize| row.try_get::<Option<String>, _>(index).ok().flatten();
    let whole = |index: usize| row.try_get::<Option<i64>, _>(index).ok().flatten();
    let count = |index: usize| whole(index).and_then(|count| u64::try_from(count).ok());
    Numbers {
        provider: text(0),
        model: text(1),
        created: whole(2),
        input: count(3),
        output: count(4),
        reasoning: count(5),
        cache_read: count(6),
        cache_write: count(7),
    }
}

/// One message, as versions before the database wrote it to a file.
#[derive(Deserialize)]
struct MessageFile {
    #[serde(rename = "providerID")]
    provider: Option<String>,
    #[serde(rename = "modelID")]
    model: Option<String>,
    time: Option<Time>,
    tokens: Option<Tokens>,
}

#[derive(Deserialize)]
struct Time {
    created: Option<i64>,
}

#[derive(Deserialize)]
struct Tokens {
    input: Option<u64>,
    output: Option<u64>,
    reasoning: Option<u64>,
    cache: Option<Cache>,
}

#[derive(Deserialize)]
struct Cache {
    read: Option<u64>,
    write: Option<u64>,
}

pub(super) fn read_message(path: &Path) -> Result<LogRead, LogError> {
    let text = std::fs::read(path).map_err(|_| LogError::Unreadable)?;
    let record = serde_json::from_slice::<MessageFile>(&text)
        .ok()
        .and_then(|message| {
            let tokens = message.tokens?;
            Numbers {
                provider: message.provider,
                model: message.model,
                created: message.time?.created,
                input: tokens.input,
                output: tokens.output,
                reasoning: tokens.reasoning,
                cache_read: tokens.cache.as_ref().and_then(|cache| cache.read),
                cache_write: tokens.cache.as_ref().and_then(|cache| cache.write),
            }
            .record()
        });
    Ok(LogRead {
        records: record.into_iter().collect(),
        offset: text.len() as u64,
    })
}
