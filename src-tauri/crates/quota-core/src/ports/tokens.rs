//! What token counts need from durable state.

use std::collections::HashMap;
use std::path::PathBuf;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use quota_domain::ids::AccountId;
use quota_domain::tokens::{AccountTokens, DayTokens, TokenCounts, TokenLogSource, TokenScope};

use super::RepositoryError;

/// One folder a tool writes its logs in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogFolder {
    /// The tool.
    pub source: TokenLogSource,
    /// The folder.
    pub path: PathBuf,
}

/// Whether logs are read, and which.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenLogSettings {
    /// Whether any log is read. Off until the person turns it on.
    pub enabled: bool,
    /// The folders that are read.
    pub folders: Vec<LogFolder>,
}

/// How far one log file has been read. The file is known only by a hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileMark {
    /// Its size when it was read.
    pub size: u64,
    /// When it last changed, in milliseconds since the Unix epoch.
    pub modified_ms: i64,
    /// Where the next read starts.
    pub offset: u64,
}

/// One counted reply: its numbers, model, day and hashed identity. It has no
/// place for text or a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenRecord {
    /// A hash of the identity the tool gave it.
    pub key: String,
    /// The day it belongs to.
    pub day: NaiveDate,
    /// The model.
    pub model: Option<String>,
    /// Its counts.
    pub counts: TokenCounts,
}

/// The counts kept for one account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredAccountTokens {
    /// The account.
    pub account_id: AccountId,
    /// Its counts.
    pub tokens: AccountTokens,
    /// When they were read.
    pub read_at: DateTime<Utc>,
}

/// Token counts and the settings behind them.
#[async_trait]
pub trait TokenRepository: Send + Sync {
    /// Loads the log settings.
    async fn load_settings(&self) -> Result<TokenLogSettings, RepositoryError>;

    /// Saves the log settings.
    async fn save_settings(&self, settings: &TokenLogSettings) -> Result<(), RepositoryError>;

    /// How far each of one tool's files has been read, by file hash.
    async fn file_marks(
        &self,
        source: TokenLogSource,
    ) -> Result<HashMap<String, FileMark>, RepositoryError>;

    /// Keeps the records of one read of one file with how far it got, together.
    ///
    /// A record seen before is kept once, with the larger of its two totals:
    /// a tool may write one reply several times while it grows.
    async fn add_records(
        &self,
        source: TokenLogSource,
        records: &[TokenRecord],
        file_key: &str,
        mark: FileMark,
    ) -> Result<(), RepositoryError>;

    /// Adds one tool's records up into daily totals from `first_day` on, then
    /// forgets the records before it. The totals before it stay.
    async fn total_days(
        &self,
        source: TokenLogSource,
        first_day: NaiveDate,
    ) -> Result<(), RepositoryError>;

    /// One tool's daily totals.
    async fn log_days(&self, source: TokenLogSource) -> Result<Vec<DayTokens>, RepositoryError>;

    /// Deletes everything counted from logs. The settings stay.
    async fn clear_logs(&self) -> Result<(), RepositoryError>;

    /// The counts kept for every account.
    async fn accounts(&self) -> Result<Vec<StoredAccountTokens>, RepositoryError>;

    /// Keeps an account's counts. Days the provider no longer reports stay.
    async fn save_account(
        &self,
        account_id: &AccountId,
        tokens: &AccountTokens,
        read_at: DateTime<Utc>,
    ) -> Result<(), RepositoryError>;

    /// Deletes an account's counts and what its own token key covers.
    async fn remove_account(&self, account_id: &AccountId) -> Result<(), RepositoryError>;

    /// The accounts with a token key of their own, and what each key covers.
    async fn key_scopes(&self) -> Result<HashMap<AccountId, TokenScope>, RepositoryError>;

    /// Records that an account has a token key, and what it covers.
    async fn save_key_scope(
        &self,
        account_id: &AccountId,
        scope: TokenScope,
    ) -> Result<(), RepositoryError>;
}
