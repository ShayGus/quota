//! Token counts from stand-in logs, through the real database.

use std::path::Path;
use std::sync::Arc;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use quota_contracts::CommandError;
use quota_contracts::tokens::{TokenFolder, TokenFolderState, TokenLogChoices};
use quota_core::accounts::AccountRegistry;
use quota_core::clock::TestClock;
use quota_domain::snapshot::MonitoringState;
use quota_domain::tokens::{
    TokenCounts, TokenLogSource, TokenPeriodKind, TokenProblem, TokenReading, TokenScope,
};
use tokio::sync::RwLock;

use super::{TokenParts, TokenService};

/// Noon in this computer's zone, so an hour either way is the same local day.
fn noon() -> Timestamp {
    jiff::civil::date(2026, 12, 20)
        .at(12, 0, 0, 0)
        .to_zoned_datetime(TimeZone::system())
        .unwrap()
        .timestamp()
}

fn reply(id: &str, at: Timestamp, output: u64) -> String {
    serde_json::json!({
        "type": "assistant", "sessionId": "s", "timestamp": at, "cwd": "/home/person/private",
        "message": {
            "id": format!("msg_01AbCdEfGhIjKlMn{id}"), "model": "claude-opus-5-6",
            "content": [{"type": "text", "text": "words"}],
            "usage": {
                "input_tokens": 3, "output_tokens": output,
                "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 0
            }
        }
    })
    .to_string()
        + "\n"
}

struct Fixture {
    service: TokenService,
    folder: tempfile::TempDir,
}

impl Fixture {
    async fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let pool = quota_persistence::sqlite::open_pool(
            &folder.path().join("quota.sqlite"),
            quota_persistence::SqlitePoolSettings::default(),
        )
        .await
        .unwrap();
        quota_persistence::sqlite::run_migrations(&pool)
            .await
            .unwrap();
        let repository = quota_persistence::ports::SqliteTokenAdapter::new(
            quota_persistence::SqliteRepositories::new(pool),
        );
        let providers =
            quota_providers::ProviderRegistry::production(quota_providers::secrets::unavailable())
                .unwrap();
        std::fs::create_dir(folder.path().join("logs")).unwrap();
        Self {
            service: TokenService::new(TokenParts {
                repository: Arc::new(repository),
                registry: Arc::new(RwLock::new(AccountRegistry::new())),
                providers: Arc::new(providers),
                monitoring: Arc::new(RwLock::new(MonitoringState::Running)),
                clock: Arc::new(TestClock::new(noon())),
            }),
            folder,
        }
    }

    fn log(&self, name: &str, text: &str) {
        std::fs::write(self.folder.path().join("logs").join(name), text).unwrap();
    }

    async fn choose(&self, enabled: bool, folders: &[&Path]) {
        let choices = TokenLogChoices {
            enabled,
            folders: folders
                .iter()
                .map(|path| TokenFolder {
                    source: TokenLogSource::ClaudeCode,
                    path: path.to_string_lossy().into_owned(),
                })
                .collect(),
        };
        let chosen = super::settings::validated(choices).unwrap();
        let repository = &self.service.parts.repository;
        repository.save_settings(&chosen).await.unwrap();
    }

    async fn readings(&self) -> Vec<TokenReading> {
        self.service.usage().await.unwrap().readings
    }
}

fn period(reading: &TokenReading, kind: TokenPeriodKind) -> TokenCounts {
    reading
        .periods
        .iter()
        .find(|period| period.kind == kind)
        .unwrap()
        .counts
}

