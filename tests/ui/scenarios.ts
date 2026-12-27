/**
 * Realistic host states for the interface tests.
 *
 * Built from the same typed helpers as the unit-test fixtures, so a change to
 * the generated contract breaks these at compile time. Every account address
 * uses the reserved `example.test` domain; no fixture carries a real credential.
 */
import type {
  AccountSnapshot,
  AppSnapshot,
  OverviewWindowState,
  PhoneAddress,
  Preferences,
  ProviderCapabilities,
  ProviderId,
  RegisteredProvider,
} from "../../src/generated/bindings";
import {
  account,
  candidate,
  keyLimit,
  percent,
  prepaidBalance,
  preferences as basePreferences,
  snapshot as baseSnapshot,
  unavailable,
  usdSpend,
  window as quotaWindow,
} from "../fixtures";
import type { ConnectionScript, FakeConfig, WindowLabel } from "./fake-backend";

export { NOW } from "../fixtures";

const INSTANCE = "ui-test-instance";

/** Five-hour and weekly windows, as the subscription providers report them. */
function sessionAndWeekly(prefix: string, session: number, weekly: number) {
  return [
    quotaWindow(`${prefix}-5h`, "session", percent(session), {
      label: "5-hour",
      boundaryAt: "2026-10-01T14:00:00.000Z",
    }),
    quotaWindow(`${prefix}-week`, "weekly", percent(weekly), {
      label: "Weekly",
      boundaryAt: "2026-10-05T09:00:00.000Z",
    }),
  ];
}

/**
 * An OpenRouter account as the host shows it: a prepaid balance of $37.20 out
 * of a $50.00 top-up, with its key's monthly spend limit, which is hidden until
 * the person chooses to show it.
 */
export function openRouterAccount(
  options: { readonly showKeyLimit?: boolean } = {},
): AccountSnapshot {
  const { window, summary } = prepaidBalance();
  return account("acct-openrouter", "openrouter", 4, [window, keyLimit()], {
    nickname: "Side project",
    rank: 74.4,
    balance: summary,
    keySpend: usdSpend(42, 905, 1280),
    showKeyLimit: options.showKeyLimit ?? false,
  });
}

/** A key's monthly spend limit with `used` of `limit` cents spent. */
function keyLimitOf(used: number, limit: number) {
  const base = keyLimit();
  return {
    ...base,
    measurement: {
      kind: "money" as const,
      value: {
        currency: "USD",
        scale: 2,
        used_minor_units: used,
        remaining_minor_units: limit - used,
        limit_minor_units: limit,
      },
    },
  };
}

/**
 * One OpenRouter account with three keys, grouped as "Work": each key reads
 * the same $37.20 balance and has its own monthly limit and spend.
 */
export function openRouterGroup(): AccountSnapshot[] {
  const keys = [
    {
      id: "acct-or-personal",
      nickname: "Personal",
      used: 840,
      limit: 2000,
      today: 120,
      month: 840,
    },
    {
      id: "acct-or-ci",
      nickname: "CI",
      used: 1720,
      limit: 2000,
      today: 310,
      month: 1720,
    },
    {
      id: "acct-or-agent",
      nickname: "Agent",
      used: 150,
      limit: 5000,
      today: 0,
      month: 150,
    },
  ];
  return keys.map((key, index) => {
    const { window, summary } = prepaidBalance();
    return {
      ...account(
        key.id,
        "openrouter",
        10 + index,
        [window, keyLimitOf(key.used, key.limit)],
        {
          nickname: key.nickname,
          rank: 74.4,
          balance: summary,
          keySpend: usdSpend(key.today, null, key.month),
        },
      ),
      group: { id: "group-work", name: "Work", spend_shown: true, key_shown: true },
    };
  });
}

/**
 * A TypeSafe console account: a credit balance made of two grants, a free one
 * that runs out first and a purchased one, all fictional.
 */
