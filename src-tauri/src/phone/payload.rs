//! The trimmed copy a phone receives.
//!
//! Every identity in it is a position, such as `a2`, and every name goes
//! through [`Names`], which applies Hide account names before anything leaves
//! the host. The positions match the ones the desktop windows count from
//! (`src/shared/format/alias.ts`, `src/shared/format/group.ts`), so "Account 2"
//! is the same account in both places.

use std::collections::HashMap;

use quota_contracts::{
    PhoneAccount, PhoneGroup, PhoneGroupMembership, PhoneOrder, PhonePage, PhoneWindow, Preferences,
};
use quota_domain::balance::BalanceSummary;
use quota_domain::group::GroupSnapshot;
use quota_domain::ids::{AccountGroupId, AccountId};
use quota_domain::preferences::PrivacyAliasMode;
use quota_domain::quota::scope::ACCOUNT_RESOURCE;
use quota_domain::quota::window::QuotaWindow;
use quota_domain::ranking::AccountOrder;
use quota_domain::snapshot::{AccountSnapshot, AppSnapshot, MonitoringState};
use quota_domain::tokens::TokenReading;

use crate::bootstrap_helpers::usage_page_of;

/// Builds the copy one phone receives.
#[must_use]
pub(super) fn phone_page(
    snapshot: &AppSnapshot,
    preferences: &Preferences,
    tokens: &[TokenReading],
) -> PhonePage {
    let names = Names::new(snapshot, preferences);
    PhonePage {
        generated_at: snapshot.generated_at,
        monitoring_paused: snapshot.monitoring_state == MonitoringState::Paused,
        indicator_style: preferences.indicator_style,
        account_sort: preferences.account_sort,
        account_order: preferences
            .account_order
            .iter()
            .filter_map(|id| names.accounts.get(id))
            .map(|position| account_id(*position))
            .collect(),
        accounts: snapshot
            .accounts
            .iter()
            .filter_map(|account| names.account(account))
            .collect(),
        groups: snapshot
            .groups
            .iter()
            .filter_map(|group| names.group(group))
            .collect(),
        tokens: tokens
            .iter()
            .filter_map(|reading| names.tokens(reading))
            .collect(),
    }
}

/// What each account and group is called, and its position in this copy.
struct Names<'a> {
    hidden: bool,
    accounts: HashMap<&'a AccountId, usize>,
    groups: HashMap<&'a AccountGroupId, usize>,
}

impl<'a> Names<'a> {
    fn new(snapshot: &'a AppSnapshot, preferences: &Preferences) -> Self {
        Self {
            hidden: preferences.privacy.alias_mode == PrivacyAliasMode::StableAliases,
            accounts: positions(snapshot.accounts.iter().map(|account| &account.account_id)),
            groups: positions(snapshot.groups.iter().map(|group| &group.id)),
        }
    }

    /// The person's own name for it, unless names are hidden or the name is an
    /// address, which this copy never carries.
    fn shown(&self, name: &str, alias: String) -> String {
        if self.hidden || name.contains('@') {
            alias
        } else {
            name.to_owned()
        }
    }

    fn account(&self, account: &AccountSnapshot) -> Option<PhoneAccount> {
        let position = *self.accounts.get(&account.account_id)?;
        let id = account_id(position);
        let windows = account
            .windows
            .iter()
            .enumerate()
            .map(|(index, window)| phone_window(format!("{id}w{}", index + 1), window))
            .collect();
        Some(PhoneAccount {
            id,
            provider_id: account.provider_id,
            name: self.shown(&account.nickname, format!("Account {position}")),
            connection_ordinal: account.connection_ordinal,
            monitoring_enabled: account.monitoring_enabled,
            connection_state: account.connection_state,
            fetch_state: account.fetch_state,
            last_success_at: account.last_success_at,
            order: match &account.order {
                AccountOrder::Ranked(order) => PhoneOrder::Ranked {
                    remaining_percent: order.remaining_percent,
                },
                AccountOrder::Unranked(order) => PhoneOrder::Unranked {
                    reason: order.reason,
                },
            },
            windows,
            balance: account.balance.as_ref().map(card_balance),
            key_spend: account.key_spend.clone(),
            show_key_limit: account.show_key_limit,
            group: account.group.as_ref().and_then(|group| {
                Some(PhoneGroupMembership {
                    id: group_id(*self.groups.get(&group.id)?),
                    key_shown: group.key_shown,
                })
            }),
            usage_page: usage_page_of(account.provider_id).map(str::to_owned),
        })
    }

    /// An account's counts under the name and identity its card has here. The
    /// models stay on the computer.
    fn tokens(&self, reading: &TokenReading) -> Option<TokenReading> {
        let (id, name) = match &reading.name {
            Some(name) => {
                let (_, position) = self
                    .accounts
                    .iter()
                    .find(|(id, _)| id.as_str() == reading.id)?;
                let alias = format!("Account {position}");
                (account_id(*position), Some(self.shown(name, alias)))
            }
            None => (reading.id.clone(), None),
        };
        Some(TokenReading {
            id,
            name,
            models: Vec::new(),
            ..reading.clone()
        })
    }

    fn group(&self, group: &GroupSnapshot) -> Option<PhoneGroup> {
        let position = *self.groups.get(&group.id)?;
        Some(PhoneGroup {
            id: group_id(position),
            provider_id: group.provider_id,
            name: self.shown(&group.name, format!("Group {position}")),
            account_ids: group
                .account_ids
                .iter()
                .filter_map(|id| self.accounts.get(id))
                .map(|position| account_id(*position))
                .collect(),
            key_spend: group.key_spend.clone(),
            spend_shown: group.spend_shown,
            usage_page: usage_page_of(group.provider_id).map(str::to_owned),
        })
    }
}

/// Each identity's position from one, in identity order.
fn positions<'a, T: Ord + std::hash::Hash>(
    ids: impl Iterator<Item = &'a T>,
) -> HashMap<&'a T, usize> {
    let mut sorted: Vec<&T> = ids.collect();
    sorted.sort();
    sorted
        .into_iter()
        .enumerate()
        .map(|(index, id)| (id, index + 1))
        .collect()
}

fn account_id(position: usize) -> String {
    format!("a{position}")
}

fn group_id(position: usize) -> String {
    format!("g{position}")
}

fn phone_window(id: String, window: &QuotaWindow) -> PhoneWindow {
    PhoneWindow {
        id,
        account_wide: window.scope.resource().as_str() == ACCOUNT_RESOURCE,
        label: window.scope.label().to_owned(),
        category: window.category,
        metric_role: window.metric_role,
        measurement: window.measurement.clone(),
        boundary: window.boundary,
        valid_until: window.valid_until,
    }
}

/// The balance a card draws: the newest top-up and the first credit to expire,
/// never the whole history.
fn card_balance(balance: &BalanceSummary) -> BalanceSummary {
    BalanceSummary {
        top_ups: balance.top_ups.first().copied().into_iter().collect(),
        credits: balance.credits.first().cloned().into_iter().collect(),
        cycle_spend: None,
        ..balance.clone()
    }
}

#[cfg(test)]
#[path = "payload_tests.rs"]
mod tests;
