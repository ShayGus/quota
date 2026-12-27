//! The token counts port over `SQLite`.
//!
//! Records are kept only while a log could repeat them, so that each is counted
//! once. The daily totals made from them stay for good.

mod rows;

use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use quota_core::ports::{
    FileMark, RepositoryError, StoredAccountTokens, TokenLogSettings, TokenRecord, TokenRepository,
};
use quota_domain::ids::AccountId;
use quota_domain::tokens::{AccountTokens, DayTokens, TokenLogSource, TokenScope};
use sqlx::{Row, Sqlite, Transaction};

use super::map_error;
use crate::error::{PersistenceResult, TableContext};
use crate::sqlite::{SqliteRepositories, codec};
use rows::{
    ACCOUNT_DAYS, ACCOUNTS, DAYS, FILES, KEYS, RECORDS, SETTINGS, StoredFolder, account_tokens,
    bind_counts, day_tokens, file_mark, model_name, rejected, stored_count,
};

/// Implements the token counts port over one migrated `SQLite` pool.
#[derive(Clone, Debug)]
pub struct SqliteTokenAdapter {
    repositories: SqliteRepositories,
}

impl SqliteTokenAdapter {
    /// Wraps the already-open repository set.
    #[must_use]
    pub const fn new(repositories: SqliteRepositories) -> Self {
        Self { repositories }
    }

