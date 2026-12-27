/**
 * Fixtures for the renderer tests.
 *
 * Each fixture is built from the generated contract types, so a change to the
 * contract breaks these fixtures at compile time rather than at run time.
 */
import type {
  KeySpend,
  AccountSnapshot,
  AppSnapshot,
  BalanceSummary,
  BoundaryKind,
  ConnectionProgress,
  Measurement,
  MonitoringState,
  PersistenceStatus,
  Preferences,
  ProviderId,
  QuotaWindow,
  TokenCounts,
  TokenReading,
  UnrankedReason,
  VerifiedCandidate,
} from "../src/generated/bindings";

/** A timestamp far enough in the future that fixtures never expire. */
export const NOW = Date.parse("2026-10-01T12:00:00.000Z");

/** Builds one window with an explicit measurement. */
export function window(
  id: string,
  category: QuotaWindow["category"],
  measurement: Measurement,
  options: {
    readonly label?: string;
    readonly resource?: string;
    readonly boundaryAt?: string | null;
    readonly boundaryKind?: BoundaryKind;
    readonly role?: QuotaWindow["metric_role"];
  } = {},
): QuotaWindow {
  return {
    id: id,
    provider_bucket_id: null,
    pool_id: "pool-1",
    scope: {
      resource: options.resource ?? "account",
      label: options.label ?? "Subscription",
    },
    category,
    semantics: "anchored_period",
    duration: null,
    metric_role: options.role ?? "included_allowance",
    enforcement: "hard",
    measurement,
    period_started_at: null,
    boundary:
      options.boundaryAt === null
        ? null
        : {
            at: options.boundaryAt ?? "2026-10-01T14:00:00.000Z",
            kind: options.boundaryKind ?? "full_reset",
          },
    observed_at: "2026-10-01T11:59:00.000Z",
    received_at: "2026-10-01T11:59:00.000Z",
    valid_until: null,
    source: "documented_api",
    completeness: "complete",
    definition_version: 1,
    issues: [],
  };
}

/** A percentage reading from a remaining value. */
export function percent(remaining: number): Measurement {
  return {
    kind: "percentage",
    value: {
      used_percent: 100 - remaining,
      remaining_percent: remaining,
      precision: 0,
    },
  };
}

/**
 * An OpenRouter-style prepaid balance, in cents: $37.20 left of a $50.00
 * top-up on 28 Sep, two top-ups seen, $3.10 a day, so about twelve days left.
 * The host's ledger gives the summary; the window is measured from it.
 */
export function prepaidBalance(
  options: {
    readonly balance?: number;
    readonly baseline?: number;
    readonly baselineKind?: BalanceSummary["baseline_kind"];
    readonly runway?: BalanceSummary["runway"];
    readonly topUps?: BalanceSummary["top_ups"];
    readonly credits?: BalanceSummary["credits"];
    readonly cycleSpend?: BalanceSummary["cycle_spend"];
  } = {},
): { readonly window: QuotaWindow; readonly summary: BalanceSummary } {
  const balance = options.balance ?? 3720;
  const baseline = options.baseline ?? 5000;
  const summary: BalanceSummary = {
    currency: "USD",
    scale: 2,
    balance_minor: balance,
    baseline_minor: baseline,
    baseline_at: "2026-09-28T12:00:00.000Z",
    baseline_kind: options.baselineKind ?? "top_up",
    loaded_minor: 12500,
    spent_minor: 12500 - balance,
    top_ups: options.topUps ?? [
      {
        detected_at: "2026-09-28T12:00:00.000Z",
        amount_minor: 5000,
        balance_after_minor: baseline,
      },
      {
        detected_at: "2026-09-02T12:00:00.000Z",
        amount_minor: 2500,
        balance_after_minor: 3100,
      },
    ],
    runway:
      options.runway === undefined
        ? { spend_per_day_minor: 310, days_left: 12 }
        : options.runway,
    credits: options.credits ?? [],
    cycle_spend: options.cycleSpend ?? null,
  };
  const window_: QuotaWindow = window(
    "or-balance",
    "custom",
    {
      kind: "money",
      value: {
        currency: "USD",
        scale: 2,
        used_minor_units: Math.max(0, baseline - balance),
        remaining_minor_units: balance,
        limit_minor_units: baseline,
      },
    },
    {
      label: "Credit balance",
      resource: "credits",
      role: "prepaid_balance",
      boundaryAt: null,
    },
  );
  return { window: window_, summary };
}

