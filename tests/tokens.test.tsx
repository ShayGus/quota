/**
 * Tokens used: what each card says, and what it must never say.
 *
 * Asked for: every count carries its scope, period and source; two scopes are
 * never added; a missing count is unknown, never zero; and OpenRouter's counts
 * say where they end.
 */
import { render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { TokensUsed } from "../src/features/tokens/TokensUsed";
import type { TokenReading } from "../src/generated/bindings";
import { claudeCodeTokens, codexTokens, NOW, openRouterTokens } from "./fixtures";

function show(...readings: TokenReading[]): void {
  render(
    <TokensUsed
      sources={readings.map((reading) => ({ reading, label: reading.name }))}
      computer="This computer"
      now={NOW}
      cursorPage={null}
    />,
  );
}

/** One card's table, a row at a time. */
function rows(name: string): readonly (readonly (string | null)[])[] {
  const card = screen.getByRole("article", { name });
  return within(card)
    .getAllByRole("row")
    .map((row) => [...row.children].map((cell) => cell.textContent));
}

describe("tokens used", () => {
  it("shows a count nobody gave as unknown, and no part Codex leaves out", () => {
    show(codexTokens());
    expect(rows("Codex Personal Codex tokens")).toEqual([
      ["", "Last day", "7 days", "30 days", "All time"],
      ["Total", "Unknown", "9.2M", "31.4M", "412.9M"],
    ]);
  });

  it("keeps input, output and cached tokens apart", () => {
    show(claudeCodeTokens());
    expect(rows("Claude Code tokens")).toEqual([
      ["", "Today", "7 days", "30 days"],
      ["Total", "2.5M", "21.6M", "88.1M"],
      ["Input", "12.3K", "104K", "420K"],
      ["Output", "48.1K", "390K", "1.6M"],
      ["Cached", "2.3M", "19.8M", "80.9M"],
      ["Cache writes", "160K", "1.3M", "5.2M"],
    ]);
  });

  it("says what each source covers and who counted, and adds nothing up", () => {
    show(codexTokens(), openRouterTokens(), claudeCodeTokens());
    const cards = screen.getAllByRole("article");
    expect(cards.map((card) => card.querySelector(".token-scope")?.textContent)).toEqual([
      "Whole accountFrom OpenAI",
      "One workspaceFrom OpenRouter",
      "This computerFrom its logs",
    ]);
    expect(screen.getAllByRole("table")).toHaveLength(3);
  });

  it("says the last completed UTC day OpenRouter counted, and the first", () => {
    show(openRouterTokens());
    expect(screen.getByText("Completed UTC days Sep 11 to Sep 30")).toBeTruthy();
  });

  it("says why counts are old, and how old", () => {
    show({ ...openRouterTokens(), problem: "refused" });
    expect(
      screen.getByText("OpenRouter refused the key. Counts are from 20m ago."),
    ).toBeTruthy();
  });
});
