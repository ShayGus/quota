//! The interfaces the application depends on.
//!
//! Everything the core needs from the outside world is declared here as a
//! trait. The core never imports a concrete provider, a storage plugin, or a
//! notification implementation.

pub mod device;
pub mod phone;
pub mod provider;
pub mod publisher;
pub mod repository;
pub mod secrets;
pub mod tokens;

pub use device::{ConsoleSignIn, DeviceAuthorization, DevicePoll};
pub use phone::{PhonePageConfig, PhonePageRepository, StoredPhone};
pub use provider::{
    ClientProblem, ConnectionBinding, DiscoveredAccount, FetchOutcome, ProviderAdapter,
    ProviderError, ProviderFuture, QuotaRead, ReadContext, SignInRenewal,
};
pub use publisher::{NativeError, PublishError, SnapshotPublisher, WindowController};
pub use repository::{
    AccountRepository, AlertEpisode, AlertLevel, BackoffRepository, BackoffState,
    HistoryRepository, MonitoringRepository, OperationalPreferencesRepository,
    PreferenceRepository, RepositoryError, StoredAccount, default_history_retention,
};
pub use secrets::{Secret, SecretStore, SecretStoreError};
pub use tokens::{
    FileMark, LogFolder, StoredAccountTokens, TokenLogSettings, TokenRecord, TokenRepository,
};
