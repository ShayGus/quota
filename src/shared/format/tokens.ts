/**
 * Token counts as a person reads them.
 *
 * A count nobody reported is "Unknown". It is never zero, and never worked out
 * from another count.
 */
import type {
  ProviderId,
  TokenCounts,
  TokenLogSource,
  TokenPeriodKind,
  TokenReading,
  TokenScope,
  TokenSource,
} from "../../generated/bindings";
import { formatAge, instantOf } from "./duration";

const COMPACT = new Intl.NumberFormat("en", {
  notation: "compact",
  maximumFractionDigits: 1,
});
const EXACT = new Intl.NumberFormat("en");
const DAY = new Intl.DateTimeFormat("en", {
  day: "numeric",
  month: "short",
  timeZone: "UTC",
});
const DAY_MS = 86_400_000;

/** `1.2M`, or `Unknown`. */
export function formatTokens(count: number | null): string {
  return count === null ? "Unknown" : COMPACT.format(count);
}

/** `1,234,567`, for the count behind a rounded one. */
export function exactTokens(count: number | null): string | undefined {
  return count === null ? undefined : `${EXACT.format(count)} tokens`;
}

/** Each part a count may have, in reading order. */
export const TOKEN_PARTS: readonly (readonly [keyof TokenCounts, string])[] = [
  ["total", "Total"],
  ["input", "Input"],
  ["output", "Output"],
  ["cached", "Cached"],
  ["cache_written", "Cache writes"],
];

const TOOLS: Record<TokenLogSource, readonly [name: string, mark: ProviderId]> = {
  claude_code: ["Claude Code", "claude"],
  opencode: ["OpenCode", "open_code_go"],
  kimi: ["Kimi", "kimi"],
  grok: ["Grok", "grok"],
};

/** Every tool whose logs can be counted. */
export const TOKEN_TOOLS = Object.keys(TOOLS) as readonly TokenLogSource[];

/** A tool's name. */
export function toolName(tool: TokenLogSource): string {
  return TOOLS[tool][0];
}

/** The provider whose mark stands for a tool. */
export function toolMark(tool: TokenLogSource): ProviderId {
  return TOOLS[tool][1];
}

/** What a source is called, whose mark it has, and who counted. */
export function describeSource(source: TokenSource): {
  readonly name: string;
  readonly mark: ProviderId;
  readonly from: string;
} {
  switch (source.kind) {
    case "codex_account":
      return { name: "Codex", mark: "codex", from: "From OpenAI" };
    case "openrouter_activity":
      return { name: "OpenRouter", mark: "openrouter", from: "From OpenRouter" };
    case "logs":
      return {
        name: toolName(source.tool),
        mark: toolMark(source.tool),
        from: "From its logs",
      };
  }
}

/** What a count covers. `computer` is the computer, as this page names it. */
export function scopeLabel(scope: TokenScope, computer: string): string {
  switch (scope) {
    case "whole_account":
      return "Whole account";
    case "one_workspace":
      return "One workspace";
    case "this_computer":
      return computer;
  }
}

/** Midnight UTC of a calendar day the host sent. */
function dayStart(day: string): number {
  return Date.parse(`${day}T00:00:00Z`);
}

function dayLabel(day: string): string {
  return DAY.format(dayStart(day));
}

/** Whether a computer's own day is the one now on this clock. */
function endsToday(reading: TokenReading, now: number): boolean {
  const today = new Date(now);
  return (
    reading.days === "local" &&
    dayStart(reading.through) ===
      Date.UTC(today.getFullYear(), today.getMonth(), today.getDate())
  );
}

/** A period's column title. */
export function periodLabel(
  kind: TokenPeriodKind,
  reading: TokenReading,
  now: number,
): string {
  switch (kind) {
    case "day":
      return endsToday(reading, now) ? "Today" : "Last day";
    case "week":
      return "7 days";
    case "month":
      return "30 days";
    case "lifetime":
      return "All time";
  }
}

/** Which days the counts hold, or `null` when the columns already say so. */
export function daysLine(reading: TokenReading, now: number): string | null {
  const since =
    reading.since !== null &&
    dayStart(reading.since) > dayStart(reading.through) - 29 * DAY_MS
      ? dayLabel(reading.since)
      : null;
  if (endsToday(reading, now)) {
    return since === null ? null : `Counted since ${since}`;
  }
  const days =
    reading.source.kind === "openrouter_activity"
      ? "Completed UTC days"
      : reading.days === "utc"
        ? "UTC days"
        : "Days";
  const from = since === null || since === dayLabel(reading.through) ? "" : ` ${since}`;
  return `${days}${from} to ${dayLabel(reading.through)}`;
}

/** Why the counts are not what they should be, or `null`. */
export function problemLine(reading: TokenReading, now: number): string | null {
  const read = instantOf(reading.read_at);
  const age = read === null ? "" : ` Counts are from ${formatAge(read, now)}.`;
  switch (reading.problem) {
    case null:
      return null;
    case "refused":
      return reading.source.kind === "openrouter_activity"
        ? `OpenRouter refused the key.${age}`
        : `OpenAI refused the sign-in.${age}`;
    case "unavailable":
      return `The last check got no answer.${age}`;
    case "partial":
      return "Some log folders could not be read, so tokens may be missing.";
  }
}
