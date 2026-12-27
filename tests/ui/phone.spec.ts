/**
 * The phone page: a read-only copy of the overview for a paired phone's
 * browser, asked for as a page that is off by default, is locked by a one-time
 * code, and keeps the last reading with its age while the computer is away.
 */
import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import process from "node:process";

import { expect, test as base, type Page } from "@playwright/test";

import type { PhoneAccount } from "../../src/generated/bindings";
import { NOW } from "./scenarios";
import { CODE, phonePage, startPhoneHost, type PhoneHost } from "./phone-host";

const test = base.extend<{ host: PhoneHost }>({
  // Playwright reads which fixtures a fixture needs from this pattern.
  // eslint-disable-next-line no-empty-pattern
  host: async ({}, provide) => {
    const host = await startPhoneHost();
    await provide(host);
    await host.close();
  },
});

/** The narrowest phone sold today, and an ordinary one. */
const WIDTHS = [360, 393] as const;
const HEIGHT = 780;

test.use({ viewport: { width: 393, height: HEIGHT } });

async function screenshot(page: Page, name: string): Promise<void> {
  const path = join(process.cwd(), "test-results", "screenshots", `${name}.png`);
  mkdirSync(dirname(path), { recursive: true });
  await page.screenshot({ path, fullPage: true });
}

/** Opens a paired phone's page and waits until its worker keeps the reading. */
async function openKept(page: Page, host: PhoneHost): Promise<void> {
  host.paired = true;
  await page.goto(host.address);
  await expect(page.getByRole("article").first()).toBeVisible();
  await expect.poll(() => page.evaluate(() => caches.has("quota-page"))).toBe(true);
}

/** The account with one more limit than its card has rings for. */
function withExtraLimit(account: PhoneAccount): PhoneAccount {
  return {
    ...account,
    windows: account.windows.flatMap((window, index) =>
      index === 0
        ? [window, { ...window, id: `${window.id}-extra`, category: "custom" as const }]
        : [window],
    ),
  };
}

