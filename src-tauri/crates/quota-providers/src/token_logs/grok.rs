//! The Grok CLI's session logs, `sessions/<folder>/<session>/updates.jsonl`.
//!
//! Each finished turn is one `turn_completed` update. Its input includes what
//! was read from the cache, and its output includes reasoning.

use std::collections::BTreeMap;

use jiff::Timestamp;
use quota_domain::tokens::TokenCounts;
use serde::Deserialize;

use super::{LogRecord, hashed, model_name};

#[derive(Deserialize)]
struct Line {
    /// Seconds since the Unix epoch.
    timestamp: Option<i64>,
    params: Params,
}

#[derive(Deserialize)]
struct Params {
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    update: Update,
    #[serde(rename = "_meta")]
    meta: Option<Meta>,
}

#[derive(Deserialize)]
struct Update {
    #[serde(rename = "sessionUpdate")]
    kind: String,
    usage: Usage,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Meta {
    event_id: Option<String>,
    agent_timestamp_ms: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Usage {
    #[serde(flatten)]
    whole: Counts,
    #[serde(default)]
    model_usage: Option<BTreeMap<String, Counts>>,
}

#[derive(Clone, Copy, Deserialize)]
struct Counts {
    #[serde(rename = "inputTokens")]
    input: Option<u64>,
    #[serde(rename = "outputTokens")]
    output: Option<u64>,
    #[serde(rename = "cachedReadTokens")]
    cached_read: Option<u64>,
    #[serde(rename = "cacheCreationTokens")]
    cache_creation: Option<u64>,
}

impl From<Counts> for TokenCounts {
    fn from(counts: Counts) -> Self {
        let written = counts.cache_creation;
        let input = counts
            .input
            .zip(counts.cached_read)
            .and_then(|(all, read)| all.checked_sub(read)?.checked_sub(written.unwrap_or(0)));
        let whole = Self::from_parts(counts.input, counts.output, Some(0), Some(0));
        Self {
            total: whole.total,
            ..Self::from_parts(input, counts.output, counts.cached_read, written)
        }
    }
}

pub(super) fn records(line: &str, found: &mut Vec<LogRecord>) {
    if !line.contains("\"turn_completed\"") {
        return;
    }
    let Ok(Line { timestamp, params }) = serde_json::from_str::<Line>(line) else {
        return;
    };
    if params.update.kind != "turn_completed" {
        return;
    }
    let (event, millis) = params.meta.map_or((None, None), |meta| {
        (meta.event_id, meta.agent_timestamp_ms)
    });
    let at: Option<Timestamp> = millis
        .and_then(|millis| Timestamp::from_millisecond(millis).ok())
        .or_else(|| Timestamp::from_second(timestamp?).ok());
    let Some(at) = at else { return };
    let session = params.session_id.unwrap_or_default();
    let turn = event.unwrap_or_else(|| format!("{session} {}", at.as_millisecond()));
    let usage = params.update.usage;
    let models = usage.model_usage.unwrap_or_default();
    let parts: Vec<(Option<String>, Counts)> = if models.is_empty() {
        vec![(None, usage.whole)]
    } else {
        models
            .into_iter()
            .map(|(model, counts)| (Some(model), counts))
            .collect()
    };
    for (model, counts) in parts {
        let counts = TokenCounts::from(counts);
        if counts.any() {
            found.push(LogRecord {
                key: hashed(&[&turn, model.as_deref().unwrap_or_default()]),
                at,
                model: model_name(model),
                counts,
            });
        }
    }
}
