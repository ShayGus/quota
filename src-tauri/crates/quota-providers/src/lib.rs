//! Provider adapters for Quota.
//!
//! Each module here is one connector: it reads its provider's quota source
//! within a bounded HTTP boundary and normalises the payload into
//! [`quota_domain::quota::window::QuotaWindow`] values. Nothing in this crate
//! starts a conversation, a turn, or a tool call, and nothing writes to,
//! refreshes, or rotates an externally owned credential.
//!
//! # Compiled-in providers
//!
//! [`ProviderRegistry`] holds only the adapters this build contains. A provider
//! with no compiled adapter has no entry, so a caller receives `None` and the
//! application reports an explicit unsupported-provider state. There is no
//! dynamic adapter lookup and no downloaded parser code.
//!
//! # Schema risk
//!
//! The field spellings, endpoint paths, and payload shapes are recorded in
//! `README.md`; live-login verification status is owned by `docs/providers.md`
//! at the repository root. Undocumented endpoints can change without notice. The
//! decoders tolerate unknown fields and accept every documented spelling of every
//! field, so an added provider field cannot fail a parse or silently change what
//! a number means.
//!
//! # Credentials
//!
//! Externally owned credential files remain read-only; see [`credentials`] for
//! their readers and `keyed` for app-owned keys. This crate never logs a token,
//! a cookie, an address, a profile path, a request body, or a full URL.

#![forbid(unsafe_code)]
// Provider failures are mapped onto this crate's closed `ProviderError`, whose
// variant is the classification the supervisor acts on. Response bodies and
// transport text are deliberately not carried across that boundary.
#![expect(
    clippy::map_err_ignore,
    reason = "ProviderError's variant is the classification; response text is not carried"
)]

pub mod credentials;
pub(crate) mod decode;
pub(crate) mod device;
pub(crate) mod grok;
pub(crate) mod http;
pub(crate) mod keyed;
pub mod offline;
pub mod registry;
pub mod secrets;
pub mod token_logs;

pub(crate) mod antigravity;
pub(crate) mod claude;
pub(crate) mod codex;
pub(crate) mod cursor;
pub(crate) mod kimi;
pub(crate) mod minimax;
pub(crate) mod muse;
pub(crate) mod ollama;
pub(crate) mod opencode_go;
pub(crate) mod openrouter;
pub mod platform;
pub(crate) mod post;
pub(crate) mod typesafe;
pub(crate) mod zai;

#[cfg(feature = "test-fixtures")]
pub mod fixture;

pub use http::install_crypto_provider;
pub use offline::{OfflineReading, decode_offline};
pub use registry::ProviderRegistry;

#[cfg(feature = "test-fixtures")]
pub use fixture::{FixtureAdapter, FixtureProfile};

/// Google Antigravity's adapter over an environment a test decides.
///
/// Available only with the non-default `test-fixtures` feature. `lookup` stands
/// in for the environment variables that say where the program and the person's
/// home are, and `limit` for the time one read may take.
#[cfg(feature = "test-fixtures")]
#[must_use]
pub fn antigravity_within(
    lookup: platform::Lookup<'_>,
    limit: std::time::Duration,
) -> std::sync::Arc<dyn quota_core::ports::ProviderAdapter> {
    std::sync::Arc::new(antigravity::AntigravityAdapter::within(lookup, limit))
}

/// Retargets every provider at one base URL in a fixture build.
///
/// Available only with the non-default `test-fixtures` feature. Supply an
/// origin without a trailing slash, such as `http://127.0.0.1:8080`; subsequent
/// GET and POST requests replace their production origin while retaining the
/// path and query, including requests from [`ProviderRegistry::production`].
///
/// The base is process-wide and persists for the rest of the process unless
/// replaced by another call. Configure it before requests in an isolated test
/// process, using synthetic credentials. There is no reset operation.
#[cfg(feature = "test-fixtures")]
pub fn retarget(base: &str) {
    http::retarget(base);
}
