//! How token counts are written to rows and read back.

use std::path::PathBuf;

use chrono::NaiveDate;
use quota_core::ports::{FileMark, LogFolder, StoredAccountTokens};
use quota_domain::ids::AccountId;
use quota_domain::tokens::{AccountTokens, DayTokens, TokenCounts, TokenLogSource};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use sqlx::query::Query;
use sqlx::sqlite::{Sqlite, SqliteArguments, SqliteRow};

use crate::error::{PersistenceError, PersistenceResult, TableContext};
use crate::sqlite::codec;

pub(super) const SETTINGS: &str = "usage_logs";
pub(super) const FILES: &str = "usage_files";
pub(super) const RECORDS: &str = "usage_records";
pub(super) const DAYS: &str = "usage_days";
pub(super) const ACCOUNTS: &str = "usage_accounts";
pub(super) const ACCOUNT_DAYS: &str = "usage_account_days";
pub(super) const KEYS: &str = "usage_keys";

/// One chosen folder, as the settings row keeps it.
#[derive(Serialize, Deserialize)]
pub(super) struct StoredFolder {
    source: TokenLogSource,
    path: PathBuf,
}

impl From<StoredFolder> for LogFolder {
    fn from(StoredFolder { source, path }: StoredFolder) -> Self {
        Self { source, path }
    }
}

impl From<&LogFolder> for StoredFolder {
    fn from(folder: &LogFolder) -> Self {
        Self {
            source: folder.source,
            path: folder.path.clone(),
        }
    }
}

pub(super) const fn rejected(table: &'static str, reason: &'static str) -> PersistenceError {
    PersistenceError::RowRejected { table, reason }
}

/// The text stored for a model; a source that names none stores none.
pub(super) fn model_name(model: Option<&str>) -> String {
    model.unwrap_or_default().to_owned()
}

pub(super) fn stored_count(count: u64, table: &'static str) -> PersistenceResult<i64> {
    i64::try_from(count).map_err(|_| rejected(table, "a count is too large"))
}

/// Binds the five counts, in the order every table lists them.
pub(super) fn bind_counts<'q>(
    mut query: Query<'q, Sqlite, SqliteArguments<'q>>,
    counts: &TokenCounts,
    table: &'static str,
) -> PersistenceResult<Query<'q, Sqlite, SqliteArguments<'q>>> {
    for count in [
        counts.total,
        counts.input,
        counts.output,
        counts.cached,
        counts.cache_written,
    ] {
        query = query.bind(count.map(|count| stored_count(count, table)).transpose()?);
    }
    Ok(query)
}

fn count(row: &SqliteRow, column: &str, table: &'static str) -> PersistenceResult<Option<u64>> {
    let stored: Option<i64> = row.try_get(column).table(table)?;
    stored
        .map(|count| u64::try_from(count).map_err(|_| rejected(table, "a count is negative")))
        .transpose()
}

fn day(text: &str, table: &'static str) -> PersistenceResult<NaiveDate> {
    text.parse()
        .map_err(|_| rejected(table, "a day is not a date"))
}

pub(super) fn day_tokens(row: &SqliteRow, table: &'static str) -> PersistenceResult<DayTokens> {
    let model: String = row.try_get("model").table(table)?;
    Ok(DayTokens {
        day: day(row.try_get("day").table(table)?, table)?,
        model: (!model.is_empty()).then_some(model),
        counts: TokenCounts {
            total: count(row, "total", table)?,
            input: count(row, "input", table)?,
            output: count(row, "output", table)?,
            cached: count(row, "cached", table)?,
            cache_written: count(row, "cache_written", table)?,
        },
    })
}

pub(super) fn file_mark(row: &SqliteRow) -> PersistenceResult<(String, FileMark)> {
    let unsigned = |column| Ok(count(row, column, FILES)?.unwrap_or_default());
    Ok((
        row.try_get("file_key").table(FILES)?,
        FileMark {
            size: unsigned("size")?,
            modified_ms: row.try_get("modified_ms").table(FILES)?,
            offset: unsigned("next_offset")?,
        },
    ))
}

/// One account's row, before its days are read.
pub(super) fn account_tokens(row: &SqliteRow) -> PersistenceResult<StoredAccountTokens> {
    let id: String = row.try_get("account_id").table(ACCOUNTS)?;
    let scope: String = row.try_get("scope").table(ACCOUNTS)?;
    let read_at: String = row.try_get("read_at").table(ACCOUNTS)?;
    Ok(StoredAccountTokens {
        account_id: AccountId::new(id).map_err(|_| rejected(ACCOUNTS, "account"))?,
        tokens: AccountTokens {
            scope: codec::decode(&scope, ACCOUNTS)?,
            through: day(row.try_get("through").table(ACCOUNTS)?, ACCOUNTS)?,
            lifetime: count(row, "lifetime", ACCOUNTS)?,
            days: Vec::new(),
        },
        read_at: codec::parse_instant(&read_at, ACCOUNTS)?,
    })
}
