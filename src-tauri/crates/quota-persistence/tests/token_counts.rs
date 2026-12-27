//! Token counts are kept once each, stay after their logs are gone, and an
//! unknown part stays unknown.
//!
//! Intent, from the request for token counts: count each record once; keep
//! daily totals, since the logs are deleted; a missing count is unknown.

#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test binary holds nothing but tests and compiles without cfg(test)"
)]
#![expect(
    clippy::unwrap_used,
    reason = "test fixtures assert the setup they build, so a broken fixture must fail loudly"
)]

mod support;

use chrono::NaiveDate;
use quota_core::ports::{
    AccountRepository, FileMark, LogFolder, TokenLogSettings, TokenRecord, TokenRepository,
};
use quota_domain::ids::AccountId;
use quota_domain::tokens::{AccountTokens, DayTokens, TokenCounts, TokenLogSource, TokenScope};
use quota_persistence::SqliteRepositories;
use quota_persistence::ports::{SqliteAccountPortAdapter, SqliteTokenAdapter};
use support::{TempDir, at, migrated};

const CLAUDE: TokenLogSource = TokenLogSource::ClaudeCode;
const MARK: FileMark = FileMark {
    size: 900,
    modified_ms: 1_772_000_000_000,
    offset: 850,
};

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn record(key: &str, date: &str, output: u64, cached: Option<u64>) -> TokenRecord {
    TokenRecord {
        key: key.to_owned(),
        day: day(date),
        model: Some("claude-opus-5".to_owned()),
        counts: TokenCounts::from_parts(Some(10), Some(output), cached, Some(0)),
    }
}

async fn tokens(directory: &TempDir) -> SqliteTokenAdapter {
    SqliteTokenAdapter::new(SqliteRepositories::new(migrated(directory).await))
}

#[tokio::test]
async fn settings_start_off_and_survive_a_restart() {
    let directory = TempDir::new("token-settings");
    let chosen = TokenLogSettings {
        enabled: true,
        folders: vec![LogFolder {
            source: CLAUDE,
            path: "/home/person/.claude/projects".into(),
        }],
    };
    let store = tokens(&directory).await;
    assert_eq!(
        store.load_settings().await.unwrap(),
        TokenLogSettings {
            enabled: false,
            folders: vec![]
        }
    );
    store.save_settings(&chosen).await.unwrap();
    drop(store);
    let store = tokens(&directory).await;
    assert_eq!(store.load_settings().await.unwrap(), chosen);
}

#[tokio::test]
async fn a_reply_written_twice_counts_once_at_its_final_size() {
    let directory = TempDir::new("token-once");
    let store = tokens(&directory).await;
    let growing = [
        record("m1", "2026-03-09", 5, Some(100)),
        record("m1", "2026-03-09", 40, Some(100)),
    ];
    store
        .add_records(CLAUDE, &growing, "file-a", MARK)
        .await
        .unwrap();
    // The same reply, copied into another session's file at an earlier size.
    let copy = [record("m1", "2026-03-09", 5, Some(100))];
    store
        .add_records(CLAUDE, &copy, "file-b", MARK)
        .await
        .unwrap();
    store.total_days(CLAUDE, day("2026-03-01")).await.unwrap();
    let days = store.log_days(CLAUDE).await.unwrap();
    assert_eq!(days.len(), 1);
    assert_eq!(days[0].counts.output, Some(40));
    assert_eq!(days[0].counts.total, Some(150));
    assert_eq!(
        store.file_marks(CLAUDE).await.unwrap().get("file-b"),
        Some(&MARK)
    );
}

#[tokio::test]
async fn a_part_one_record_leaves_out_is_unknown_for_its_day() {
    let directory = TempDir::new("token-unknown");
    let store = tokens(&directory).await;
    let records = [
        record("m1", "2026-03-09", 5, Some(100)),
        record("m2", "2026-03-09", 5, None),
    ];
    store
        .add_records(CLAUDE, &records, "file-a", MARK)
        .await
        .unwrap();
    store.total_days(CLAUDE, day("2026-03-01")).await.unwrap();
    let counts = store.log_days(CLAUDE).await.unwrap()[0].counts;
    assert_eq!((counts.output, counts.cached), (Some(10), None));
}

#[tokio::test]
async fn daily_totals_stay_after_their_records_are_forgotten() {
    let directory = TempDir::new("token-kept");
    let store = tokens(&directory).await;
    let old = [record("m1", "2026-01-05", 7, Some(0))];
    store
        .add_records(CLAUDE, &old, "file-a", MARK)
        .await
        .unwrap();
    store.total_days(CLAUDE, day("2026-01-01")).await.unwrap();
    // Months later the record is past the day a log could repeat it from.
    store.total_days(CLAUDE, day("2026-04-01")).await.unwrap();
    store.total_days(CLAUDE, day("2026-04-02")).await.unwrap();
    let days = store.log_days(CLAUDE).await.unwrap();
    assert_eq!(days.len(), 1);
    assert_eq!(
        (days[0].day, days[0].counts.output),
        (day("2026-01-05"), Some(7))
    );
    store.clear_logs().await.unwrap();
    assert_eq!(store.log_days(CLAUDE).await.unwrap(), []);
    assert!(store.file_marks(CLAUDE).await.unwrap().is_empty());
}

#[tokio::test]
async fn an_account_keeps_days_its_provider_dropped_and_loses_all_when_removed() {
    let directory = TempDir::new("token-account");
    let repositories = SqliteRepositories::new(migrated(&directory).await);
    let account = AccountId::new("account-1").unwrap();
    repositories
        .accounts()
        .upsert_connection(&support::connection("connection-1"))
        .await
        .unwrap();
    repositories
        .accounts()
        .upsert_account(&support::account("account-1", "connection-1", 1, "Codex"))
        .await
        .unwrap();
    let store = SqliteTokenAdapter::new(repositories.clone());
    let used = |date: &str, total| DayTokens {
        day: day(date),
        model: None,
        counts: TokenCounts::total_only(total),
    };
    let reading = |through: &str, days| AccountTokens {
        scope: TokenScope::WholeAccount,
        through: day(through),
        lifetime: Some(1_000_000),
        days,
    };
    let first = reading(
        "2026-03-08",
        vec![used("2026-03-07", 5), used("2026-03-08", 6)],
    );
    store.save_account(&account, &first, at(1)).await.unwrap();
    // The next answer starts later and corrects the day it still reports.
    let second = reading(
        "2026-03-09",
        vec![used("2026-03-08", 8), used("2026-03-09", 1)],
    );
    store.save_account(&account, &second, at(2)).await.unwrap();
    store
        .save_key_scope(&account, TokenScope::OneWorkspace)
        .await
        .unwrap();

    let kept = store.accounts().await.unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].read_at, at(2));
    assert_eq!(kept[0].tokens.lifetime, Some(1_000_000));
    let days: Vec<_> = kept[0]
        .tokens
        .days
        .iter()
        .map(|day| (day.day.to_string(), day.counts.total, day.counts.input))
        .collect();
    assert_eq!(
        days,
        [
            ("2026-03-07".to_owned(), Some(5), None),
            ("2026-03-08".to_owned(), Some(8), None),
            ("2026-03-09".to_owned(), Some(1), None),
        ]
    );

    SqliteAccountPortAdapter::new(repositories)
        .remove_account(&account)
        .await
        .unwrap();
    assert_eq!(store.accounts().await.unwrap(), []);
    assert!(store.key_scopes().await.unwrap().is_empty());
}