    async fn begin(&self, table: &'static str) -> PersistenceResult<Transaction<'_, Sqlite>> {
        self.repositories.pool().begin().await.table(table)
    }

    async fn read_settings(&self) -> PersistenceResult<TokenLogSettings> {
        let row = sqlx::query("SELECT enabled, folders_json FROM usage_logs WHERE id = 1")
            .fetch_optional(self.repositories.pool())
            .await
            .table(SETTINGS)?;
        let Some(row) = row else {
            return Ok(TokenLogSettings::default());
        };
        let folders: String = row.try_get("folders_json").table(SETTINGS)?;
        let folders: Vec<StoredFolder> =
            serde_json::from_str(&folders).map_err(|_| rejected(SETTINGS, "folders"))?;
        Ok(TokenLogSettings {
            enabled: row.try_get("enabled").table(SETTINGS)?,
            folders: folders.into_iter().map(Into::into).collect(),
        })
    }

    async fn write_settings(&self, settings: &TokenLogSettings) -> PersistenceResult<()> {
        let folders: Vec<StoredFolder> = settings.folders.iter().map(Into::into).collect();
        sqlx::query(
            "INSERT INTO usage_logs (id, enabled, folders_json) VALUES (1, ?, ?) \
             ON CONFLICT (id) DO UPDATE SET \
              enabled = excluded.enabled, folders_json = excluded.folders_json",
        )
        .bind(settings.enabled)
        .bind(codec::json(&folders, SETTINGS)?)
        .execute(self.repositories.pool())
        .await
        .table(SETTINGS)
        .map(|_| ())
    }

    async fn read_marks(
        &self,
        source: TokenLogSource,
    ) -> PersistenceResult<HashMap<String, FileMark>> {
        sqlx::query(
            "SELECT file_key, size, modified_ms, next_offset FROM usage_files WHERE source = ?",
        )
        .bind(codec::encode(&source, FILES)?)
        .fetch_all(self.repositories.pool())
        .await
        .table(FILES)?
        .iter()
        .map(file_mark)
        .collect()
    }

    async fn insert_records(
        &self,
        source: TokenLogSource,
        records: &[TokenRecord],
        file_key: &str,
        mark: FileMark,
    ) -> PersistenceResult<()> {
        let source = codec::encode(&source, RECORDS)?;
        let mut transaction = self.begin(RECORDS).await?;
        for record in records {
            let query = sqlx::query(
                "INSERT INTO usage_records \
                  (source, record_key, day, model, total, input, output, cached, cache_written) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
                 ON CONFLICT (source, record_key) DO UPDATE SET \
                  day = excluded.day, model = excluded.model, total = excluded.total, \
                  input = excluded.input, output = excluded.output, \
                  cached = excluded.cached, cache_written = excluded.cache_written \
                 WHERE COALESCE(excluded.total, 0) > COALESCE(usage_records.total, 0)",
            )
            .bind(&source)
            .bind(&record.key)
            .bind(record.day.to_string())
            .bind(model_name(record.model.as_deref()));
            bind_counts(query, &record.counts, RECORDS)?
                .execute(&mut *transaction)
                .await
                .table(RECORDS)?;
        }
        sqlx::query(
            "INSERT INTO usage_files (source, file_key, size, modified_ms, next_offset) \
             VALUES (?, ?, ?, ?, ?) \
             ON CONFLICT (source, file_key) DO UPDATE SET \
              size = excluded.size, modified_ms = excluded.modified_ms, \
              next_offset = excluded.next_offset",
        )
        .bind(&source)
        .bind(file_key)
        .bind(stored_count(mark.size, FILES)?)
        .bind(mark.modified_ms)
        .bind(stored_count(mark.offset, FILES)?)
        .execute(&mut *transaction)
        .await
        .table(FILES)?;
        transaction.commit().await.table(RECORDS)
    }

    async fn add_up(&self, source: TokenLogSource, first_day: NaiveDate) -> PersistenceResult<()> {
        let source = codec::encode(&source, DAYS)?;
        let first_day = first_day.to_string();
        let mut transaction = self.begin(DAYS).await?;
        for statement in [
            "DELETE FROM usage_days WHERE source = ? AND day >= ?",
            // SUM skips a NULL, which would pass off the known part as the
            // whole, so a part any record leaves out stays unknown.
            "INSERT INTO usage_days \
              (source, day, model, total, input, output, cached, cache_written) \
             SELECT source, day, model, \
              CASE WHEN COUNT(total) = COUNT(*) THEN SUM(total) END, \
              CASE WHEN COUNT(input) = COUNT(*) THEN SUM(input) END, \
              CASE WHEN COUNT(output) = COUNT(*) THEN SUM(output) END, \
              CASE WHEN COUNT(cached) = COUNT(*) THEN SUM(cached) END, \
              CASE WHEN COUNT(cache_written) = COUNT(*) THEN SUM(cache_written) END \
             FROM usage_records WHERE source = ? AND day >= ? \
             GROUP BY source, day, model",
            "DELETE FROM usage_records WHERE source = ? AND day < ?",
        ] {
            sqlx::query(statement)
                .bind(&source)
                .bind(&first_day)
                .execute(&mut *transaction)
                .await
                .table(DAYS)?;
        }
        transaction.commit().await.table(DAYS)
    }

    async fn read_log_days(&self, source: TokenLogSource) -> PersistenceResult<Vec<DayTokens>> {
        sqlx::query(
            "SELECT day, model, total, input, output, cached, cache_written \
             FROM usage_days WHERE source = ? ORDER BY day, model",
        )
        .bind(codec::encode(&source, DAYS)?)
        .fetch_all(self.repositories.pool())
        .await
        .table(DAYS)?
        .iter()
        .map(|row| day_tokens(row, DAYS))
        .collect()
    }

    async fn delete_logs(&self) -> PersistenceResult<()> {
        let mut transaction = self.begin(DAYS).await?;
        for statement in [
            "DELETE FROM usage_days",
            "DELETE FROM usage_records",
            "DELETE FROM usage_files",
        ] {
            sqlx::query(statement)
                .execute(&mut *transaction)
                .await
                .table(DAYS)?;
        }
        transaction.commit().await.table(DAYS)
    }

    async fn read_accounts(&self) -> PersistenceResult<Vec<StoredAccountTokens>> {
        let rows =
            sqlx::query("SELECT account_id, scope, through, lifetime, read_at FROM usage_accounts")
                .fetch_all(self.repositories.pool())
                .await
                .table(ACCOUNTS)?;
        let mut accounts = Vec::with_capacity(rows.len());
        for row in &rows {
            let mut account = account_tokens(row)?;
            account.tokens.days = sqlx::query(
                "SELECT day, model, total, input, output, cached, cache_written \
                 FROM usage_account_days WHERE account_id = ? ORDER BY day, model",
            )
            .bind(account.account_id.as_str())
            .fetch_all(self.repositories.pool())
            .await
            .table(ACCOUNT_DAYS)?
            .iter()
            .map(|row| day_tokens(row, ACCOUNT_DAYS))
            .collect::<PersistenceResult<_>>()?;
            accounts.push(account);
        }
        Ok(accounts)
    }

    async fn write_account(
        &self,
        account_id: &AccountId,
        tokens: &AccountTokens,
        read_at: DateTime<Utc>,
    ) -> PersistenceResult<()> {
        let mut transaction = self.begin(ACCOUNTS).await?;
        sqlx::query(
            "INSERT INTO usage_accounts (account_id, scope, through, lifetime, read_at) \
             VALUES (?, ?, ?, ?, ?) \
             ON CONFLICT (account_id) DO UPDATE SET \
              scope = excluded.scope, through = excluded.through, \
              lifetime = excluded.lifetime, read_at = excluded.read_at",
        )
        .bind(account_id.as_str())
        .bind(codec::encode(&tokens.scope, ACCOUNTS)?)
        .bind(tokens.through.to_string())
        .bind(
            tokens
                .lifetime
                .map(|count| stored_count(count, ACCOUNTS))
                .transpose()?,
        )
        .bind(codec::instant(read_at))
        .execute(&mut *transaction)
        .await
        .table(ACCOUNTS)?;
        for day in &tokens.days {
            sqlx::query("DELETE FROM usage_account_days WHERE account_id = ? AND day = ?")
                .bind(account_id.as_str())
                .bind(day.day.to_string())
                .execute(&mut *transaction)
                .await
                .table(ACCOUNT_DAYS)?;
        }
        for day in &tokens.days {
            let query = sqlx::query(
                "INSERT INTO usage_account_days \
                  (account_id, day, model, total, input, output, cached, cache_written) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(account_id.as_str())
            .bind(day.day.to_string())
            .bind(model_name(day.model.as_deref()));
            bind_counts(query, &day.counts, ACCOUNT_DAYS)?
                .execute(&mut *transaction)
                .await
                .table(ACCOUNT_DAYS)?;
        }
        transaction.commit().await.table(ACCOUNTS)
    }

    async fn delete_account(&self, account_id: &AccountId) -> PersistenceResult<()> {
        let mut transaction = self.begin(ACCOUNTS).await?;
        for statement in [
            "DELETE FROM usage_accounts WHERE account_id = ?",
            "DELETE FROM usage_account_days WHERE account_id = ?",
            "DELETE FROM usage_keys WHERE account_id = ?",
        ] {
            sqlx::query(statement)
                .bind(account_id.as_str())
                .execute(&mut *transaction)
                .await
                .table(ACCOUNTS)?;
        }
        transaction.commit().await.table(ACCOUNTS)
    }

    async fn read_key_scopes(&self) -> PersistenceResult<HashMap<AccountId, TokenScope>> {
        sqlx::query("SELECT account_id, scope FROM usage_keys")
            .fetch_all(self.repositories.pool())
            .await
            .table(KEYS)?
            .iter()
            .map(|row| {
                let id: String = row.try_get("account_id").table(KEYS)?;
                let scope: String = row.try_get("scope").table(KEYS)?;
                Ok((
                    AccountId::new(id).map_err(|_| rejected(KEYS, "account"))?,
                    codec::decode(&scope, KEYS)?,
                ))
            })
            .collect()
    }

    async fn write_key_scope(
        &self,
        account_id: &AccountId,
        scope: TokenScope,
    ) -> PersistenceResult<()> {
        sqlx::query(
            "INSERT INTO usage_keys (account_id, scope) VALUES (?, ?) \
             ON CONFLICT (account_id) DO UPDATE SET scope = excluded.scope",
        )
        .bind(account_id.as_str())
        .bind(codec::encode(&scope, KEYS)?)
        .execute(self.repositories.pool())
        .await
        .table(KEYS)
        .map(|_| ())
    }
}

/// Hands each port call to its query and names the durable owner of a failure.
#[async_trait]
impl TokenRepository for SqliteTokenAdapter {
    async fn load_settings(&self) -> Result<TokenLogSettings, RepositoryError> {
        self.read_settings().await.map_err(|e| map_error(&e))
    }

    async fn save_settings(&self, settings: &TokenLogSettings) -> Result<(), RepositoryError> {
        self.write_settings(settings)
            .await
            .map_err(|e| map_error(&e))
    }

    async fn file_marks(
        &self,
        source: TokenLogSource,
    ) -> Result<HashMap<String, FileMark>, RepositoryError> {
        self.read_marks(source).await.map_err(|e| map_error(&e))
    }

    async fn add_records(
        &self,
        source: TokenLogSource,
        records: &[TokenRecord],
        file_key: &str,
        mark: FileMark,
    ) -> Result<(), RepositoryError> {
        self.insert_records(source, records, file_key, mark)
            .await
            .map_err(|e| map_error(&e))
    }

    async fn total_days(
        &self,
        source: TokenLogSource,
        first_day: NaiveDate,
    ) -> Result<(), RepositoryError> {
        self.add_up(source, first_day)
            .await
            .map_err(|e| map_error(&e))
    }

    async fn log_days(&self, source: TokenLogSource) -> Result<Vec<DayTokens>, RepositoryError> {
        self.read_log_days(source).await.map_err(|e| map_error(&e))
    }

    async fn clear_logs(&self) -> Result<(), RepositoryError> {
        self.delete_logs().await.map_err(|e| map_error(&e))
    }

    async fn accounts(&self) -> Result<Vec<StoredAccountTokens>, RepositoryError> {
        self.read_accounts().await.map_err(|e| map_error(&e))
    }

    async fn save_account(
        &self,
        account_id: &AccountId,
        tokens: &AccountTokens,
        read_at: DateTime<Utc>,
    ) -> Result<(), RepositoryError> {
        self.write_account(account_id, tokens, read_at)
            .await
            .map_err(|e| map_error(&e))
    }

    async fn remove_account(&self, account_id: &AccountId) -> Result<(), RepositoryError> {
        self.delete_account(account_id)
            .await
            .map_err(|e| map_error(&e))
    }

    async fn key_scopes(&self) -> Result<HashMap<AccountId, TokenScope>, RepositoryError> {
        self.read_key_scopes().await.map_err(|e| map_error(&e))
    }

    async fn save_key_scope(
        &self,
        account_id: &AccountId,
        scope: TokenScope,
    ) -> Result<(), RepositoryError> {
        self.write_key_scope(account_id, scope)
            .await
            .map_err(|e| map_error(&e))
    }
}
