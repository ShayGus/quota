//! Counting tokens from stand-in logs in each tool's own format.
//!
//! The ask: count from Claude Code, `OpenCode`, Kimi and Grok logs, each reply
//! once, taking only token numbers, model, time and identity.

#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test binary holds nothing but tests"
)]
#![expect(
    clippy::expect_used,
    reason = "a stand-in log that cannot be written or read must fail loudly"
)]

use std::fs;
use std::io::Write;
use std::path::Path;

use chrono::{DateTime, Utc};
use quota_domain::tokens::{TokenCounts, TokenLogSource};
use quota_providers::token_logs::{LogError, LogRecord, files, read};
use sqlx::ConnectOptions;
use sqlx::sqlite::SqliteConnectOptions;

fn counts(input: u64, output: u64, cached: u64, written: u64) -> TokenCounts {
    TokenCounts {
        total: Some(input + output + cached + written),
        input: Some(input),
        output: Some(output),
        cached: Some(cached),
        cache_written: Some(written),
    }
}

fn put(folder: &Path, name: &str, text: &str) {
    let path = folder.join(name);
    fs::create_dir_all(path.parent().expect("a parent")).expect("the folder is made");
    fs::write(path, text).expect("the log is written");
}

fn time(text: &str) -> DateTime<Utc> {
    text.parse().expect("a time")
}

/// Every record in a folder, in the order of its files' names.
async fn all(source: TokenLogSource, folder: &Path) -> Vec<LogRecord> {
    let mut found = Vec::new();
    for file in files(source, folder).await.expect("the folder lists") {
        let since = time("2026-01-01T00:00:00Z");
        found.extend(
            read(source, &file, 0, since)
                .await
                .expect("it reads")
                .records,
        );
    }
    found.sort_by(|a, b| (a.at, &a.key, a.counts.total).cmp(&(b.at, &b.key, b.counts.total)));
    found
}

const CLAUDE_REPLY: &str = r#"{"parentUuid":"p","sessionId":"s-1","type":"assistant","cwd":"/home/person/secret-project","message":{"id":"msg_01AbCdEfGhIjKlMnOpQrSt","type":"message","role":"assistant","model":"claude-opus-5-6","content":[{"type":"text","text":"SPOKEN WORDS about \"usage\""}],"usage":{"input_tokens":3,"cache_creation_input_tokens":2000,"cache_read_input_tokens":15000,"output_tokens":410,"service_tier":"standard"}},"requestId":"req_1","timestamp":"2026-12-20T10:15:00.000Z"}"#;

#[tokio::test]
async fn claude_code_replies_are_known_again_in_a_resumed_session() {
    let folder = tempfile::tempdir().expect("a folder");
    let resumed = CLAUDE_REPLY.replace("s-1", "s-2");
    put(folder.path(), "one/a.jsonl", &format!("{CLAUDE_REPLY}\n"));
    put(folder.path(), "two/b.jsonl", &format!("{resumed}\n"));
    let found = all(TokenLogSource::ClaudeCode, folder.path()).await;
    assert_eq!(found.len(), 2);
    assert_eq!(found[0], found[1], "the same reply has the same identity");
    assert_eq!(found[0].counts, counts(3, 410, 15_000, 2000));
    assert_eq!(found[0].model.as_deref(), Some("claude-opus-5-6"));
    assert_eq!(found[0].at, time("2026-12-20T10:15:00Z"));
    let kept = format!("{found:?}");
    for private in ["SPOKEN", "secret-project", "msg_01", "s-1"] {
        assert!(!kept.contains(private), "{private} was kept");
    }
}