export function typeSafeAccount(): AccountSnapshot {
  const { window, summary } = prepaidBalance({
    balance: 3720,
    baseline: 5000,
    baselineKind: "credits",
    topUps: [],
    runway: { spend_per_day_minor: 310, days_left: 12 },
    credits: [
      {
        kind: "free",
        amount_minor: 1000,
        remaining_minor: 420,
        expires_at: "2026-10-31T12:00:00.000Z",
      },
      {
        kind: "purchased",
        amount_minor: 4000,
        remaining_minor: 3300,
        expires_at: "2027-09-28T12:00:00.000Z",
      },
    ],
    cycleSpend: { label: "October 2026", spent_minor: 1280 },
  });
  const balance = {
    ...window,
    id: "ts-balance",
    source: "observed_web_endpoint" as const,
  };
  return account("acct-typesafe", "typesafe", 8, [balance], {
    nickname: "TypeSafe",
    rank: 74.4,
    balance: { ...summary, loaded_minor: 5000, spent_minor: 1280 },
  });
}

/**
 * What Google Antigravity reports on a plan with both limits: a five-hour and a
 * weekly share for each group of models, under Google's own names for them.
 */
export function antigravityWindows(): AccountSnapshot["windows"] {
  return (
    [
      ["Gemini Models", 42, 98],
      ["Claude and GPT models", 100, 71],
    ] as const
  ).flatMap(([label, session, weekly]) =>
    sessionAndWeekly(label, session, weekly).map((reading) => ({
      ...reading,
      scope: { resource: `group ${label}`, label },
      source: "documented_cli_protocol" as const,
    })),
  );
}

/** One Google Antigravity account with every limit reported. */
export function antigravityAccount(): AccountSnapshot {
  return account("acct-antigravity", "antigravity", 9, antigravityWindows(), {
    nickname: "Google AI Pro",
    rank: 42,
  });
}

/** A credit balance in dollars, with no top-up to measure it from. */
function dollarBalance(id: string, provider: ProviderId, order: number, cents: number) {
  return account(
    id,
    provider,
    order,
    [
      quotaWindow(
        `${id}-balance`,
        "custom",
        {
          kind: "money",
          value: {
            currency: "USD",
            scale: 2,
            used_minor_units: null,
            remaining_minor_units: cents,
            limit_minor_units: null,
          },
        },
        { label: "Credits", role: "credit_balance", boundaryAt: null },
      ),
    ],
    { unrankedReason: "no_included_allowance" },
  );
}

/** One model's weekly limit beside a Claude plan's own. */
function modelWeekly(model: string, remaining: number) {
  return quotaWindow(`claude-${model}`, "weekly", percent(remaining), {
    resource: `model ${model}`,
    label: model,
    boundaryAt: "2026-10-05T09:00:00.000Z",
  });
}

/** Only the weekly limit, as a plan without a 5-hour one reports it. */
const onlyWeekly = (prefix: string, remaining: number) =>
  sessionAndWeekly(prefix, 100, remaining).slice(1);

/** A Codex plan's weekly limit and its credits, which come with long decimals. */
function codexWithCredits(): AccountSnapshot {
  return account(
    "acct-codex-credits",
    "codex",
    6,
    [
      ...onlyWeekly("xc", 88),
      quotaWindow(
        "xc-credits",
        "custom",
        {
          kind: "quantity",
          value: {
            unit: { kind: "credits" },
            precision: 9,
            used: null,
            remaining: 48317.52846,
            limit: null,
          },
        },
        { label: "Credits", role: "credit_balance", boundaryAt: null },
      ),
    ],
    { rank: 88 },
  );
}

/**
 * Six accounts with one, two and four limits, credits beside dollars: the mix
 * whose names the list used to cut.
 */
export function widgetMix(): AccountSnapshot[] {
  return [
    dollarBalance("acct-or-dollars", "openrouter", 1, 1240),
    dollarBalance("acct-ts-dollars", "typesafe", 2, 615),
    account("acct-ollama", "ollama_cloud", 3, sessionAndWeekly("o", 76, 58), {
      rank: 58,
    }),
    antigravityAccount(),
    account(
      "acct-claude-fable",
      "claude",
      5,
      [...onlyWeekly("cf", 71), modelWeekly("Fable", 45)],
      { rank: 45 },
    ),
    codexWithCredits(),
  ];
}

