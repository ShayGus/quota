//! Token counts: their one owner, apart from every allowance.
//!
//! Two background loops fill the counts. One reads the logs the person listed,
//! only while they have turned that on; the other asks each account's provider
//! for the tokens it counted itself. Neither touches the account's quota
//! reading, its schedule, or its state.

mod accounts;
mod logs;
mod readings;
mod settings;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use quota_contracts::commands::PastedCredential;
use quota_contracts::tokens::{
    TokenFolderState, TokenFolderStatus, TokenKeyAccount, TokenLogChoices, TokenSettings,
    TokenUsage,
};
use quota_contracts::{CommandError, refs::AccountRef};
use quota_core::accounts::AccountRegistry;
use quota_core::clock::Clock;
use quota_core::ports::{LogFolder, RepositoryError, TokenLogSettings, TokenRepository};
use quota_domain::ids::AccountId;
use quota_domain::snapshot::MonitoringState;
use quota_domain::tokens::{TokenLogSource, TokenProblem, TokenScope};
use quota_providers::ProviderRegistry;
use quota_providers::token_logs::places;
use tokio::sync::{Mutex, Notify, RwLock};

/// How often the logs are looked at again.
const LOG_INTERVAL: Duration = Duration::from_mins(5);

/// How often the accounts are looked over. Each is asked once an hour.
const ACCOUNT_INTERVAL: Duration = Duration::from_mins(5);

/// What the counts are made from.
pub(crate) struct TokenParts {
    pub(crate) repository: Arc<dyn TokenRepository>,
    pub(crate) registry: Arc<RwLock<AccountRegistry>>,
    pub(crate) providers: Arc<ProviderRegistry>,
    pub(crate) monitoring: Arc<RwLock<MonitoringState>>,
    pub(crate) clock: Arc<dyn Clock>,
}

/// The owner of token counts, their settings and the loops that fill them.
pub struct TokenService {
    parts: TokenParts,
    /// Held while settings change or counts are kept or deleted. A look takes
    /// it after `counting`, never before.
    settings: Mutex<()>,
    /// Held for one look at the logs, so two never count the same file at once.
    counting: Mutex<()>,
    looked: RwLock<Looked>,
    log_change: Notify,
    account_change: Notify,
}

/// What the loops learned since Quota started.
#[derive(Default)]
struct Looked {
    folders: HashMap<(TokenLogSource, PathBuf), TokenFolderState>,
    logs_at: Option<Timestamp>,
    accounts: HashMap<AccountId, accounts::Attempt>,
}

impl std::fmt::Debug for TokenService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenService").finish_non_exhaustive()
    }
}

impl TokenService {
    pub(crate) fn new(parts: TokenParts) -> Self {
        Self {
            parts,
            settings: Mutex::default(),
            counting: Mutex::default(),
            looked: RwLock::default(),
            log_change: Notify::new(),
            account_change: Notify::new(),
        }
    }

