/**
 * The page's rows: one for each account, or each group of keys.
 *
 * A row shows every limit in short form, at most two a line, and a tap opens
 * the rest. The numbers come from the overview's own helpers, so the phone and
 * the computer never read one account differently.
 */
import type { AccountSnapshot, ProviderId, QuotaWindow } from "../generated/bindings";
import { groupStatus, keyReading, type GroupKey } from "../features/overview/GroupCard";
import type { OverviewItem } from "../features/overview/items";
import {
  ACCOUNT_RESOURCE,
  boundarySentence,
  cardWindows,
  readingText,
  viewFraction,
  viewKnown,
  viewSeverity,
  viewValue,
  windowLabel,
  windowView,
  type WindowView,
} from "../features/overview/reading";
import { statusOf, type StatusStatement } from "../features/overview/status";
import {
  formatRemaining,
  moneyLeft,
  remainingPercent,
  type Severity,
} from "../shared/format/allowance";
import { isPrepaidBalance } from "../shared/format/balance";
import { boundaryCountdown } from "../shared/format/duration";
import { accountView, groupReader, keyLimitOf } from "../shared/format/group";
import { providerLabel } from "../shared/format/provider";

/** A time or a word as it is written, and in the few letters of a tight row. */
export interface ShortText {
  readonly full: string;
  readonly brief: string;
}

/** One limit in a row. */
export interface RowLimit {
  readonly id: string;
  /** `5h`, `Week`, `Left`, or a model's or a key's own name. */
  readonly tag: string;
  /** What is left: `82%`, `$37`, `—`. */
  readonly value: string;
  /** The share its ring or bar draws, or `null` for none. */
  readonly fraction: number | null;
  readonly severity: Severity;
  /** When it resets, or a word on why that is not known. */
  readonly time: ShortText | null;
  /** Whether `time` is when it resets, which its icon then says. */
  readonly resets: boolean;
  /** The sentence an assistive technology reads. */
  readonly words: string;
}

/** Limits that share a heading, or that need none. */
export interface RowBlock {
  readonly heading: string | null;
  readonly limits: readonly RowLimit[];
}

/** One account or group as a row. */
export interface PhoneRow {
  readonly id: string;
  readonly item: OverviewItem;
  readonly providerId: ProviderId;
  /** The provider, in the word that fits a narrow column. */
  readonly name: string;
  /** Whose it is, when the provider alone does not say. */
  readonly nickname: string | null;
  /** What is wrong, or `null` while nothing is. */
  readonly status: StatusStatement | null;
  /** Empty when the status stands in place of the readings. */
  readonly blocks: readonly RowBlock[];
  /** The lowest share left among its limits, as a number and as written. */
  readonly lowest: { readonly percent: number; readonly text: string } | null;
  readonly words: string;
}

/** The names too long for a row's column. The details give the full one. */
const SHORT_NAMES: Partial<Record<ProviderId, string>> = {
  antigravity: "Antigravity",
  muse_code: "Muse",
  ollama_cloud: "Ollama",
  open_code_go: "OpenCode",
};

/** The longest name that fits beside a value; a longer one is a heading. */
const LONGEST_TAG = 8;

/** The statuses that say nothing is wrong. A low limit's own number says so. */
const NOTHING_WRONG: ReadonlySet<string> = new Set([
  "Current",
  "Unlimited",
  "Native units only",
  "No included allowance",
]);

/** The statuses that leave no reading to show. */
const NO_READING: ReadonlySet<string> = new Set([
  "Reconnect",
  "Disconnected",
  "Monitoring off",
]);

/** The keys of a group, under the names this page has for them. */
export function groupKeys(
  item: Extract<OverviewItem, { kind: "group" }>,
): readonly GroupKey[] {
  return item.members.map(({ account }) => ({ account, label: account.nickname }));
}

export function phoneRows(
  items: readonly OverviewItem[],
  now: number,
): readonly PhoneRow[] {
  const providers = items.map(providerOf);
  return (
    items
      .map((item) => {
        const providerId = providerOf(item);
        const twin = providers.filter((other) => other === providerId).length > 1;
        return rowOf(item, providerId, twin, now);
      })
      // With no limit and nothing wrong, a row would have nothing to say.
      .filter(({ blocks, status }) => blocks.length > 0 || status !== null)
  );
}

/** Whether a limit has a reading, even one that is last known or being verified. */
export function isReported(
  account: AccountSnapshot,
  window: QuotaWindow,
  now: number,
): boolean {
  return windowView(account, window, now) !== "unavailable";
}

