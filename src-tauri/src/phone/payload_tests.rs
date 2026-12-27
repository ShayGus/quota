//! Intent: a phone receives readings and names, never an identity label, an
//! address, or a connection detail, and no real name while Hide account names
//! is on.

use quota_domain::account::{ConnectionState, FetchState, VerifiedIdentity};
use quota_domain::group::{AccountGroup, GroupSnapshot};
use quota_domain::ids::{AccountGroupId, AccountId, AppInstanceId, ConnectionId};
use quota_domain::preferences::PrivacyAliasMode;
use quota_domain::provider::ProviderId;
use quota_domain::quota::window::SourceKind;
use quota_domain::ranking::{AccountOrder, UnrankedOrder, UnrankedReason};
use quota_domain::snapshot::{
    AccountSnapshot, AppSnapshot, MonitoringState, PersistenceStatus, SNAPSHOT_SCHEMA_VERSION,
};
use quota_domain::tokens::{
    ModelTokens, TokenCounts, TokenDays, TokenLogSource, TokenReading, TokenScope, TokenSource,
};

use super::phone_page;

fn account(id: &str, nickname: &str) -> AccountSnapshot {
    AccountSnapshot {
        account_id: AccountId::new(id).unwrap(),
        connection_id: ConnectionId::new("connection-7f3a").unwrap(),
        connection_generation: 1,
        provider_id: ProviderId::Openrouter,
        nickname: nickname.to_owned(),
        identity: Some(VerifiedIdentity {
            principal_label: "robin@example.test".to_owned(),
            workspace_label: Some("Example Studio".to_owned()),
            plan_label: None,
            source: SourceKind::DocumentedApi,
        }),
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
        group: Some(AccountGroup {
            id: AccountGroupId::new("group-51c2").unwrap(),
            name: "Studio keys".to_owned(),
            spend_shown: true,
            key_shown: true,
        }),
    }
}

fn overview(accounts: Vec<AccountSnapshot>) -> AppSnapshot {
    AppSnapshot {
        schema_version: SNAPSHOT_SCHEMA_VERSION,
        app_instance_id: AppInstanceId::new("instance-90de").unwrap(),
        revision: 4,
        generated_at: chrono::DateTime::UNIX_EPOCH,
        monitoring_state: MonitoringState::Running,
        persistence_status: PersistenceStatus::Available,
        connections: Vec::new(),
        groups: vec![GroupSnapshot {
            id: AccountGroupId::new("group-51c2").unwrap(),
            provider_id: ProviderId::Openrouter,
            name: "Studio keys".to_owned(),
            account_ids: accounts.iter().map(|a| a.account_id.clone()).collect(),
            balance: None,
            key_spend: None,
            spend_shown: true,
        }],
        accounts,
        order: Vec::new(),
    }
}

fn preferences(alias_mode: PrivacyAliasMode) -> quota_contracts::Preferences {
    let mut preferences = crate::bootstrap_helpers::from_persisted(
        &quota_domain::preferences::PresentationPreferences::default(),
        &quota_domain::preferences::OperationalPreferences::default(),
    );
    preferences.privacy.alias_mode = alias_mode;
    preferences
}

fn names(page: &quota_contracts::PhonePage) -> Vec<&str> {
    page.accounts
        .iter()
        .map(|account| account.name.as_str())
        .chain(page.groups.iter().map(|group| group.name.as_str()))
        .collect()
}

#[test]
fn no_identity_or_internal_id_leaves_the_host() {
    let page = phone_page(
        &overview(vec![
            account("account-b1", "Work"),
            account("account-a9", "robin@example.test"),
        ]),
        &preferences(PrivacyAliasMode::Off),
        &[],
    );
    // Listed as sent; numbered by the order of their real ids.
    assert_eq!(names(&page), ["Work", "Account 1", "Studio keys"]);

    let sent = serde_json::to_string(&page).unwrap();
    for private in [
        "robin",
        "example.test",
        "Example Studio",
        "account-b1",
        "account-a9",
        "connection-7f3a",
        "group-51c2",
        "instance-90de",
    ] {
        assert!(!sent.contains(private), "{private} was sent: {sent}");
    }
}

#[test]
fn hidden_names_are_replaced_before_the_copy_leaves() {
    let page = phone_page(
        &overview(vec![
            account("account-b1", "Work"),
            account("account-a9", "Personal"),
        ]),
        &preferences(PrivacyAliasMode::StableAliases),
        &[],
    );
    assert_eq!(names(&page), ["Account 2", "Account 1", "Group 1"]);
    let sent = serde_json::to_string(&page).unwrap();
    for name in ["Work", "Personal", "Studio keys"] {
        assert!(!sent.contains(name), "{name} was sent: {sent}");
    }
}

/// The ask: token counts on the phone page carry their scope and source, and
/// keep the page's rule about names.
#[test]
fn token_counts_take_their_card_s_name_and_leave_models_behind() {
    let reading = |id: &str, name: Option<&str>, source| TokenReading {
        id: id.to_owned(),
        name: name.map(str::to_owned),
        source,
        scope: TokenScope::OneWorkspace,
        days: TokenDays::Utc,
        since: None,
        through: "2026-12-23".parse().unwrap(),
        read_at: None,
        problem: None,
        periods: Vec::new(),
        models: vec![ModelTokens {
            model: "vendor/private-tune".to_owned(),
            counts: TokenCounts::total_only(5),
        }],
    };
    let logs = TokenSource::Logs {
        tool: TokenLogSource::ClaudeCode,
    };
    let page = phone_page(
        &overview(vec![
            account("account-b1", "Work"),
            account("account-a9", "Personal"),
        ]),
        &preferences(PrivacyAliasMode::StableAliases),
        &[
            reading("account-b1", Some("Work"), TokenSource::OpenrouterActivity),
            reading("claude_code", None, logs),
            reading("account-gone", Some("Gone"), TokenSource::CodexAccount),
        ],
    );
    let shown: Vec<_> = page
        .tokens
        .iter()
        .map(|tokens| (tokens.id.as_str(), tokens.name.as_deref(), tokens.source))
        .collect();
    assert_eq!(
        shown,
        [
            ("a2", Some("Account 2"), TokenSource::OpenrouterActivity),
            ("claude_code", None, logs),
        ]
    );
    assert_eq!(page.tokens[0].scope, TokenScope::OneWorkspace);
    assert!(page.tokens.iter().all(|tokens| tokens.models.is_empty()));
}
