/**
 * The main popover: several accounts, each in the state the UI really has.
 */
import {
  account,
  claudeCodeTokens,
  codexTokens,
  openRouterTokens,
  percent,
  window as quotaWindow,
} from "../fixtures";
import { expect, test } from "./harness";
import {
  antigravityAccount,
  heroAccounts,
  overviewAccounts,
  scenario,
  typeSafeAccount,
  unavailableAccount,
} from "./scenarios";

test.describe("popover", () => {
  test("lists every account with its own state", async ({ open }) => {
    const host = await open(scenario("overview"));
    const { page } = host;
    await expect(page.getByRole("heading", { name: "Quota", exact: true })).toBeVisible();
    const cards = page.getByRole("article");
    await expect(cards).toHaveCount(7);

    const card = (name: string) => page.getByLabel(new RegExp(`${name} allowance`));
    await expect(card("Work Claude")).toContainText("Current");
    await expect(card("Personal Codex")).toContainText("5h low");
    await expect(card("Studio Cursor")).toContainText("Rate limited");
    await expect(card("Side project")).toContainText("Offline");
    await expect(card("Team Z.ai")).toContainText("Check failed");
    await expect(card("Old Kimi")).toContainText("Reconnect");
    await expect(card("Parked Grok")).toContainText("Monitoring off");
    await host.screenshot("popover-seven-accounts");
    await host.screenshotFull("overview-all");
  });

  test("the attention filter keeps only accounts that need something", async ({
    open,
  }) => {
    const host = await open(scenario("overview"));
    const { page } = host;
    await page.getByRole("button", { name: /^Attention/ }).click();
    await expect(page.getByRole("article")).toHaveCount(5);
    await expect(page.getByLabel(/Work Claude allowance/)).toHaveCount(0);
    await expect(page.getByLabel(/Parked Grok allowance/)).toHaveCount(0);
    await host.screenshot("popover-attention-filter");
    await host.screenshotFull("attention-filter");
  });

  test("a card opens its detail and Back returns to the list", async ({ open }) => {
    const host = await open(scenario("overview"));
    const { page } = host;
    await page.getByRole("button", { name: /Details for Codex Personal Codex/ }).click();
    await expect(page.getByRole("article")).toHaveCount(0);
    await host.screenshot("popover-account-detail");
    await host.screenshotFull("account-detail");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("article")).toHaveCount(7);
  });

  // Asked for: token counts apart from account use, each with its scope.
  test("tokens used stand under the limits, one card a source", async ({ open }) => {
    const host = await open(
      scenario("overview", {
        accounts: heroAccounts(),
        tokenReadings: [codexTokens(), openRouterTokens(), claudeCodeTokens()],
      }),
    );
    const { page } = host;
    const tokens = page.getByRole("region", { name: "Tokens used" });
    await expect(tokens.getByRole("article")).toHaveCount(3);
    await tokens.scrollIntoViewIfNeeded();
    await host.screenshot("popover-tokens");
    await host.screenshotFull("tokens");
    await tokens.getByText("3 models in 30 days").click();
    await expect(tokens.getByText("claude-opus-4-8")).toBeVisible();
    await host.screenshotFull("tokens-models");
    await tokens.getByRole("button", { name: "Choose what is counted" }).click();
    expect((await host.callsTo("open_settings_window")).at(-1)?.args).toEqual({
      destination: "tokens",
    });
  });

  test("Cursor, which gives no counts, is only a link", async ({ open }) => {
    const host = await open(scenario("overview"));
    const tokens = host.page.getByRole("region", { name: "Tokens used" });
    await expect(tokens.getByRole("article")).toHaveCount(0);
    await tokens.getByRole("button", { name: "See Cursor's tokens" }).click();
    expect((await host.callsTo("open_provider_usage_page")).at(-1)?.args).toEqual({
      providerId: "cursor",
    });
  });

  test("refresh asks the host and says so", async ({ open }) => {
    const host = await open(scenario("overview"));
    await host.page.getByRole("button", { name: "Refresh readings" }).click();
    await expect
      .poll(async () => (await host.callsTo("refresh_accounts")).length)
      .toBe(1);
  });

  test("paused monitoring is stated and Resume asks the host", async ({ open }) => {
    const host = await open(
      scenario("overview", { snapshot: { monitoring_state: { kind: "paused" } } }),
    );
    const { page } = host;
    await expect(
      page.getByText("Monitoring is paused. Values are last known."),
    ).toBeVisible();
    await page.getByRole("button", { name: "Resume" }).click();
    await expect(page.getByText("Monitoring is paused.")).toHaveCount(0);
    expect((await host.callsTo("set_monitoring_state")).at(-1)?.args).toEqual({
      paused: false,
    });
  });

  test("a host that cannot be reached is stated, not blank", async ({ open }) => {
    const host = await open(
      scenario("overview", {
        refuse: {
          get_snapshot: {
            kind: "persistence_unavailable",
            context: { owner: "history" },
          },
        },
      }),
    );
    await expect(host.page.getByText("Quota is not reachable")).toBeVisible();
    await host.screenshot("popover-host-unreachable");
  });

  test("first launch with no account explains itself and offers Add", async ({
    open,
  }) => {
    const host = await open(scenario("overview", { accounts: [] }));
    const { page } = host;
    await expect(page.getByText("Your subscriptions,")).toBeVisible();
    await page.getByRole("button", { name: "Add your first account" }).click();
    await expect
      .poll(async () => (await host.callsTo("open_settings_window")).length)
      .toBe(1);
    expect((await host.callsTo("open_settings_window"))[0]?.args).toEqual({
      destination: "connect",
    });
    await host.screenshot("popover-first-launch");
    await host.screenshotFull("first-launch");
  });

  test("an account with an unreported reading still renders", async ({ open }) => {
    const host = await open(
      scenario("overview", { accounts: [...overviewAccounts(), unavailableAccount()] }),
    );
    await expect(host.page.getByRole("article")).toHaveCount(8);
  });

  test("a Google Antigravity card shows the limits of each group of models", async ({
    open,
  }) => {
    const host = await open(scenario("overview", { accounts: [antigravityAccount()] }));
    const card = host.page.getByLabel(/Google Antigravity Google AI Pro allowance/);
    await expect(card).toContainText("Gemini Models");
    await expect(card).toContainText("Claude and GPT models");
    await host.screenshotFull("antigravity-card");

    // One name takes two lines, and its ring stays level with the others.
    const tops = await card
      .locator(".ring")
      .evaluateAll((rings) => rings.map((ring) => ring.getBoundingClientRect().top));
    expect(tops).toHaveLength(3);
    expect(new Set(tops).size).toBe(1);
    await card.getByRole("button", { name: /1 model limit/ }).click();
    await expect(card.getByText("Claude and GPT models weekly")).toBeVisible();
    await host.screenshotFull("antigravity-card-expanded");
  });

  test("a long reset line stays inside its ring's column", async ({ open }) => {
    const windows = (["session", "daily", "weekly"] as const).map((period) =>
      quotaWindow(period, period, percent(64), { boundaryKind: "next_replenishment" }),
    );
    const host = await open(
      scenario("overview", { accounts: [account("a1", "claude", 1, windows)] }),
    );
    const card = host.page.getByRole("article");
    await expect(card.locator(".quota-button")).toHaveCount(3);
    const outside = await card.locator(".quota-button").evaluateAll((columns) =>
      columns.flatMap((column) => {
        const words = document.createRange();
        words.selectNodeContents(column.querySelector(".reset-label") ?? column);
        const [text, box] = [
          words.getBoundingClientRect(),
          column.getBoundingClientRect(),
        ];
        return text.left < box.left || text.right > box.right ? [words.toString()] : [];
      }),
    );
    expect(outside).toEqual([]);
  });

  test("a TypeSafe credit balance shows what is left and the first credit to expire", async ({
    open,
  }) => {
    const host = await open(scenario("overview", { accounts: [typeSafeAccount()] }));
    const { page } = host;
    const card = page.getByLabel(/TypeSafe TypeSafe allowance/);
    await expect(card).toContainText("$37.20");
    await expect(card).toContainText("$4.20 expires Oct 31");
    await host.screenshotFull("typesafe-card");
    await page.getByRole("button", { name: /Details for TypeSafe TypeSafe/ }).click();
    await expect(page.getByText("LEFT OF ACTIVE CREDITS")).toBeVisible();
    await expect(
      page.getByRole("list", { name: "Credits" }).getByRole("listitem"),
    ).toHaveCount(2);
    await expect(page.getByText("Spent in October 2026")).toBeVisible();
    await host.screenshotFull("typesafe-detail");
  });
});
