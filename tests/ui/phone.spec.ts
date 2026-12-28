/**
 * The phone page: a read-only copy of the overview for a paired phone's
 * browser, asked for as a page that is off by default, is locked by a one-time
 * code, and keeps the last reading with its age while the computer is away.
 */
import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import process from "node:process";

import { expect, test as base, type Locator, type Page } from "@playwright/test";

import type { AccountSnapshot } from "../../src/generated/bindings";
import { account, percent, unavailable, window as quotaWindow } from "../fixtures";
import { NOW, openRouterGroup } from "./scenarios";
import {
  CODE,
  phoneAccount,
  phonePage,
  startPhoneHost,
  type PhoneHost,
  drawInAndroidFont,
} from "./phone-host";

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
  await expect(rows(page).first()).toBeVisible();
  await expect.poll(() => page.evaluate(() => caches.has("quota-page"))).toBe(true);
}

/** The rows of accounts and groups, each a button that opens its details. */
const rows = (page: Page): Locator => page.getByRole("button", { name: /\. Details$/ });

const row = (page: Page, name: string): Locator =>
  page.getByRole("button", { name: new RegExp(`^${name}\\. .*Details$`) });

test.describe("the phone page", () => {
  test("the user guide's picture", async ({ page, host }) => {
    await drawInAndroidFont(page);
    await page.setViewportSize({ width: 393, height: 560 });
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
    // One account of each, and the keys of the group in one row.
    await expect(rows(page)).toHaveCount(3);
    await screenshot(page, "docs/phone-page");
  });

  test("a wrong code is said, and the right one opens the page", async ({
    page,
    host,
  }) => {
    await page.goto(host.address);
    await expect(page.getByRole("heading", { name: "Pair this phone" })).toBeVisible();
    await expect(rows(page)).toHaveCount(0);
    await screenshot(page, "phone-pair");

    const pair = page.getByRole("button", { name: "Pair" });
    await page.getByLabel("Code").fill("1111 1111");
    await pair.click();
    await expect(page.getByRole("alert")).toContainText("That code did not work");
    await screenshot(page, "phone-pair-wrong");

    // Typed as the computer shows it, with the space between its halves.
    await page.getByLabel("Code").fill(`${CODE.slice(0, 4)} ${CODE.slice(4)}`);
    await pair.click();
    // The group's three keys share one row.
    await expect(
      page.getByRole("region", { name: "Account use" }).getByRole("button"),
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
          await expect(rows(page).first()).toBeVisible();
          await screenshot(page, `phone-${String(width)}-${style}-${colorScheme}`);

          // A count wider than its column would run into the next one.
          await page.getByRole("button", { name: "Tokens used" }).click();
          const sheet = page.getByRole("dialog", { name: "Tokens used" });
          const tables = sheet.getByRole("table");
          await expect(tables).toHaveCount(3);
          for (const table of await tables.all()) {
            const [needed, given] = await table.evaluate((element) => [
              element.scrollWidth,
              element.parentElement?.clientWidth ?? 0,
            ]);
            expect(needed).toBeLessThanOrEqual(given);
          }
          await screenshot(page, `phone-tokens-${String(width)}-${style}-${colorScheme}`);
        });
      }
    }
  }

  // Asked for: the page with account use, then token counts. Two sources are
  // never added up, because one can hold what another counted.
  test("tokens used come after account use, each with what it covers", async ({
    page,
    host,
  }) => {
    host.paired = true;
    await page.clock.setFixedTime(NOW);
    await page.goto(host.address);
    await expect(page.locator("main").getByRole("region")).toHaveCount(2);
    await expect(page.locator("main section").nth(0)).toHaveAccessibleName("Account use");
    const tokens = page.locator("main section").nth(1);
    await expect(tokens).toHaveAccessibleName("Tokens used");
    await expect(tokens.getByRole("row")).toHaveText([
      /^Tokens used/,
      /^Codex\s*Whole account/,
      /^OpenRouter\s*One workspace/,
      /^Claude Code\s*Your computer/,
      /^Cursor\s*Usage page$/,
    ]);
    await expect(tokens.getByRole("link", { name: "Usage page" })).toHaveAttribute(
      "href",
      "https://cursor.example/usage",
    );

    await tokens.getByRole("button", { name: "Tokens used" }).click();
    const sheet = page.getByRole("dialog", { name: "Tokens used" });
    await expect(sheet.getByRole("article")).toHaveCount(3);
    const codex = sheet.getByRole("article", { name: "Codex Personal Codex tokens" });
    await expect(codex).toContainText("Whole account");
    await expect(
      sheet.getByRole("article", { name: "Claude Code tokens" }),
    ).toContainText("Your computer");
    // The periods the page has no room for are here.
    await expect(codex.getByRole("columnheader")).toHaveCount(
      host.page.tokens[0]?.periods.length ?? 0,
    );
    await expect(
      sheet.getByRole("link", { name: "See Cursor's tokens" }),
    ).toHaveAttribute("href", "https://cursor.example/usage");
  });

  // Asked for: a tap on a row opens everything the account's card showed.
  test("a tap opens an account in full, with its usage page and no change", async ({
    page,
    host,
  }) => {
    host.paired = true;
    await page.clock.setFixedTime(NOW);
    await page.goto(host.address);
    await row(page, "Claude Work Claude").click();
    const sheet = page.getByRole("dialog", { name: "Claude Work Claude" });
    await expect(sheet).toContainText("5-hour");
    await expect(sheet).toContainText("Weekly");
    await expect(sheet).toContainText("Resets in");
    await expect(sheet.getByRole("link", { name: /Usage page/ })).toHaveAttribute(
      "href",
      "https://claude.example/usage",
    );
    await screenshot(page, "phone-details");
    // A read-only page: a sheet closes, and a row or the counts open one.
    await expect(sheet.getByRole("button")).toHaveText(["Close"]);
    await sheet.getByRole("button", { name: "Close" }).click();
    await expect(sheet).toHaveCount(0);
    await expect(row(page, "Claude Work Claude")).toBeFocused();
    const names = await page
      .getByRole("button")
      .evaluateAll((all) =>
        all.map((button) => button.getAttribute("aria-label") ?? button.textContent),
      );
    expect(names.filter((name) => !name.endsWith(". Details"))).toEqual(["Tokens used"]);
  });

  test("what needs doing is said, and done on the computer", async ({ page, host }) => {
    host.paired = true;
    await page.goto(host.address);
    await expect(row(page, "Kimi Old Kimi")).toContainText("Reconnect in Quota");
    await row(page, "Kimi Old Kimi").click();
    await expect(page.getByRole("dialog")).toContainText(
      "Reconnect in Quota on your computer",
    );
  });

  test("a tap opens a group with its total and every key", async ({ page, host }) => {
    host.paired = true;
    await page.clock.setFixedTime(NOW);
    await page.goto(host.address);
    await page.getByRole("button", { name: /^OpenRouter/ }).click();
    const sheet = page.getByRole("dialog");
    for (const name of host.page.accounts
      .filter(({ group }) => group !== null)
      .map((key) => key.name)) {
      await expect(sheet).toContainText(name);
    }
    await expect(sheet).toContainText("3 keys");
    await screenshot(page, "phone-details-group");
  });

  // Asked for: do not show what does not exist. A limit without a reading is left
  // out, and so is an account with no limit and no warning left. A real 0%, a
  // last known value and one being verified are readings, and stay.
  for (const style of ["ring", "bar"] as const) {
    test(`leaves out what has no reading: ${style}s`, async ({ page, host }) => {
      const unread = (
        id: string,
        role?: "extra_spend_cap",
      ): AccountSnapshot["windows"][0] =>
        quotaWindow(id, role === undefined ? "session" : "monthly", unavailable(), {
          label: role === undefined ? "5-hour" : "Extra usage",
          ...(role === undefined ? {} : { role }),
        });
      const week = (id: string, left: number): AccountSnapshot["windows"][0] =>
        quotaWindow(id, "weekly", percent(left), { label: "Weekly" });
      const [personal, ci, agent] = openRouterGroup();
      if (personal === undefined || ci === undefined || agent === undefined) {
        throw new Error("the sample group has three keys");
      }
      const keyUnread = (key: AccountSnapshot): AccountSnapshot => ({
        ...key,
        windows: key.windows.map((window) =>
          window.metric_role === "extra_spend_cap"
            ? { ...window, measurement: unavailable() }
            : window,
        ),
      });
      const accounts = [
        account(
          "claude",
          "claude",
          1,
          [
            unread("c-5h"),
            week("c-week", 61),
            quotaWindow("c-fable", "weekly", percent(45), {
              resource: "model Fable",
              label: "Fable",
            }),
            unread("c-extra", "extra_spend_cap"),
          ],
          { nickname: "Work Claude", rank: 45 },
        ),
        account("codex", "codex", 2, [week("x-week", 0)], { nickname: "Spent", rank: 0 }),
        account(
          "kimi",
          "kimi",
          3,
          [
            quotaWindow("k-5h", "session", percent(70), {
              boundaryAt: "2026-10-01T11:00:00.000Z",
            }),
          ],
          { nickname: "Due", unrankedReason: "reset_pending" },
        ),
        account("grok", "grok", 4, [week("g-week", 33)], {
          nickname: "Old",
          unrankedReason: "stale",
        }),
        {
          ...account("zai", "zai", 5, [unread("z-5h")], { nickname: "Failed" }),
          fetch_state: "error" as const,
        },
        account("minimax", "minimax", 6, [unread("m-5h")], {
          nickname: "Nothing",
          unrankedReason: "no_included_allowance",
        }),
        personal,
        keyUnread(ci),
        { ...keyUnread(agent), fetch_state: "backoff" as const },
      ];
      host.paired = true;
      host.page = phonePage({
        indicator_style: style,
        accounts: accounts.map(phoneAccount),
      });
      await drawInAndroidFont(page);
      await page.emulateMedia({ colorScheme: "dark" });
      await page.clock.setFixedTime(NOW);
      await page.goto(host.address);

      const claude = row(page, "Claude Work Claude");
      await expect(claude.locator(".limit")).toHaveText([/61%/, /45%/]);
      await expect(row(page, "Codex Spent").locator(".limit.danger")).toContainText("0%");
      await expect(row(page, "Kimi Due")).toContainText("verifying");
      await expect(row(page, "Grok Old").locator(".limit.stale")).toContainText("33%");
      await expect(row(page, "Z.ai Failed")).toContainText("Check failed");
      const group = page.getByRole("button", { name: /^OpenRouter/ });
      await expect(group.locator(".limit")).toHaveText([/Left/, /Personal/, /Agent/]);
      await expect(group).toContainText("rate limited");
      await expect(rows(page)).toHaveCount(6);
      await expect(page.locator("main")).not.toContainText("no reading");
      await screenshot(page, `phone-no-reading-${style}`);

      await claude.click();
      const sheet = page.getByRole("dialog");
      await expect(sheet.getByRole("term")).toHaveText(["Weekly", "Fable weekly"]);
      await screenshot(page, `phone-no-reading-details-${style}`);
      await sheet.getByRole("button", { name: "Close" }).click();
      await group.click();
      await expect(sheet.getByRole("term")).toHaveText([
        "Credit balance",
        "Personal",
        "Agent",
      ]);
    });
  }

  test("says so when no account has a limit to show", async ({ page, host }) => {
    host.paired = true;
    const windows = [quotaWindow("m-5h", "session", unavailable())];
    host.page = phonePage({
      accounts: [
        phoneAccount(
          account("minimax", "minimax", 1, windows, {
            unrankedReason: "no_included_allowance",
          }),
        ),
      ],
    });
    await page.goto(host.address);
    await expect(page.locator("main")).toContainText("No limits reported");
    await expect(rows(page)).toHaveCount(0);
  });

  // Asked for: a web app manifest, so a phone can install the page.
  test("the browser reads the manifest and its icons", async ({ page, host }) => {
    await page.goto(host.address);
    const browser = await page.context().newCDPSession(page);
    const { url, errors, data } = await browser.send("Page.getAppManifest");
    expect(url).toBe(`${host.address}manifest.webmanifest`);
    expect(errors).toEqual([]);
    const manifest = JSON.parse(data ?? "{}") as {
      display: string;
      icons: { src: string; sizes: string; purpose?: string }[];
    };
    expect(manifest.display).toBe("standalone");
    const icons = await page.evaluate(
      (all) =>
        Promise.all(
          all.map(async ({ src, purpose = "any" }) => {
            const { width, height } = await createImageBitmap(
              await (await fetch(src)).blob(),
            );
            return `${purpose} ${String(width)}x${String(height)}`;
          }),
        ),
      manifest.icons,
    );
    expect(icons).toEqual(["any 192x192", "any 512x512", "maskable 512x512"]);
    expect(manifest.icons.map(({ sizes }) => sizes)).toEqual([
      "192x192",
      "512x512",
      "512x512",
    ]);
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
    const claude = row(page, "Claude Work Claude");
    await expect(claude).toContainText("Offline");
    await screenshot(page, "phone-away");
    await claude.click();
    await expect(page.getByRole("dialog")).toContainText("Offline");
    await expect(page.getByRole("dialog")).not.toContainText("Current");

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
    await expect(rows(page).first()).toBeVisible();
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
    await expect(rows(page).first()).toBeVisible();
    host.state = "away";
    await page.clock.fastForward("03:00:00");
    await expect(page.getByRole("status")).toContainText("This page is from 3h ago");
    await context.close();
  });

  test("a visit that lost a file does not count as kept", async ({ page, host }) => {
    host.paired = true;
    host.lost.add("/icon.png");
    await page.goto(host.address);
    await expect(rows(page).first()).toBeVisible();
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
    await expect(rows(page)).toHaveCount(0);
    await expect.poll(() => page.evaluate(() => caches.has("quota-page"))).toBe(false);
    await screenshot(page, "phone-refused");
  });

  test("a phone that was removed loses the page it kept", async ({ page, host }) => {
    await openKept(page, host);
    host.paired = false;
    await page.reload();
    await expect(page.getByRole("heading", { name: "Pair this phone" })).toBeVisible();
    await expect(rows(page)).toHaveCount(0);
    // Away again, it still has nothing to show.
    host.state = "away";
    await page.reload();
    await expect(
      page.getByRole("heading", { name: "Your computer did not answer" }),
    ).toBeVisible();
    await expect(rows(page)).toHaveCount(0);
    await screenshot(page, "phone-silent");
  });
});