#[tokio::test]
async fn a_claude_code_sub_agent_and_advisor_count_apart_from_the_reply() {
    let folder = tempfile::tempdir().expect("a folder");
    let progress = r#"{"type":"progress","sessionId":"s","timestamp":"2026-12-20T10:00:01Z","data":{"type":"agent_progress","message":{"type":"assistant","timestamp":"2026-12-20T10:00:00Z","message":{"id":"msg_01SubAgentSubAgentSubA","model":"claude-haiku-5-5","usage":{"input_tokens":5,"output_tokens":6}}}}}"#;
    let advised = r#"{"sessionId":"s","timestamp":"2026-12-20T11:00:00Z","message":{"id":"msg_01AdvisedAdvisedAdvise","model":"claude-opus-5-6","usage":{"input_tokens":10,"output_tokens":20,"cache_read_input_tokens":0,"cache_creation_input_tokens":0,"iterations":[{"type":"message","input_tokens":10,"output_tokens":20},{"type":"advisor_message","model":"claude-fable-5-2","input_tokens":100,"output_tokens":7,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}]}}}"#;
    let made_up = r#"{"sessionId":"s","timestamp":"2026-12-20T12:00:00Z","message":{"id":"msg_01SyntheticSynthetic","model":"<synthetic>","usage":{"input_tokens":1,"output_tokens":1}}}"#;
    put(
        folder.path(),
        "p/a.jsonl",
        &format!("{progress}\n{advised}\nnot json \"usage\"\n{made_up}\n"),
    );
    let found = all(TokenLogSource::ClaudeCode, folder.path()).await;
    let mut seen: Vec<_> = found
        .iter()
        .map(|record| (record.model.as_deref(), record.counts.output))
        .collect();
    seen.sort_unstable();
    assert_eq!(
        seen,
        [
            (Some("claude-fable-5-2"), Some(7)),
            (Some("claude-haiku-5-5"), Some(6)),
            (Some("claude-opus-5-6"), Some(20)),
        ]
    );
    let sub_agent = found.first().expect("a record").counts;
    assert_eq!(sub_agent.cached, None, "an unreported part is unknown");
    assert_eq!(sub_agent.total, None);
}

#[tokio::test]
async fn a_growing_log_is_read_from_where_it_was_left() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("a.jsonl");
    let since = time("2026-01-01T00:00:00Z");
    let source = TokenLogSource::ClaudeCode;
    let second = CLAUDE_REPLY.replace("msg_01", "msg_02");
    let (half, rest) = second.split_at(200);
    fs::write(&path, format!("{CLAUDE_REPLY}\n{half}")).expect("the log is written");
    let list = files(source, folder.path()).await.expect("it lists");
    let first = read(source, &list[0], 0, since).await.expect("it reads");
    assert_eq!(first.records.len(), 1, "the unfinished line waits");
    let mut log = fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("the log opens");
    writeln!(log, "{rest}").expect("the log grows");
    let next = read(source, &list[0], first.offset, since)
        .await
        .expect("it reads");
    assert_eq!(next.records.len(), 1);
    assert_ne!(next.records[0].key, first.records[0].key);
    fs::write(&path, format!("{second}\n")).expect("the log is rewritten");
    let again = read(source, &list[0], next.offset, since)
        .await
        .expect("it reads");
    assert_eq!(again.records.len(), 1, "a rewritten log starts over");
}

#[tokio::test]
async fn both_kimi_formats_count_and_a_session_s_running_sum_does_not() {
    let folder = tempfile::tempdir().expect("a folder");
    put(
        folder.path(),
        "sessions/w/old/wire.jsonl",
        "{\"timestamp\":1770983426.420942,\"message\":{\"type\":\"StatusUpdate\",\"payload\":{\"context_usage\":0.02,\"token_usage\":{\"input_other\":1562,\"output\":2463,\"input_cache_read\":4352,\"input_cache_creation\":0},\"message_id\":\"chatcmpl-1\"}}}\n",
    );
    put(
        folder.path(),
        "sessions/w/new/agents/main/wire.jsonl",
        "{\"type\":\"usage.record\",\"model\":\"kimi-code/kimi-k2.6\",\"usage\":{\"inputOther\":10,\"output\":20,\"inputCacheRead\":30,\"inputCacheCreation\":0},\"usageScope\":\"turn\",\"time\":1779190000000}\n\
         {\"type\":\"usage.record\",\"model\":\"kimi-code/kimi-k2.6\",\"usage\":{\"inputOther\":10,\"output\":20,\"inputCacheRead\":30,\"inputCacheCreation\":0},\"usageScope\":\"session\",\"time\":1779190000001}\n",
    );
    let found = all(TokenLogSource::Kimi, folder.path()).await;
    let seen: Vec<_> = found
        .iter()
        .map(|record| (record.model.as_deref(), record.counts))
        .collect();
    assert_eq!(
        seen,
        [
            (None, counts(1562, 2463, 4352, 0)),
            (Some("kimi-k2.6"), counts(10, 20, 30, 0)),
        ]
    );
    assert_eq!(found[0].at, time("2026-02-13T11:50:26.420Z"));
}

