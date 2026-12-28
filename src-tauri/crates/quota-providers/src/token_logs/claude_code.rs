//! Claude Code's session transcripts, `projects/<project>/<session>.jsonl`.
//!
//! One reply is written on several lines while it grows, and again in the file
//! of every session resumed or forked from it. Its message identity is the same
//! in all of them, so that is what it is counted by.

use jiff::Timestamp;
use quota_domain::tokens::TokenCounts;
use serde::Deserialize;

use super::{LogRecord, hashed, model_name};

/// The shortest message identity taken as unique on its own. A gateway may
/// number its replies `msg_1`, `msg_2` in every session.
const UNIQUE_ID: usize = 20;

/// The model name Claude Code writes on a reply it made itself.
const NOT_A_MODEL: &str = "<synthetic>";

#[derive(Deserialize)]
struct Reply {
    timestamp: Option<Timestamp>,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    message: Message,
}

/// A sub-agent's reply, repeated inside its parent's progress line.
#[derive(Deserialize)]
struct Progress {
    timestamp: Option<Timestamp>,
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    data: ProgressData,
}

#[derive(Deserialize)]
struct ProgressData {
    message: Reply,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    model: Option<String>,
    usage: Usage,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(flatten)]
    counts: Counts,
    #[serde(default)]
    iterations: Option<Vec<Iteration>>,
}

#[derive(Clone, Copy, Deserialize)]
struct Counts {
    #[serde(rename = "input_tokens")]
    input: Option<u64>,
    #[serde(rename = "output_tokens")]
    output: Option<u64>,
    #[serde(rename = "cache_creation_input_tokens")]
    cache_creation: Option<u64>,
    #[serde(rename = "cache_read_input_tokens")]
    cache_read: Option<u64>,
}

/// One step of a reply. An advisor's steps are not in the reply's own counts.
#[derive(Deserialize)]
struct Iteration {
    #[serde(rename = "type")]
    kind: Option<String>,
    model: Option<String>,
    #[serde(flatten)]
    counts: Counts,
}

impl From<Counts> for TokenCounts {
    fn from(counts: Counts) -> Self {
        Self::from_parts(
            counts.input,
            counts.output,
            counts.cache_read,
            counts.cache_creation,
        )
    }
}

pub(super) fn records(line: &str, found: &mut Vec<LogRecord>) {
    if !line.contains("\"usage\"") {
        return;
    }
    let reply = serde_json::from_str::<Reply>(line).ok().or_else(|| {
        let progress: Progress = serde_json::from_str(line).ok()?;
        let reply = progress.data.message;
        Some(Reply {
            timestamp: reply.timestamp.or(progress.timestamp),
            session_id: reply.session_id.or(progress.session_id),
            ..reply
        })
    });
    if let Some(reply) = reply {
        count(reply, found);
    }
}

fn count(reply: Reply, found: &mut Vec<LogRecord>) {
    let (Some(at), Some(id)) = (reply.timestamp, reply.message.id) else {
        return;
    };
    let key = |step: &str| {
        if id.len() >= UNIQUE_ID {
            return hashed(&[&id, step]);
        }
        let request = reply.request_id.as_deref().unwrap_or_default();
        let session = reply.session_id.as_deref().unwrap_or_default();
        hashed(&[
            &id,
            step,
            request,
            session,
            &quota_domain::instant::offset_text(at),
        ])
    };
    let mut add = |step: &str, model: Option<String>, counts: Counts| {
        let counts = TokenCounts::from(counts);
        if counts.any() {
            found.push(LogRecord {
                key: key(step),
                at,
                model: model_name(model),
                counts,
            });
        }
    };
    let steps = reply.message.usage.iterations.unwrap_or_default();
    for (index, step) in steps.into_iter().enumerate() {
        if step.kind.as_deref() == Some("advisor_message") {
            add(&format!("advisor {index}"), step.model, step.counts);
        }
    }
    if reply.message.model.as_deref() != Some(NOT_A_MODEL) {
        add("", reply.message.model, reply.message.usage.counts);
    }
}
