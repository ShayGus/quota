//! The immutable snapshot the backend publishes after every accepted change.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::account::{ConnectionState, ConnectionSummary, FetchState, VerifiedIdentity};
use crate::balance::{BalanceSummary, KeySpend};
use crate::group::{AccountGroup, GroupSnapshot};
use crate::ids::{AccountId, AppInstanceId, ConnectionId, QuotaWindowId};
use crate::provider::ProviderId;
use crate::quota::window::QuotaWindow;
use crate::ranking::{AccountOrder, OrderEntry};

/// The wire schema version of the published snapshot.
pub const SNAPSHOT_SCHEMA_VERSION: u32 = 1;

/// Whether the supervisor is scheduling reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case", tag = "kind", content = "reason")]
pub enum MonitoringState {
    /// Reads are scheduled.
    Running,
    /// The user paused monitoring.
    Paused,
    /// The supervisor stopped after a failure and is not scheduling.
    RecoveryRequired(String),
}

/// Whether durable storage is usable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case", tag = "kind", content = "detail")]
pub enum PersistenceStatus {
    /// Every durable owner is available.
    Available,
    /// One owner is degraded; readings continue without durable history.
    Degraded(String),
    /// A mandatory owner could not be opened, so no polling starts.
    RecoveryRequired(String),
}

/// One monitored account as the renderer sees it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct AccountSnapshot {
    /// Immutable account identity used by every row action.
    pub account_id: AccountId,
    /// The connection that authorises this account.
    pub connection_id: ConnectionId,
    /// The connection generation this reading belongs to.
    pub connection_generation: u32,
    /// The provider adapter.
    pub provider_id: ProviderId,
    /// The user-chosen display name. Presentation only.
    pub nickname: String,
    /// The verified principal, workspace, plan, and source.
    pub identity: Option<VerifiedIdentity>,
    /// Stable tie-break order, assigned when the connection was created.
    pub connection_ordinal: u32,
    /// Whether the account is monitored.
    pub monitoring_enabled: bool,
    /// Where the connection stands.
    pub connection_state: ConnectionState,
    /// How the last read went.
    pub fetch_state: FetchState,
    /// When a read was last attempted.
    #[specta(type = Option<String>)]
    pub last_attempt_at: Option<Timestamp>,
    /// When a reading was last accepted.
    #[specta(type = Option<String>)]
    pub last_success_at: Option<Timestamp>,
    /// When the next read may start.
    #[specta(type = Option<String>)]
    pub next_attempt_at: Option<Timestamp>,
    /// The account's quota windows.
    pub windows: Vec<QuotaWindow>,
    /// Windows the provider is expected to report but did not.
    pub expected_but_missing_window_ids: Vec<QuotaWindowId>,
    /// The order position, recorded so the reason is inspectable.
    pub order: AccountOrder,
    /// A prepaid balance, measured from its last top-up, when the account has one.
    pub balance: Option<BalanceSummary>,
    /// What the account's API key spent in the current periods, when its
    /// provider reports it.
    pub key_spend: Option<KeySpend>,
    /// Whether the card shows the account's API key spend limit.
    pub show_key_limit: bool,
    /// The provider account this account belongs to, when it is grouped.
    pub group: Option<AccountGroup>,
}

/// The complete application state at one revision.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct AppSnapshot {
    /// The wire schema version.
    pub schema_version: u32,
    /// Which application instance produced this snapshot.
    pub app_instance_id: AppInstanceId,
    /// Monotonic within one instance.
    pub revision: u32,
    /// When this snapshot was built.
    #[specta(type = String)]
    pub generated_at: Timestamp,
    /// Whether reads are being scheduled.
    pub monitoring_state: MonitoringState,
    /// Whether durable storage is usable.
    pub persistence_status: PersistenceStatus,
    /// Every connection, without any secret material.
    pub connections: Vec<ConnectionSummary>,
    /// Every monitored account.
    pub accounts: Vec<AccountSnapshot>,
    /// The canonical account order, in presentation sections.
    pub order: Vec<OrderEntry>,
    /// The account groups, each with its members and its account total.
    pub groups: Vec<GroupSnapshot>,
}

impl AppSnapshot {
    /// Borrows one account by immutable identity.
    #[must_use]
    pub fn account(&self, account_id: &AccountId) -> Option<&AccountSnapshot> {
        self.accounts
            .iter()
            .find(|account| &account.account_id == account_id)
    }

    /// The account identities in canonical order.
    #[must_use]
    pub fn ordered_account_ids(&self) -> Vec<&AccountId> {
        self.order.iter().map(|entry| &entry.account_id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ranking::{UnrankedOrder, UnrankedReason};

    fn account(account_id: &AccountId) -> AccountSnapshot {
        AccountSnapshot {
            account_id: account_id.clone(),
            connection_id: ConnectionId::new("c").unwrap(),
            connection_generation: 1,
            provider_id: ProviderId::Fixture,
            nickname: "Personal".into(),
            identity: None,
            connection_ordinal: 1,
            monitoring_enabled: true,
            connection_state: ConnectionState::Connected,
            fetch_state: FetchState::Idle,
            last_attempt_at: None,
            last_success_at: None,
            next_attempt_at: None,
            windows: Vec::new(),
            expected_but_missing_window_ids: Vec::new(),
            order: AccountOrder::Unranked(UnrankedOrder {
                reason: UnrankedReason::Incomplete,
                rule_version: 1,
            }),
            balance: None,
            key_spend: None,
            show_key_limit: false,
            group: None,
        }
    }

    #[test]
    fn finds_accounts_by_identity_not_position() {
        let first = AccountId::new("a").unwrap();
        let second = AccountId::new("b").unwrap();
        let missing = AccountId::new("missing").unwrap();
        let snapshot = AppSnapshot {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            app_instance_id: AppInstanceId::new("i").unwrap(),
            revision: 1,
            generated_at: Timestamp::UNIX_EPOCH,
            monitoring_state: MonitoringState::Running,
            persistence_status: PersistenceStatus::Available,
            connections: Vec::new(),
            accounts: vec![account(&first), account(&second)],
            order: Vec::new(),
            groups: Vec::new(),
        };
        assert_eq!(
            snapshot.account(&second).map(|a| a.nickname.as_str()),
            Some("Personal")
        );
        assert!(snapshot.account(&missing).is_none());
    }
}
