//! Durable state for Quota.
//!
//! This crate owns two durable owners and nothing else:
//!
//! - [`sqlite`] holds typed repositories over one `SQLite` pool. The pool is
//!   opened and migrated once by the caller; cloning the handle never opens a
//!   second pool and never claims a second migration owner.
//! - [`store`] holds the versioned presentation-preferences document. It is
//!   non-transactional by nature, so no setting that must commit together with
//!   monitoring or alert state lives there.
//!
//! `tauri-plugin-sql` hosts the database, so the desktop host resolves the
//! plugin's pool and injects it with [`sqlite::SqliteRepositories::new`]. The
//! preference store is reached through [`store::PreferenceDocumentStore`], and
//! the plugin-backed implementation of that trait lives behind the
//! `tauri-plugins` feature.
//!
//! No token, cookie, authorization header, or credential locator belongs in
//! either owner. A phone paired with the phone page is known only by the
//! SHA-256 hash of its key, which cannot be turned back into the key.

#![forbid(unsafe_code)]
// `SQLx` and JSON failures are mapped onto this crate's closed
// `PersistenceError`, whose variant is the contract the desktop host renders.
// Driver text never reaches that surface, so each mapping discards it on
// purpose.
#![expect(
    clippy::map_err_ignore,
    reason = "PersistenceError's variant is the rendered contract; SQLx text is not"
)]

pub mod error;
pub mod ports;
pub mod sqlite;
pub mod store;

pub use error::{PersistenceError, PersistenceResult};
pub use ports::{SqliteBackoffRepository, SqliteRateLimitProbe};
pub use sqlite::{SqlitePoolSettings, SqliteRepositories};
pub use store::PresentationPreferencesCodec;