/** An OpenRouter key's monthly spend limit, in cents: $11.60 left of $20.00. */
export function keyLimit(): QuotaWindow {
  return window(
    "or-key",
    "monthly",
    {
      kind: "money",
      value: {
        currency: "USD",
        scale: 2,
        used_minor_units: 840,
        remaining_minor_units: 1160,
        limit_minor_units: 2000,
      },
    },
    {
      label: "API key limit",
      role: "extra_spend_cap",
      boundaryAt: "2026-11-01T00:00:00.000Z",
      boundaryKind: "billing_boundary",
    },
  );
}

/** What a key spent, in US cents. */
export function usdSpend(
  today: number | null,
  week: number | null,
  month: number | null,
): KeySpend {
  return {
    currency: "USD",
    scale: 2,
    periods: { today_minor: today, week_minor: week, month_minor: month },
  };
}

/** A reading the source could not provide. */
export function unavailable(): Measurement {
  return { kind: "unavailable", value: "not_reported" };
}

/** Builds one account. */
export function account(
  id: string,
  provider: ProviderId,
  ordinal: number,
  windows: readonly QuotaWindow[],
  options: {
    readonly nickname?: string;
    readonly monitoringEnabled?: boolean;
    readonly connectionState?: AccountSnapshot["connection_state"];
    readonly rank?: number | null;
    readonly unrankedReason?: UnrankedReason;
    readonly balance?: BalanceSummary | null;
    readonly showKeyLimit?: boolean;
    readonly keySpend?: KeySpend | null;
  } = {},
): AccountSnapshot {
  const rank = options.rank === undefined ? null : options.rank;
  return {
    account_id: id,
    connection_id: `${id}-connection`,
    connection_generation: 1,
    provider_id: provider,
    nickname: options.nickname ?? id,
    identity: {
      principal_label: `${id}@example.test`,
      workspace_label: "Home",
      plan_label: null,
      source: "documented_api",
    },
    connection_ordinal: ordinal,
    monitoring_enabled: options.monitoringEnabled ?? true,
    connection_state: options.connectionState ?? "connected",
    fetch_state: "idle",
    last_attempt_at: "2026-10-01T11:59:00.000Z",
    last_success_at: "2026-10-01T11:59:00.000Z",
    next_attempt_at: null,
    windows: [...windows],
    expected_but_missing_window_ids: [],
    order:
      rank === null
        ? {
            kind: "unranked",
            value: {
              reason: options.unrankedReason ?? "incomplete",
              rule_version: 1,
            },
          }
        : {
            kind: "ranked",
            value: {
              remaining_percent: rank,
              controlling_window_id: windows[0]?.id ?? "w",
              scope_label: windows[0]?.scope.label ?? "Subscription",
              rule_version: 1,
            },
          },
    balance: options.balance ?? null,
    key_spend: options.keySpend ?? null,
    show_key_limit: options.showKeyLimit ?? false,
    group: null,
  };
}

/** Wraps accounts in a snapshot. */
export function snapshot(
  instance: string,
  revision: number,
  accounts: readonly AccountSnapshot[],
  monitoring: MonitoringState = { kind: "running" },
  persistence: PersistenceStatus = { kind: "available" },
): AppSnapshot {
  return {
    schema_version: 1,
    app_instance_id: instance,
    revision,
    generated_at: "2026-10-01T12:00:00.000Z",
    monitoring_state: monitoring,
    persistence_status: persistence,
    connections: [],
    accounts: [...accounts],
    order: [],
    groups: [],
  };
}

/** Confirmed preferences, with every value overridable. */
export function preferences(overrides: Partial<Preferences> = {}): Preferences {
  return {
    schema_version: 1,
    revision: 7,
    theme: "dark",
    indicator_style: "ring",
    overview_mode: "floating",
    always_on_top: false,
    view: "overview",
    widget_position: null,
    find_widget_shortcut: "Ctrl+Alt+Q",
    last_release_notes: null,
    account_sort: "least_remaining",
    account_order: [],
    launch_behavior: "quiet_in_tray",
    reduce_motion: false,
    notifications: {
      enabled: false,
      thresholds: { low_percent: 20, critical_percent: 10, hysteresis_percent: 3 },
      quiet_hours: { kind: "never" },
      recovery_enabled: false,
    },
    privacy: {
      alias_mode: "off",
      retain_history: false,
      export_identities: false,
      renew_claude_sign_in: false,
    },
    polling: [],
    ...overrides,
  };
}

