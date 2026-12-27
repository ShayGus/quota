//! The phone page port over `SQLite`: its settings row and its paired phones.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use quota_core::ports::{PhonePageConfig, PhonePageRepository, RepositoryError, StoredPhone};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

use super::map_error;
use crate::error::{PersistenceError, PersistenceResult, TableContext};
use crate::sqlite::{SqliteRepositories, codec};

const SETTINGS: &str = "phone_page";
const PHONES: &str = "paired_phones";

/// Implements the phone page port over one migrated `SQLite` pool.
#[derive(Clone, Debug)]
pub struct SqlitePhonePageAdapter {
    repositories: SqliteRepositories,
}

impl SqlitePhonePageAdapter {
    /// Wraps the already-open repository set.
    #[must_use]
    pub const fn new(repositories: SqliteRepositories) -> Self {
        Self { repositories }
    }

    async fn read_config(&self) -> PersistenceResult<Option<PhonePageConfig>> {
        let row = sqlx::query(
            "SELECT enabled, port, host_names_json, tailscale_login, tailscale_address \
             FROM phone_page WHERE id = 1",
        )
        .fetch_optional(self.repositories.pool())
        .await
        .table(SETTINGS)?;
        row.map(|row| {
            let port: i64 = row.try_get("port").table(SETTINGS)?;
            let names: String = row.try_get("host_names_json").table(SETTINGS)?;
            Ok(PhonePageConfig {
                enabled: row.try_get("enabled").table(SETTINGS)?,
                port: u16::try_from(port).map_err(|_| rejected("port"))?,
                host_names: serde_json::from_str(&names).map_err(|_| rejected("host names"))?,
                tailscale_login: row.try_get("tailscale_login").table(SETTINGS)?,
                tailscale_address: row.try_get("tailscale_address").table(SETTINGS)?,
            })
        })
        .transpose()
    }

    async fn write_config(&self, config: &PhonePageConfig) -> PersistenceResult<()> {
        sqlx::query(
            "INSERT INTO phone_page \
              (id, enabled, port, host_names_json, tailscale_login, tailscale_address) \
             VALUES (1, ?, ?, ?, ?, ?) \
             ON CONFLICT (id) DO UPDATE SET \
              enabled = excluded.enabled, \
              port = excluded.port, \
              host_names_json = excluded.host_names_json, \
              tailscale_login = excluded.tailscale_login, \
              tailscale_address = excluded.tailscale_address",
        )
        .bind(config.enabled)
        .bind(i64::from(config.port))
        .bind(codec::json(&config.host_names, SETTINGS)?)
        .bind(config.tailscale_login.as_deref())
        .bind(config.tailscale_address.as_deref())
        .execute(self.repositories.pool())
        .await
        .table(SETTINGS)
        .map(|_| ())
    }

    async fn read_phones(&self) -> PersistenceResult<Vec<StoredPhone>> {
        sqlx::query(
            "SELECT id, label, paired_at, last_seen_at FROM paired_phones \
             ORDER BY paired_at, id",
        )
        .fetch_all(self.repositories.pool())
        .await
        .table(PHONES)?
        .iter()
        .map(phone)
        .collect()
    }

    async fn insert_phone(&self, phone: &StoredPhone, key_hash: &str) -> PersistenceResult<()> {
        sqlx::query(
            "INSERT INTO paired_phones (id, label, key_hash, paired_at, last_seen_at) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&phone.id)
        .bind(&phone.label)
        .bind(key_hash)
        .bind(codec::instant(phone.paired_at))
        .bind(codec::instant(phone.last_seen_at))
        .execute(self.repositories.pool())
        .await
        .table(PHONES)
        .map(|_| ())
    }

    async fn find_phone(&self, key_hash: &str) -> PersistenceResult<Option<StoredPhone>> {
        sqlx::query(
            "SELECT id, label, paired_at, last_seen_at FROM paired_phones WHERE key_hash = ?",
        )
        .bind(key_hash)
        .fetch_optional(self.repositories.pool())
        .await
        .table(PHONES)?
        .as_ref()
        .map(phone)
        .transpose()
    }
}

fn rejected(reason: &'static str) -> PersistenceError {
    PersistenceError::RowRejected {
        table: SETTINGS,
        reason,
    }
}

fn phone(row: &SqliteRow) -> PersistenceResult<StoredPhone> {
    let paired_at: String = row.try_get("paired_at").table(PHONES)?;
    let last_seen_at: String = row.try_get("last_seen_at").table(PHONES)?;
    Ok(StoredPhone {
        id: row.try_get("id").table(PHONES)?,
        label: row.try_get("label").table(PHONES)?,
        paired_at: codec::parse_instant(&paired_at, PHONES)?,
        last_seen_at: codec::parse_instant(&last_seen_at, PHONES)?,
    })
}

#[async_trait]
impl PhonePageRepository for SqlitePhonePageAdapter {
    async fn load_config(&self) -> Result<Option<PhonePageConfig>, RepositoryError> {
        self.read_config().await.map_err(|error| map_error(&error))
    }

    async fn save_config(&self, config: &PhonePageConfig) -> Result<(), RepositoryError> {
        self.write_config(config)
            .await
            .map_err(|error| map_error(&error))
    }

    async fn phones(&self) -> Result<Vec<StoredPhone>, RepositoryError> {
        self.read_phones().await.map_err(|error| map_error(&error))
    }

    async fn add_phone(&self, phone: &StoredPhone, key_hash: &str) -> Result<(), RepositoryError> {
        self.insert_phone(phone, key_hash)
            .await
            .map_err(|error| map_error(&error))
    }

    async fn phone_by_hash(&self, key_hash: &str) -> Result<Option<StoredPhone>, RepositoryError> {
        self.find_phone(key_hash)
            .await
            .map_err(|error| map_error(&error))
    }

    async fn mark_seen(&self, id: &str, at: DateTime<Utc>) -> Result<(), RepositoryError> {
        sqlx::query("UPDATE paired_phones SET last_seen_at = ? WHERE id = ?")
            .bind(codec::instant(at))
            .bind(id)
            .execute(self.repositories.pool())
            .await
            .table(PHONES)
            .map(|_| ())
            .map_err(|error| map_error(&error))
    }

    async fn remove_phone(&self, id: &str) -> Result<(), RepositoryError> {
        sqlx::query("DELETE FROM paired_phones WHERE id = ?")
            .bind(id)
            .execute(self.repositories.pool())
            .await
            .table(PHONES)
            .map(|_| ())
            .map_err(|error| map_error(&error))
    }
}