/// The ask: log reading is off until the person turns it on, and each record
/// is counted once, in however many files and looks it turns up.
#[tokio::test]
async fn logs_count_once_and_only_while_they_are_turned_on() {
    let fixture = Fixture::new().await;
    let logs = fixture.folder.path().join("logs");
    let now = noon();
    let first = reply("0001", now, 10);
    fixture.log("a.jsonl", &first);
    fixture.choose(false, &[&logs]).await;
    fixture.service.count_logs().await;
    fixture.choose(true, &[&logs]).await;
    assert!(fixture.readings().await.is_empty(), "nothing was read yet");

    fixture.service.count_logs().await;
    fixture.log("resumed.jsonl", &(first + &reply("0002", now, 5)));
    fixture.service.count_logs().await;
    fixture.service.count_logs().await;

    let readings = fixture.readings().await;
    assert_eq!(readings.len(), 1);
    let reading = &readings[0];
    assert_eq!(reading.scope, TokenScope::ThisComputer);
    assert_eq!(reading.problem, None);
    let day = period(reading, TokenPeriodKind::Day);
    assert_eq!(day.output, Some(15));
    assert_eq!(day.cached, Some(2000));
    assert_eq!(day.total, Some(2021));
    let kept = std::fs::read(fixture.folder.path().join("quota.sqlite-wal")).unwrap();
    for private in ["words", "private", "msg_01"] {
        let found = kept
            .windows(private.len())
            .any(|part| part == private.as_bytes());
        assert!(!found, "{private} reached the database");
    }
}

/// The ask: keep daily totals, since a tool deletes its logs.
#[tokio::test]
async fn totals_stay_when_the_tool_deletes_the_log() {
    let fixture = Fixture::new().await;
    let logs = fixture.folder.path().join("logs");
    let last_week = noon() - jiff::SignedDuration::from_hours(168);
    fixture.log("a.jsonl", &reply("0001", last_week, 10));
    fixture.choose(true, &[&logs]).await;
    fixture.service.count_logs().await;
    std::fs::remove_file(logs.join("a.jsonl")).unwrap();
    fixture.service.count_logs().await;
    let readings = fixture.readings().await;
    assert_eq!(
        period(&readings[0], TokenPeriodKind::Month).output,
        Some(10)
    );
    // Every folder was read, so a week without a reply is a known none.
    assert_eq!(period(&readings[0], TokenPeriodKind::Week).output, Some(0));
}

/// The ask: a missing count is unknown, never zero.
#[tokio::test]
async fn a_day_is_unknown_while_a_listed_folder_cannot_be_read() {
    let fixture = Fixture::new().await;
    let logs = fixture.folder.path().join("logs");
    let gone = fixture.folder.path().join("gone");
    fixture.log(
        "a.jsonl",
        &reply("0001", noon() - jiff::SignedDuration::from_hours(168), 10),
    );
    fixture.choose(true, &[&logs, &gone]).await;
    fixture.service.count_logs().await;
    let readings = fixture.readings().await;
    assert_eq!(readings[0].problem, Some(TokenProblem::Partial));
    assert_eq!(period(&readings[0], TokenPeriodKind::Day).output, None);
    let settings = fixture.service.settings().await.unwrap();
    let states: Vec<_> = settings.folders.iter().map(|folder| folder.state).collect();
    assert_eq!(states, [TokenFolderState::Read, TokenFolderState::Missing]);
}

/// The ask: the person decides what is kept. Deleting while reading is on
/// would only count the same logs again.
#[tokio::test]
async fn counts_are_deleted_only_once_reading_is_off() {
    let fixture = Fixture::new().await;
    let logs = fixture.folder.path().join("logs");
    fixture.log("a.jsonl", &reply("0001", noon(), 10));
    fixture.choose(true, &[&logs]).await;
    fixture.service.count_logs().await;
    let refused = fixture.service.clear_logs().await;
    assert!(matches!(
        refused,
        Err(CommandError::ValidationFailed { .. })
    ));
    fixture.choose(false, &[&logs]).await;
    let settings = fixture.service.clear_logs().await.unwrap();
    assert!(!settings.has_log_counts);
    // Turned on again, the log still there is counted from its start.
    fixture.choose(true, &[&logs]).await;
    fixture.service.count_logs().await;
    let readings = fixture.readings().await;
    assert_eq!(period(&readings[0], TokenPeriodKind::Day).output, Some(10));
}