/** A verified identity held for confirmation, not yet saved. */
export function candidate(
  provider: ProviderId,
  windows: readonly QuotaWindow[] = [],
  principal = "new@example.test",
): VerifiedCandidate {
  return {
    provider_id: provider,
    nickname: "Personal",
    identity: {
      principal_label: principal,
      workspace_label: "Home",
      plan_label: null,
      source: "documented_api",
    },
    windows: [...windows],
  };
}

/** Attempt progress holding one candidate for confirmation. */
export function awaitingConfirmation(
  attemptId: string,
  held: VerifiedCandidate,
  revision = 2,
): { attemptId: string; revision: number; progress: ConnectionProgress } {
  return {
    attemptId,
    revision,
    progress: { kind: "awaiting_confirmation", context: { candidate: held } },
  };
}

/** One period's tokens; a part left out is unknown. */
function tokens(counts: Partial<TokenCounts>): TokenCounts {
  return {
    total: null,
    input: null,
    output: null,
    cached: null,
    cache_written: null,
    ...counts,
  };
}

/** Codex's own totals for `acct-codex`: no parts, and a last day not given yet. */
export function codexTokens(): TokenReading {
  return {
    id: "acct-codex",
    name: "Personal Codex",
    source: { kind: "codex_account" },
    scope: "whole_account",
    days: "utc",
    since: "2026-07-03",
    through: "2026-09-30",
    read_at: "2026-10-01T11:40:00.000Z",
    problem: null,
    periods: [
      { kind: "day", counts: tokens({}) },
      { kind: "week", counts: tokens({ total: 9_214_300 }) },
      { kind: "month", counts: tokens({ total: 31_406_112 }) },
      { kind: "lifetime", counts: tokens({ total: 412_880_954 }) },
    ],
    models: [],
  };
}

/** OpenRouter's activity for `acct-openrouter`, whose first use was 20 days ago. */
export function openRouterTokens(): TokenReading {
  return {
    id: "acct-openrouter",
    name: "Side project",
    source: { kind: "openrouter_activity" },
    scope: "one_workspace",
    days: "utc",
    since: "2026-09-11",
    through: "2026-09-30",
    read_at: "2026-10-01T11:40:00.000Z",
    problem: null,
    periods: [
      {
        kind: "day",
        counts: tokens({ total: 48_210, input: 31_900, output: 6_310, cached: 10_000 }),
      },
      {
        kind: "week",
        counts: tokens({
          total: 402_118,
          input: 260_000,
          output: 52_118,
          cached: 90_000,
        }),
      },
      {
        kind: "month",
        counts: tokens({
          total: 1_120_450,
          input: 720_000,
          output: 150_450,
          cached: 250_000,
        }),
      },
    ],
    models: [
      {
        model: "openai/gpt-5.2",
        counts: tokens({ total: 900_450 }),
      },
      {
        model: "qwen/qwen3-coder",
        counts: tokens({ total: 220_000 }),
      },
    ],
  };
}

/** What Claude Code's logs on the computer hold, today included. */
export function claudeCodeTokens(): TokenReading {
  return {
    id: "claude_code",
    name: null,
    source: { kind: "logs", tool: "claude_code" },
    scope: "this_computer",
    days: "local",
    since: "2026-08-20",
    through: "2026-10-01",
    read_at: "2026-10-01T11:58:00.000Z",
    problem: null,
    periods: [
      {
        kind: "day",
        counts: tokens({
          total: 2_530_400,
          input: 12_300,
          output: 48_100,
          cached: 2_310_000,
          cache_written: 160_000,
        }),
      },
      {
        kind: "week",
        counts: tokens({
          total: 21_604_000,
          input: 104_000,
          output: 390_000,
          cached: 19_800_000,
          cache_written: 1_310_000,
        }),
      },
      {
        kind: "month",
        counts: tokens({
          total: 88_120_000,
          input: 420_000,
          output: 1_600_000,
          cached: 80_900_000,
          cache_written: 5_200_000,
        }),
      },
    ],
    models: [
      { model: "claude-opus-4-8", counts: tokens({ total: 71_020_000 }) },
      { model: "claude-sonnet-5", counts: tokens({ total: 15_000_000 }) },
      { model: "claude-haiku-4-5", counts: tokens({ total: 2_100_000 }) },
    ],
  };
}