/** Whether a key has something to show: a reading, a problem, or no limit at all. */
export function isKeyReported({ account }: GroupKey, now: number): boolean {
  const limit = keyLimitOf(account);
  const { problem, windowId } = keyReading(account, now);
  return (
    problem || windowId === null || limit === null || isReported(account, limit, now)
  );
}

function providerOf(item: OverviewItem): ProviderId {
  return item.kind === "group" ? item.group.provider_id : item.entry.account.provider_id;
}

function rowOf(
  item: OverviewItem,
  providerId: ProviderId,
  twin: boolean,
  now: number,
): PhoneRow {
  const keys = item.kind === "group" ? groupKeys(item) : [];
  const total = item.kind === "group" ? totalOf(keys) : item.entry.account;
  const said =
    total === undefined
      ? null
      : item.kind === "group"
        ? groupStatus(total, keys, now)
        : statusOf(total, now);
  const status = said === null || isFine(said) ? null : said;
  const readings =
    total === undefined || (status !== null && NO_READING.has(status.text))
      ? []
      : accountReadings(total, now);
  const shown = [
    ...readings,
    ...keys
      .filter((key) => key.account.group?.key_shown !== false && isKeyReported(key, now))
      .map((key) => keyLimit(key, now)),
  ];
  const own = item.kind === "group" ? item.group.name : item.entry.account.nickname;
  const count = item.kind === "group" ? item.group.account_ids.length : 0;
  const nickname =
    item.kind === "group"
      ? `${own}, ${String(count)} ${count === 1 ? "key" : "keys"}`
      : twin
        ? own
        : null;
  const lowest = shown.reduce<Reading | null>(
    (least, reading) =>
      reading.percent !== null && reading.percent < (least?.percent ?? Infinity)
        ? reading
        : least,
    null,
  );
  return {
    id: item.kind === "group" ? item.group.id : item.entry.account.account_id,
    item,
    providerId,
    name: SHORT_NAMES[providerId] ?? providerLabel(providerId),
    nickname,
    status,
    blocks: blocksOf(shown),
    lowest:
      lowest?.percent == null
        ? null
        : { percent: lowest.percent, text: lowest.percentText },
    words: [
      `${providerLabel(providerId)} ${own}`,
      ...(status === null ? [] : [status.text]),
      ...shown.map(({ limit }) => limit.words),
    ].join(". "),
  };
}

/** A group's account as a whole, from the key that read it last. */
export function totalOf(keys: readonly GroupKey[]): AccountSnapshot | undefined {
  const reader = groupReader(keys.map(({ account }) => account));
  return reader === undefined ? undefined : accountView(reader);
}

function isFine({ text }: StatusStatement): boolean {
  return NOTHING_WRONG.has(text) || / (low|exhausted)$/.test(text);
}

/** A limit with what places it in its row. */
interface Reading {
  readonly limit: RowLimit;
  /** The heading it goes under, unless its name fits beside its value. */
  readonly group: string | null;
  readonly percent: number | null;
  readonly percentText: string;
}

/** Every limit of an account that has a reading: its own, then each model's, then the others. */
function accountReadings(account: AccountSnapshot, now: number): readonly Reading[] {
  const { main, extra } = cardWindows(account);
  const all = [...main, ...extra].filter((window) => isReported(account, window, now));
  const models = all.filter(isModelLimit);
  const names = [...new Set(models.map(({ scope }) => scope.label))];
  const ordered = [
    ...all.filter((window) => !models.includes(window)),
    ...names.flatMap((name) => models.filter(({ scope }) => scope.label === name)),
  ];
  return ordered.map((window) => {
    const model = models.includes(window) ? window.scope.label : null;
    const alone = models.filter(({ scope }) => scope.label === model).length === 1;
    const word = model?.split(" ")[0] ?? "";
    const fits = alone && word !== "" && word.length <= LONGEST_TAG;
    const tag = model === null ? ownTag(window) : fits ? word : periodTag(window);
    return limitOf(account, window, tag, model === null || fits ? null : model, now);
  });
}

function isModelLimit(window: QuotaWindow): boolean {
  return (
    window.metric_role === "included_allowance" &&
    window.scope.resource !== ACCOUNT_RESOURCE &&
    window.scope.label !== ""
  );
}

function periodTag(window: QuotaWindow): string {
  switch (window.category) {
    case "session":
      return "5h";
    case "daily":
      return "Day";
    case "weekly":
      return "Week";
    case "monthly":
      return "Month";
    case "custom":
      return "Limit";
  }
}

