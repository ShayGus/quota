//! What the optional phone page needs from durable state.

use async_trait::async_trait;
use chrono::{DateTime, Utc};

use super::RepositoryError;

/// How the phone page is reached, as the person set it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhonePageConfig {
    /// Whether the page is served at all.
    pub enabled: bool,
    /// The loopback port it is served on.
    pub port: u16,
    /// The addresses the person typed, lowercase, each with its port when it
    /// is not 443. Empty while Tailscale gives the address.
    pub host_names: Vec<String>,
    /// The Tailscale sign-in every request must also carry. Only a version
    /// that could still set one left it here.
    pub tailscale_login: Option<String>,
    /// The address Quota set up with Tailscale, with its port when it is not
    /// 443. While it is kept, Tailscale may hold an entry of Quota's.
    pub tailscale_address: Option<String>,
}

/// One paired phone. It carries no key: only the store holds the key's hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredPhone {
    /// The phone's own identity, used to remove it.
    pub id: String,
    /// What kind of phone it is, such as `iPhone`.
    pub label: String,
    /// When it was paired.
    pub paired_at: DateTime<Utc>,
    /// When it last read the page.
    pub last_seen_at: DateTime<Utc>,
}

/// The phone page's settings and its paired phones.
#[async_trait]
pub trait PhonePageRepository: Send + Sync {
    /// Loads the settings, or `None` before the page was ever set up.
    async fn load_config(&self) -> Result<Option<PhonePageConfig>, RepositoryError>;

    /// Saves the settings.
    async fn save_config(&self, config: &PhonePageConfig) -> Result<(), RepositoryError>;

    /// Lists the paired phones, the first paired first.
    async fn phones(&self) -> Result<Vec<StoredPhone>, RepositoryError>;

    /// Adds a phone with the hash of its key.
    async fn add_phone(&self, phone: &StoredPhone, key_hash: &str) -> Result<(), RepositoryError>;

    /// Finds the phone whose key has this hash.
    async fn phone_by_hash(&self, key_hash: &str) -> Result<Option<StoredPhone>, RepositoryError>;

    /// Records when a phone last read the page.
    async fn mark_seen(&self, id: &str, at: DateTime<Utc>) -> Result<(), RepositoryError>;

    /// Removes a phone, so its key opens nothing.
    async fn remove_phone(&self, id: &str) -> Result<(), RepositoryError>;
}
