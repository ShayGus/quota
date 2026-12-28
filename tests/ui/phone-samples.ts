/**
 * The sample accounts of the approved one-page layout, as many as a test asks.
 *
 * They mix what makes rows differ: one to four limits, two accounts of one
 * provider, a group with keys, model groups, and every state that needs words.
 */
import type {
  AccountSnapshot,
  PhonePage,
  ProviderId,
} from "../../src/generated/bindings";
import { account, percent, window as quotaWindow } from "../fixtures";
import { phoneAccount, phonePage } from "./phone-host";
import {
  antigravityAccount,
  openRouterGroup,
  overviewAccounts,
  typeSafeAccount,
} from "./scenarios";

/** How many rows each sample has. The three keys of the group share one. */
export const SAMPLE_SIZES = [3, 7, 12, 20] as const;
export type SampleSize = (typeof SAMPLE_SIZES)[number];

function plan(
  provider: ProviderId,
  nickname: string,
  ordinal: number,
  shares: readonly [session: number, weekly: number],
  models: Readonly<Record<string, number>> = {},
): AccountSnapshot {
  const id = `acct-${nickname.toLowerCase().replaceAll(" ", "-")}`;
  const weekly = { boundaryAt: "2026-10-05T09:00:00.000Z" };
  return account(
    id,
    provider,
    ordinal,
    [
      quotaWindow(`${id}-5h`, "session", percent(shares[0]), { label: "5-hour" }),
      quotaWindow(`${id}-week`, "weekly", percent(shares[1]), {
        label: "Weekly",
        ...weekly,
      }),
      ...Object.entries(models).map(([model, left]) =>
        quotaWindow(`${id}-${model}`, "weekly", percent(left), {
          resource: `model ${model}`,
          label: model,
          ...weekly,
        }),
      ),
    ],
    { nickname, rank: Math.min(...shares, ...Object.values(models)) },
  );
}

/** Seven rows, one for each state; then five more, then eight. */
function samples(size: SampleSize): readonly AccountSnapshot[] {
  const states = overviewAccounts().filter(
    ({ provider_id }) => provider_id !== "openrouter",
  );
  if (size === 3) {
    return [
      ...states.filter(({ provider_id }) => ["codex", "claude"].includes(provider_id)),
      ...openRouterGroup(),
    ];
  }
  const five = [
    plan("claude", "Home Claude", 21, [64, 71], { Fable: 45, Opus: 52 }),
    antigravityAccount(),
    plan("ollama_cloud", "Lab Ollama", 22, [76, 58]),
    plan("minimax", "Coding plan", 23, [88, 67]),
    plan("open_code_go", "Go plan", 24, [91, 72]),
  ];
  const eight = [
    plan("muse_code", "Muse plan", 25, [95, 83]),
    typeSafeAccount(),
    plan("codex", "Team Codex", 26, [90, 85]),
    plan("zai", "Side Z.ai", 27, [93, 88]),
    plan("kimi", "New Kimi", 28, [97, 90]),
    plan("cursor", "Home Cursor", 29, [92, 92]),
    plan("ollama_cloud", "Desk Ollama", 30, [99, 94]),
    plan("minimax", "Desk MiniMax", 31, [100, 96]),
  ];
  return [
    ...states,
    ...openRouterGroup(),
    ...(size >= 12 ? five : []),
    ...(size === 20 ? eight : []),
  ];
}

/** The page a phone gets for a sample of this size. */
export function samplePage(
  size: SampleSize,
  overrides: Partial<PhonePage> = {},
): PhonePage {
  return phonePage({ accounts: samples(size).map(phoneAccount), ...overrides });
}