/**
 * One to five limits an account, two accounts of one provider with a long
 * nickname, and one each that is low, offline or must be reconnected.
 */
export function widgetEveryLimit(): AccountSnapshot[] {
  const spend = quotaWindow(
    "cl-extra",
    "monthly",
    {
      kind: "money",
      value: {
        currency: "USD",
        scale: 2,
        used_minor_units: 500,
        remaining_minor_units: 1500,
        limit_minor_units: 2000,
      },
    },
    { label: "Extra usage", role: "extra_spend_cap" },
  );
  const [, , , offline, , reconnect] = overviewAccounts();
  return [
    account(
      "acct-claude-five",
      "claude",
      1,
      [
        ...sessionAndWeekly("c5", 64, 71),
        modelWeekly("Fable", 45),
        modelWeekly("Opus", 52),
        spend,
      ],
      { nickname: "Work", rank: 45 },
    ),
    account(
      "acct-claude-three",
      "claude",
      2,
      [...sessionAndWeekly("c3", 80, 66), modelWeekly("Fable", 12)],
      { nickname: "A long nickname typed without thinking of the room", rank: 12 },
    ),
    antigravityAccount(),
    codexWithCredits(),
    account("acct-grok-weekly", "grok", 7, onlyWeekly("g", 83), { rank: 83 }),
    ...[offline, reconnect].filter((entry) => entry !== undefined),
  ];
}

/**
 * The README's overview: a Codex account running low, a Claude account with
 * room left, and an OpenRouter prepaid balance.
 */
export function heroAccounts(): AccountSnapshot[] {
  const [claude, codex] = overviewAccounts();
  return [claude, codex, openRouterAccount()].filter(
    (entry): entry is AccountSnapshot => entry !== undefined,
  );
}

/** The seven accounts the overview scenario shows, one per interesting state. */
export function overviewAccounts(): AccountSnapshot[] {
  const healthy = account("acct-claude", "claude", 1, sessionAndWeekly("c", 82, 61), {
    nickname: "Work Claude",
    rank: 61,
  });
  const low = account("acct-codex", "codex", 2, sessionAndWeekly("x", 8, 35), {
    nickname: "Personal Codex",
    rank: 8,
  });
  const limited = {
    ...account("acct-cursor", "cursor", 3, sessionAndWeekly("u", 40, 40), {
      nickname: "Studio Cursor",
      rank: 40,
    }),
    fetch_state: "backoff" as const,
    next_attempt_at: "2026-10-01T12:05:00.000Z",
  };
  const offline = { ...openRouterAccount(), fetch_state: "offline" as const };
  const failed = {
    ...account("acct-zai", "zai", 5, sessionAndWeekly("z", 55, 55), {
      nickname: "Team Z.ai",
      rank: 55,
    }),
    fetch_state: "error" as const,
  };
  const reconnect = account("acct-kimi", "kimi", 6, [], {
    nickname: "Old Kimi",
    connectionState: "reauthentication_required",
    unrankedReason: "reconnect_required",
  });
  const disabled = account("acct-grok", "grok", 7, sessionAndWeekly("g", 90, 90), {
    nickname: "Parked Grok",
    monitoringEnabled: false,
    unrankedReason: "disabled",
  });
  return [healthy, low, limited, offline, failed, reconnect, disabled];
}

/** An account whose reading the provider could not give. */
export function unavailableAccount(): AccountSnapshot {
  return account(
    "acct-minimax",
    "minimax",
    8,
    [quotaWindow("m-week", "weekly", unavailable(), { label: "Weekly" })],
    { nickname: "Unreported" },
  );
}

/** The confirmed preferences a first run starts from, with the popover docked. */
export function defaultPreferences(overrides: Partial<Preferences> = {}): Preferences {
  return basePreferences({ overview_mode: "tray", theme: "dark", ...overrides });
}