#[tokio::test]
async fn a_grok_turn_s_cached_input_is_taken_out_of_its_input() {
    let folder = tempfile::tempdir().expect("a folder");
    put(
        folder.path(),
        "w/sess-1/updates.jsonl",
        "{\"timestamp\":1780000000,\"method\":\"_x.ai/session/update\",\"params\":{\"sessionId\":\"sess-1\",\"update\":{\"sessionUpdate\":\"turn_completed\",\"usage\":{\"inputTokens\":100,\"outputTokens\":20,\"cachedReadTokens\":40,\"reasoningTokens\":10,\"totalTokens\":120,\"modelUsage\":{\"grok-4.5-build\":{\"inputTokens\":100,\"outputTokens\":20,\"cachedReadTokens\":40,\"reasoningTokens\":10,\"totalTokens\":120}}}},\"_meta\":{\"eventId\":\"evt-1\"}}}\n",
    );
    let found = all(TokenLogSource::Grok, folder.path()).await;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].model.as_deref(), Some("grok-4.5-build"));
    assert_eq!(
        found[0].counts,
        TokenCounts {
            total: Some(120),
            input: Some(60),
            output: Some(20),
            cached: Some(40),
            cache_written: None,
        }
    );
}

#[tokio::test]
async fn an_opencode_message_is_the_same_in_its_database_and_its_old_file() {
    let folder = tempfile::tempdir().expect("a folder");
    let message = r#"{"role":"assistant","providerID":"zai","modelID":"glm-5.2","time":{"created":1790000000000},"path":{"cwd":"/home/person"},"tokens":{"input":100,"output":30,"reasoning":12,"cache":{"read":500,"write":0}}}"#;
    let by_claude_code = message.replace("zai", "claude-agent");
    let before = message.replace("1790000000000", "1700000000000");
    put(folder.path(), "storage/message/ses_1/msg_1.json", message);
    let mut database = SqliteConnectOptions::new()
        .filename(folder.path().join("opencode.db"))
        .create_if_missing(true)
        .connect()
        .await
        .expect("a database");
    for statement in [
        "CREATE TABLE message (id TEXT, session_id TEXT, data TEXT)",
        "CREATE TABLE session_message (id TEXT, type TEXT, data TEXT)",
        "INSERT INTO session_message VALUES ('u', 'user', '{\"text\":\"words\"}')",
    ] {
        sqlx::query(statement)
            .execute(&mut database)
            .await
            .expect("the schema is made");
    }
    for data in [message, &by_claude_code, &before, "not json"] {
        sqlx::query("INSERT INTO message VALUES ('m', 's', ?)")
            .bind(data)
            .execute(&mut database)
            .await
            .expect("a message is kept");
    }
    sqlx::query("INSERT INTO session_message VALUES ('n', 'assistant', ?)")
        .bind(r#"{"model":{"id":"kimi-k2.6","providerID":"moonshot"},"time":{"created":1790000005000},"tokens":{"input":1,"output":2,"reasoning":0,"cache":{"read":3,"write":4}}}"#)
        .execute(&mut database)
        .await
        .expect("a message is kept");
    sqlx::Connection::close(database).await.expect("it closes");

    let found = all(TokenLogSource::Opencode, folder.path()).await;
    let seen: Vec<_> = found
        .iter()
        .map(|record| (record.model.as_deref(), record.counts))
        .collect();
    assert_eq!(
        seen,
        [
            (Some("glm-5.2"), counts(100, 42, 500, 0)),
            (Some("glm-5.2"), counts(100, 42, 500, 0)),
            (Some("kimi-k2.6"), counts(1, 2, 3, 4)),
        ]
    );
    assert_eq!(found[0].key, found[1].key);
}

#[tokio::test]
async fn a_missing_folder_says_so() {
    let folder = tempfile::tempdir().expect("a folder");
    let gone = folder.path().join("gone");
    assert_eq!(
        files(TokenLogSource::Kimi, &gone).await.err(),
        Some(LogError::Missing)
    );
}