/** The tag of a limit that is the account's own. */
function ownTag(window: QuotaWindow): string {
  switch (window.metric_role) {
    case "prepaid_balance":
      return "Left";
    case "credit_balance":
      return "Credits";
    case "extra_spend_cap":
      return "Extra";
    case "included_allowance":
      return periodTag(window);
  }
}

function limitOf(
  account: AccountSnapshot,
  window: QuotaWindow,
  tag: string,
  group: string | null,
  now: number,
): Reading {
  const view = windowView(account, window, now);
  const known = viewKnown(view);
  const time = timeOf(account, window, view, now);
  const sentence = boundarySentence(view, window, now, account.balance);
  return {
    limit: {
      id: window.id,
      tag,
      value: known ? shortValue(window) : "—",
      fraction: viewFraction(view, window),
      severity: viewSeverity(view, window),
      time,
      resets: view === "current" && window.boundary !== null,
      words: `${windowLabel(window)}: ${readingText(view, window)}, ${sentence}`,
    },
    group,
    percent: known ? remainingPercent(window.measurement) : null,
    percentText: percentText(window),
  };
}

/** A share as it is written, without the money it stands for. */
function percentText(window: QuotaWindow): string {
  return formatRemaining(window.measurement).split(" · ")[0] ?? "—";
}

/**
 * A value in a row. Money from ten up and credits are whole, rounded down so
 * they never read as more than there is; the details give the exact amount.
 */
function shortValue(window: QuotaWindow): string {
  const { measurement } = window;
  const percent = remainingPercent(measurement);
  const money =
    isPrepaidBalance(window) || percent === null ? moneyLeft(measurement) : null;
  if (money !== null) {
    return /\d{2}\.\d/.test(money) ? money.replace(/\.\d+/, "") : money;
  }
  if (measurement.kind === "quantity" && percent === null) {
    const [amount = "—"] = viewValue("current", window).split(" ");
    return /^[1-9]/.test(amount) ? amount.replace(/\.\d+$/, "") : amount;
  }
  return percentText(window);
}

/** When a limit resets, how long a balance lasts, or why neither is known. */
function timeOf(
  account: AccountSnapshot,
  window: QuotaWindow,
  view: WindowView,
  now: number,
): ShortText | null {
  switch (view) {
    case "stale":
      return { full: "last known", brief: "old" };
    case "pending":
      return { full: "verifying", brief: "due" };
    case "unavailable":
      return { full: "no reading", brief: "" };
    case "current":
      break;
  }
  if (isPrepaidBalance(window)) {
    const days = account.balance?.runway?.days_left;
    if (days === undefined) return null;
    return days === 0
      ? { full: "under a day", brief: "<1d" }
      : {
          full: `${String(days)} ${days === 1 ? "day" : "days"}`,
          brief: `${String(days)}d`,
        };
  }
  if (window.boundary === null) return null;
  const full = boundaryCountdown(window.boundary, now);
  // `3d 21h` is `3d`; words, such as `under 1m`, stay whole.
  return { full, brief: /^\d+[dh] /.test(full) ? (full.split(" ")[0] ?? full) : full };
}

/** One key of a group: its own spend limit, or why it has none to show. */
function keyLimit(key: GroupKey, now: number): Reading {
  const { account, label } = key;
  const reading = keyReading(account, now);
  const word = reading.problem ? reading.line : reading.caption;
  const long = label.length > LONGEST_TAG;
  const limit = keyLimitOf(account);
  return {
    limit: {
      id: account.account_id,
      tag: long ? "Key" : label,
      value: reading.value,
      fraction: reading.fraction,
      severity: reading.severity,
      time: word === "" ? null : { full: word.toLowerCase(), brief: word.toLowerCase() },
      resets: false,
      words: `Key ${label}: ${reading.words}`,
    },
    group: long ? label : null,
    percent:
      limit === null || reading.fraction === null
        ? null
        : remainingPercent(limit.measurement),
    percentText: reading.value,
  };
}

/** Neighbours under one heading, or under none, share their lines. */
function blocksOf(readings: readonly Reading[]): readonly RowBlock[] {
  const blocks: { heading: string | null; limits: RowLimit[] }[] = [];
  for (const { limit, group } of readings) {
    const last = blocks.at(-1);
    if (last?.heading === group) {
      last.limits.push(limit);
    } else {
      blocks.push({ heading: group, limits: [limit] });
    }
  }
  return blocks;
}

/** The lowest share left among these rows. */
export function lowestOf(rows: readonly PhoneRow[]): PhoneRow["lowest"] {
  return rows.reduce<PhoneRow["lowest"]>(
    (least, { lowest }) =>
      lowest !== null && lowest.percent < (least?.percent ?? Infinity) ? lowest : least,
    null,
  );
}
