//! The Kimi CLI's session logs: `wire.jsonl` in each session's folder.
//!
//! The older CLI writes a `StatusUpdate` for each message; Kimi Code writes a
//! `usage.record` for each turn, and others that sum the session so far, which
//! are not counted.

use std::path::Path;

use chrono::{DateTime, Utc};
use quota_domain::tokens::TokenCounts;
use serde::Deserialize;

use super::{LogRecord, hashed, model_name};

#[derive(Deserialize)]
struct Line {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(rename = "usageScope")]
    scope: Option<String>,
    usage: Option<Turn>,
    /// Milliseconds since the Unix epoch.
    time: Option<i64>,
    model: Option<String>,
    message: Option<Message>,
    /// Seconds since the Unix epoch.
    timestamp: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Turn {
    input_other: Option<u64>,
    output: Option<u64>,
    input_cache_read: Option<u64>,
    input_cache_creation: Option<u64>,
}

#[derive(Deserialize)]
struct Message {
    #[serde(rename = "type")]
    kind: Option<String>,
    payload: Option<Payload>,
}

#[derive(Deserialize)]
struct Payload {
    message_id: Option<String>,
    token_usage: Option<Status>,
}

#[derive(Deserialize)]
struct Status {
    input_other: Option<u64>,
    output: Option<u64>,
    input_cache_read: Option<u64>,
    input_cache_creation: Option<u64>,
}

/// What names a log's session: the folders it is in, below `sessions`. A copy
/// of the folder elsewhere is the same session.
pub(super) fn session(path: &Path) -> String {
    let folders: Vec<_> = path
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    let start = folders
        .iter()
        .rposition(|name| name == "sessions")
        .map_or(0, |at| at + 1);
    folders
        .get(start..)
        .map(|names| names.join("/"))
        .unwrap_or_default()
}

pub(super) fn records(line: &str, session: &str, found: &mut Vec<LogRecord>) {
    if !line.contains("\"usage\"") && !line.contains("\"token_usage\"") {
        return;
    }
    let Ok(line) = serde_json::from_str::<Line>(line) else {
        return;
    };
    let record = if line.kind.as_deref() == Some("usage.record") {
        turn(line, session)
    } else {
        status(line, session)
    };
    found.extend(record.filter(|record| record.counts.any()));
}

fn turn(line: Line, session: &str) -> Option<LogRecord> {
    if line.scope.as_deref() != Some("turn") {
        return None;
    }
    let usage = line.usage?;
    let time = line.time?;
    let counts = TokenCounts::from_parts(
        usage.input_other,
        usage.output,
        usage.input_cache_read,
        usage.input_cache_creation,
    );
    let model = line
        .model
        .map(|name| name.trim_start_matches("kimi-code/").to_owned());
    Some(LogRecord {
        // A turn carries no identity, so its session, time and size are it.
        key: hashed(&[session, &time.to_string(), &format!("{counts:?}")]),
        at: DateTime::from_timestamp_millis(time)?,
        model: model_name(model),
        counts,
    })
}

fn status(line: Line, session: &str) -> Option<LogRecord> {
    let message = line.message?;
    if message.kind.as_deref() != Some("StatusUpdate") {
        return None;
    }
    let payload = message.payload?;
    let usage = payload.token_usage?;
    let at = seconds(line.timestamp?)?;
    let id = payload
        .message_id
        .unwrap_or_else(|| at.timestamp_millis().to_string());
    Some(LogRecord {
        key: hashed(&[session, &id]),
        at,
        model: None,
        counts: TokenCounts::from_parts(
            usage.input_other,
            usage.output,
            usage.input_cache_read,
            usage.input_cache_creation,
        ),
    })
}

/// A time written as seconds with a fraction.
fn seconds(seconds: f64) -> Option<DateTime<Utc>> {
    let since_epoch = std::time::Duration::try_from_secs_f64(seconds).ok()?;
    DateTime::from_timestamp_millis(i64::try_from(since_epoch.as_millis()).ok()?)
}