test.describe("the phone page", () => {
  test("the user guide's picture", async ({ page, host }) => {
    await page.emulateMedia({ colorScheme: "dark" });
    await page.clock.setFixedTime(NOW);
    host.paired = true;
    const accounts = host.page.accounts.filter(({ provider_id }) =>
      ["codex", "claude", "openrouter"].includes(provider_id),
    );
    host.page = {
      ...host.page,
      accounts,
      tokens: host.page.tokens.filter(({ source }) => source.kind !== "logs"),
    };
    await page.goto(host.address);
    await expect(page.getByRole("article")).toHaveCount(5);
    await screenshot(page, "docs/phone-page");
  });

  test("a wrong code is said, and the right one opens the page", async ({
    page,
    host,
  }) => {
    await page.goto(host.address);
    await expect(page.getByRole("heading", { name: "Pair this phone" })).toBeVisible();
    await expect(page.getByRole("article")).toHaveCount(0);
    await screenshot(page, "phone-pair");

    const pair = page.getByRole("button", { name: "Pair" });
    await page.getByLabel("Code").fill("1111 1111");
    await pair.click();
    await expect(page.getByRole("alert")).toContainText("That code did not work");
    await screenshot(page, "phone-pair-wrong");

    // Typed as the computer shows it, with the space between its halves.
    await page.getByLabel("Code").fill(`${CODE.slice(0, 4)} ${CODE.slice(4)}`);
    await pair.click();
    await expect(page.getByRole("heading", { name: "Account use" })).toBeVisible();
    await expect(
      page.getByRole("region", { name: "Account use" }).getByRole("article"),
    ).toHaveCount(host.page.accounts.length - 2);
  });

  for (const width of WIDTHS) {
    for (const style of ["ring", "bar"] as const) {
      for (const colorScheme of ["light", "dark"] as const) {
        test(`fits ${String(width)} px: ${style}s, ${colorScheme}`, async ({
          page,
          host,
        }) => {
          await page.emulateMedia({ colorScheme });
          await page.setViewportSize({ width, height: HEIGHT });
          await page.clock.setFixedTime(NOW);
          host.paired = true;
          host.page = phonePage({ indicator_style: style });
          await page.goto(host.address);
          await expect(page.getByRole("article").first()).toBeVisible();
          const past = await page.evaluate(() =>
            [...document.querySelectorAll("main *")]
              .filter(
                (part) => part.getBoundingClientRect().right > window.innerWidth + 1,
              )
              .map((part) => part.outerHTML.slice(0, 120)),
          );
          expect(past).toEqual([]);
          // A count wider than its column would run into the next one.
          const tables = page
            .getByRole("region", { name: "Tokens used" })
            .locator("table");
          expect(await tables.count()).toBe(3);
          for (const table of await tables.all()) {
            const [needed, given] = await table.evaluate((element) => [
              element.scrollWidth,
              (element.parentElement?.clientWidth ?? 0) - 24,
            ]);
            expect(needed).toBeLessThanOrEqual(given);
          }
          await screenshot(page, `phone-${String(width)}-${style}-${colorScheme}`);
        });
      }
    }
  }

  // Asked for: the page with account use, then token counts.
  test("tokens used come after account use, each with what it covers", async ({
    page,
    host,
  }) => {
    host.paired = true;
    await page.clock.setFixedTime(NOW);
    await page.goto(host.address);
    await expect(page.getByRole("heading", { level: 2 })).toHaveText([
      "Account use",
      "Tokens used",
    ]);
    await expect(
      page.getByRole("article", { name: "Codex Personal Codex tokens" }),
    ).toContainText("Whole account");
    await expect(page.getByRole("article", { name: "Claude Code tokens" })).toContainText(
      "Your computer",
    );
    await expect(page.getByRole("link", { name: "See Cursor's tokens" })).toHaveAttribute(
      "href",
      "https://cursor.example/usage",
    );
  });

  test("links each account to its usage page and offers no change", async ({
    page,
    host,
  }) => {
    host.paired = true;
    // One more limit than fits gives the one control a phone's card may have.
    host.page = phonePage({ accounts: host.page.accounts.map(withExtraLimit) });
    await page.goto(host.address);
    const claude = page.getByRole("article", { name: "Claude Work Claude" });
    await expect(claude.getByRole("link", { name: /Usage page/ })).toHaveAttribute(
      "href",
      "https://claude.example/usage",
    );
    // What needs doing is said, and done on the computer.
    await expect(page.getByRole("article", { name: "Kimi Old Kimi" })).toContainText(
      "Reconnect",
    );
    const opens = await page
      .getByRole("button")
      .evaluateAll((buttons) =>
        buttons.map((button) => button.getAttribute("aria-expanded")),
      );
    expect(opens.length).toBeGreaterThan(0);
    expect(opens.every((state) => state === "false")).toBe(true);
  });

  test("keeps the last page, with its age, while the computer is away", async ({
    page,
    host,
  }) => {
    await openKept(page, host);
    host.state = "away";
    await page.reload();
    await expect(page.getByRole("status")).toContainText(
      "Your computer is not answering",
    );
    await expect(page.getByRole("status")).toContainText(/just now|ago/);
    // A kept reading is never called current.
    const claude = page.getByRole("article", { name: "Claude Work Claude" });
    await expect(claude).toContainText("Offline");
    await expect(claude).not.toContainText("Current");
    await screenshot(page, "phone-away");

    host.state = "answering";
    await page.reload();
    await expect(page.getByRole("status")).toHaveCount(0);
  });

  test("opens with no connection at all", async ({ page, host }) => {
    await openKept(page, host);
    await host.close();
    await page.reload();
    await expect(page.getByRole("status")).toContainText(
      "Your computer is not answering",
    );
    await expect(page.getByRole("article").first()).toBeVisible();
  });

  test("a page left open says how old it is once the computer stops", async ({
    browser,
    host,
  }) => {
    // Without a worker nothing else keeps the time the page came.
    const context = await browser.newContext({ serviceWorkers: "block" });
    const page = await context.newPage();
    await page.clock.install({ time: NOW });
    host.paired = true;
    await page.goto(host.address);
    await expect(page.getByRole("article").first()).toBeVisible();
    host.state = "away";
    await page.clock.fastForward("03:00:00");
    await expect(page.getByRole("status")).toContainText("This page is from 3h ago");
    await context.close();
  });

  test("a visit that lost a file does not count as kept", async ({ page, host }) => {
    host.paired = true;
    host.lost.add("/icon.png");
    await page.goto(host.address);
    await expect(page.getByRole("article").first()).toBeVisible();
    /** How the worker's install ended. */
    const installed = (): Promise<string> =>
      page.evaluate(async () => {
        const { installing } = await navigator.serviceWorker.register("/sw.js");
        if (installing === null) return "already installed";
        await new Promise((resolve) => {
          installing.addEventListener("statechange", resolve, { once: true });
        });
        return installing.state;
      });
    expect(await installed()).toBe("redundant");

    host.lost.clear();
    await page.reload();
    await expect
      .poll(() => page.evaluate(async () => (await caches.match("/icon.png"))?.ok))
      .toBe(true);
  });

  test("an address taken out of Settings loses the page it kept", async ({
    page,
    host,
  }) => {
    await openKept(page, host);
    host.addressKnown = false;
    // Coming back into view is one of the moments the open page reads again.
    await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
    await expect(
      page.getByRole("heading", { name: "Quota does not show this page to you" }),
    ).toBeVisible();
    await expect(page.getByRole("article")).toHaveCount(0);
    await expect.poll(() => page.evaluate(() => caches.has("quota-page"))).toBe(false);
    await screenshot(page, "phone-refused");
  });

  test("a phone that was removed loses the page it kept", async ({ page, host }) => {
    await openKept(page, host);
    host.paired = false;
    await page.reload();
    await expect(page.getByRole("heading", { name: "Pair this phone" })).toBeVisible();
    await expect(page.getByRole("article")).toHaveCount(0);
    // Away again, it still has nothing to show.
    host.state = "away";
    await page.reload();
    await expect(
      page.getByRole("heading", { name: "Your computer did not answer" }),
    ).toBeVisible();
    await expect(page.getByRole("article")).toHaveCount(0);
    await screenshot(page, "phone-silent");
  });
});