const CONFIRMED_WINDOW: OverviewWindowState = {
  kind: "confirmed",
  value: { mode: "tray", always_on_top: false, visible: true, geometry_revision: 1 },
};

function capabilities(provider_id: ProviderId): ProviderCapabilities {
  return {
    provider_id,
    cardinality: "independent",
    supports_app_owned_authorization: true,
    supports_external_profile: true,
    reports_monthly_window: true,
    minimum_interval_seconds: 300,
  };
}

/** Every provider the wizard offers, compiled in. */
export function providers(): RegisteredProvider[] {
  return (
    [
      "codex",
      "claude",
      "open_code_go",
      "cursor",
      "antigravity",
      "openrouter",
      "zai",
      "minimax",
      "kimi",
      "grok",
      "muse_code",
      "ollama_cloud",
      "typesafe",
    ] as const
  ).map((id) => ({
    provider_id: id,
    capabilities: capabilities(id),
    compiled_in_this_build: true,
  }));
}

/** A scripted successful sign-in: verified identity, held for confirmation. */
export function verifiedConnection(): ConnectionScript {
  return {
    progress: [
      { kind: "started" },
      {
        kind: "awaiting_confirmation",
        context: {
          candidate: candidate(
            "codex",
            sessionAndWeekly("n", 90, 75),
            "new.person@example.test",
          ),
        },
      },
    ],
  };
}

/** A computer on a home network and on Tailscale. */
export const PHONE_ADDRESSES = [
  { kind: "local_network", connection: "Wi-Fi", url: "http://192.168.1.20:47823/" },
  {
    kind: "tailscale_name",
    connection: null,
    url: "http://my-computer.example.ts.net:47823/",
  },
  { kind: "tailscale_address", connection: null, url: "http://100.101.102.103:47823/" },
] as const satisfies readonly PhoneAddress[];

/** Builds a complete host configuration for one window. */
export function scenario(
  window: WindowLabel,
  options: {
    readonly accounts?: readonly AccountSnapshot[];
    readonly preferences?: Preferences;
    readonly snapshot?: Partial<AppSnapshot>;
    readonly connection?: ConnectionScript | null;
    readonly update?: FakeConfig["update"];
    readonly launchAtLogin?: boolean;
    readonly refuse?: FakeConfig["refuse"];
    readonly phonePage?: FakeConfig["phonePage"];
    readonly phoneAddresses?: FakeConfig["phoneAddresses"];
    readonly phoneSilentAt?: FakeConfig["phoneSilentAt"];
    readonly phoneDownAfterSave?: FakeConfig["phoneDownAfterSave"];
    readonly hold?: FakeConfig["hold"];
    readonly tokenReadings?: FakeConfig["tokenReadings"];
    readonly tokenSettings?: FakeConfig["tokenSettings"];
  } = {},
): FakeConfig {
  const accounts = options.accounts ?? overviewAccounts();
  return {
    window,
    snapshot: { ...baseSnapshot(INSTANCE, 1, accounts), ...options.snapshot },
    preferences: options.preferences ?? defaultPreferences(),
    overviewWindow: CONFIRMED_WINDOW,
    providers: providers(),
    launchAtLogin: options.launchAtLogin ?? false,
    connection: options.connection ?? null,
    update: options.update ?? null,
    refuse: options.refuse ?? {},
    ...(options.phonePage === undefined ? {} : { phonePage: options.phonePage }),
    phoneAddresses: options.phoneAddresses ?? [PHONE_ADDRESSES],
    phoneSilentAt: options.phoneSilentAt ?? [],
    ...(options.phoneDownAfterSave === undefined
      ? {}
      : { phoneDownAfterSave: options.phoneDownAfterSave }),
    hold: options.hold ?? [],
    ...(options.tokenReadings === undefined
      ? {}
      : { tokenReadings: options.tokenReadings }),
    ...(options.tokenSettings === undefined
      ? {}
      : { tokenSettings: options.tokenSettings }),
  };
}