    /// Starts both loops. They end with the process.
    pub(crate) fn start(self: &Arc<Self>) {
        let logs = self.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                logs.count_logs().await;
                wait(LOG_INTERVAL, &logs.log_change).await;
            }
        });
        let accounts = self.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                accounts.ask_accounts().await;
                wait(ACCOUNT_INTERVAL, &accounts.account_change).await;
            }
        });
    }

    async fn paused(&self) -> bool {
        *self.parts.monitoring.read().await == MonitoringState::Paused
    }

    /// Today in this computer's own time zone, which its logs are counted by.
    fn today(&self) -> Date {
        local_day(self.parts.clock.now())
    }

    /// Every count kept.
    ///
    /// # Errors
    /// `PersistenceUnavailable` when they cannot be read.
    pub async fn usage(&self) -> Result<TokenUsage, CommandError> {
        let mut readings = self
            .account_readings()
            .await
            .map_err(|error| persistence(&error))?;
        readings.extend(
            self.log_readings()
                .await
                .map_err(|error| persistence(&error))?,
        );
        Ok(TokenUsage { readings })
    }

    /// Everything the token settings show.
    ///
    /// # Errors
    /// `PersistenceUnavailable` when they cannot be read.
    pub async fn settings(&self) -> Result<TokenSettings, CommandError> {
        let repository = &self.parts.repository;
        let saved = repository
            .load_settings()
            .await
            .map_err(|error| persistence(&error))?;
        let mut has_log_counts = false;
        for source in TokenLogSource::ALL {
            has_log_counts |= !repository
                .log_days(source)
                .await
                .map_err(|error| persistence(&error))?
                .is_empty();
        }
        let scopes = repository
            .key_scopes()
            .await
            .map_err(|error| persistence(&error))?;
        let key_accounts = self
            .parts
            .registry
            .read()
            .await
            .iter()
            .filter(|account| accounts::takes_key(account.stored.connection.provider_id))
            .map(|account| TokenKeyAccount {
                account_id: account.account_id().clone(),
                key_scope: scopes.get(account.account_id()).copied(),
            })
            .collect();
        let suggestions = if saved.enabled {
            settings::suggestions(places::found().await, &saved.folders)
        } else {
            Vec::new()
        };
        let looked = self.looked.read().await;
        let folders = saved
            .folders
            .iter()
            .map(|folder| TokenFolderStatus {
                folder: settings::shown(folder),
                state: looked
                    .folders
                    .get(&(folder.source, folder.path.clone()))
                    .copied()
                    .unwrap_or(TokenFolderState::Waiting),
            })
            .collect();
        Ok(TokenSettings {
            logs_enabled: saved.enabled,
            folders,
            suggestions,
            has_log_counts,
            key_accounts,
        })
    }

    /// Saves which logs are read, and looks at them at once when they are.
    ///
    /// # Errors
    /// `ValidationFailed` for a folder that cannot be one.
    pub async fn save_logs(&self, choices: TokenLogChoices) -> Result<TokenSettings, CommandError> {
        let chosen = settings::validated(choices)?;
        {
            let _change = self.settings.lock().await;
            self.parts
                .repository
                .save_settings(&chosen)
                .await
                .map_err(|error| persistence(&error))?;
        }
        self.log_change.notify_one();
        self.settings().await
    }

    /// Deletes everything counted from logs.
    ///
    /// # Errors
    /// `ValidationFailed` while logs are read, which would count them again.
    pub async fn clear_logs(&self) -> Result<TokenSettings, CommandError> {
        let still_on = || invalid("logs", "Turn off reading logs first.");
        if self
            .log_settings()
            .await
            .map_err(|error| persistence(&error))?
            .enabled
        {
            return Err(still_on());
        }
        {
            // A look that began before it was turned off ends at its next file.
            let _counting = self.counting.lock().await;
            let _change = self.settings.lock().await;
            if self
                .log_settings()
                .await
                .map_err(|error| persistence(&error))?
                .enabled
            {
                return Err(still_on());
            }
            self.parts
                .repository
                .clear_logs()
                .await
                .map_err(|error| persistence(&error))?;
        }
        self.settings().await
    }

    /// Checks a token key with its provider, then stores it and what it read.
    ///
    /// # Errors
    /// `ProviderRefused` when the provider would not answer it.
    pub async fn save_key(
        &self,
        account: AccountRef,
        key: PastedCredential,
        scope: TokenScope,
    ) -> Result<TokenSettings, CommandError> {
        self.store_key(&account.into_id(), key, scope).await?;
        self.settings().await
    }

    /// Removes an account's token key and the counts it read.
    ///
    /// # Errors
    /// `PersistenceUnavailable` when the counts could not be deleted.
    pub async fn remove_key(&self, account: AccountRef) -> Result<TokenSettings, CommandError> {
        self.drop_key(&account.into_id()).await?;
        self.settings().await
    }

    async fn log_settings(&self) -> Result<TokenLogSettings, RepositoryError> {
        self.parts.repository.load_settings().await
    }

    /// Whether a folder may be read at this moment.
    async fn still_reads(&self, folder: &LogFolder) -> bool {
        !self.paused().await
            && self
                .log_settings()
                .await
                .is_ok_and(|saved| saved.enabled && saved.folders.contains(folder))
    }

    async fn note_problem(&self, account: &AccountId, attempt: accounts::Attempt) {
        self.looked
            .write()
            .await
            .accounts
            .insert(account.clone(), attempt);
    }

    async fn problem_of(&self, account: &AccountId) -> Option<TokenProblem> {
        self.looked
            .read()
            .await
            .accounts
            .get(account)
            .and_then(|attempt| attempt.problem)
    }
}

/// The day a moment falls on in this computer's own time zone.
fn local_day(at: Timestamp) -> Date {
    at.to_zoned_datetime(TimeZone::system()).date()
}

/// Waits for the next turn, or for a change that brings it forward.
async fn wait(interval: Duration, change: &Notify) {
    tokio::select! {
        () = tokio::time::sleep(interval) => {}
        () = change.notified() => {}
    }
}

fn persistence(error: &RepositoryError) -> CommandError {
    CommandError::PersistenceUnavailable {
        owner: error.owner.into(),
    }
}

fn invalid(field: &str, reason: &str) -> CommandError {
    CommandError::ValidationFailed {
        field: field.to_owned(),
        reason: reason.to_owned(),
    }
}

#[cfg(test)]
mod tests;
