/**
 * The phone's copy, in the shapes the overview's cards draw.
 *
 * The cards read the desktop's snapshot types. What the host left out of the
 * phone's copy is filled here with a value that says nothing, never a guess.
 */
import type {
  AccountOrder,
  AccountSnapshot,
  GroupSnapshot,
  PhoneAccount,
  PhoneGroup,
  PhonePage,
  PhoneWindow,
  QuotaWindow,
} from "../generated/bindings";
import { overviewItems, type OverviewItem } from "../features/overview/items";
import { ACCOUNT_RESOURCE } from "../features/overview/reading";
import { placeAccounts } from "../shared/state/order";

/** The page as cards, with each card's usage page beside them. */
export interface PhoneView {
  readonly items: readonly OverviewItem[];
  /** By the account's or the group's identity in this copy. */
  readonly usagePages: ReadonlyMap<string, string>;
}

/**
 * `away` is a page shown while the computer does not answer. Its accounts then
 * read as offline, because a kept reading is never a current one.
 */
export function phoneView(page: PhonePage, away: boolean): PhoneView {
  const accounts = page.accounts.map((account) => {
    const shown = accountOf(account, page);
    return away && (shown.fetch_state === "idle" || shown.fetch_state === "fetching")
      ? { ...shown, fetch_state: "offline" as const }
      : shown;
  });
  return {
    items: overviewItems(placeAccounts(accounts, page), page.groups.map(groupOf)),
    usagePages: new Map(
      [...page.accounts, ...page.groups].flatMap(({ id, usage_page }) =>
        usage_page === null ? [] : [[id, usage_page] as const],
      ),
    ),
  };
}

function accountOf(account: PhoneAccount, page: PhonePage): AccountSnapshot {
  const group = page.groups.find((candidate) => candidate.id === account.group?.id);
  return {
    account_id: account.id,
    connection_id: "",
    connection_generation: 0,
    provider_id: account.provider_id,
    nickname: account.name,
    identity: null,
    connection_ordinal: account.connection_ordinal,
    monitoring_enabled: account.monitoring_enabled,
    connection_state: account.connection_state,
    fetch_state: account.fetch_state,
    last_attempt_at: null,
    last_success_at: account.last_success_at,
    next_attempt_at: null,
    windows: account.windows.map((window) => windowOf(window, page)),
    expected_but_missing_window_ids: [],
    order: orderOf(account),
    balance: account.balance,
    key_spend: account.key_spend,
    show_key_limit: account.show_key_limit,
    group:
      account.group === null || group === undefined
        ? null
        : {
            id: group.id,
            name: group.name,
            spend_shown: group.spend_shown,
            key_shown: account.group.key_shown,
          },
  };
}

function orderOf({ order }: PhoneAccount): AccountOrder {
  return order.kind === "ranked"
    ? {
        kind: "ranked",
        value: {
          remaining_percent: order.remaining_percent,
          controlling_window_id: "",
          scope_label: "",
          rule_version: 0,
        },
      }
    : { kind: "unranked", value: { reason: order.reason, rule_version: 0 } };
}

function windowOf(window: PhoneWindow, page: PhonePage): QuotaWindow {
  return {
    id: window.id,
    provider_bucket_id: null,
    pool_id: "",
    scope: {
      resource: window.account_wide ? ACCOUNT_RESOURCE : "part",
      label: window.label,
    },
    category: window.category,
    semantics: "unknown",
    duration: null,
    metric_role: window.metric_role,
    enforcement: "unknown",
    measurement: window.measurement,
    period_started_at: null,
    boundary: window.boundary,
    observed_at: null,
    received_at: page.generated_at,
    valid_until: window.valid_until,
    source: "manual",
    completeness: "complete",
    definition_version: 0,
    issues: [],
  };
}

function groupOf(group: PhoneGroup): GroupSnapshot {
  return {
    id: group.id,
    provider_id: group.provider_id,
    name: group.name,
    account_ids: group.account_ids,
    balance: null,
    key_spend: group.key_spend,
    spend_shown: group.spend_shown,
  };
}
