/**
 * The phone page fits one screen.
 *
 * Intent, from the request for it: everything fits on one page without
 * scrolling down, at each text size a phone offers. An account or a count that
 * has no room is never dropped in silence: a row says how many there are, and
 * the lowest share left among them.
 */
import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import process from "node:process";

import { expect, test as base, type Locator, type Page } from "@playwright/test";

import type { PhonePage } from "../../src/generated/bindings";
import { remainingPercent } from "../../src/shared/format/allowance";
import { startPhoneHost, drawInAndroidFont, type PhoneHost } from "./phone-host";
import { SAMPLE_SIZES, samplePage, type SampleSize } from "./phone-samples";
import { NOW } from "./scenarios";

const test = base.extend<{ host: PhoneHost }>({
  // Playwright reads which fixtures a fixture needs from this pattern.
  // eslint-disable-next-line no-empty-pattern
  host: async ({}, provide) => {
    const host = await startPhoneHost();
    host.paired = true;
    await provide(host);
    await host.close();
  },
});

/** What two phones, 384 by 832 and 360 by 640, leave under and over their bars. */
const SCREENS = { large: [384, 780], small: [360, 588] } as const;
const TEXT_SIZES = [100, 130, 200] as const;

async function open(
  page: Page,
  host: PhoneHost,
  screen: keyof typeof SCREENS,
  text: number,
): Promise<void> {
  const [width, height] = SCREENS[screen];
  await page.setViewportSize({ width, height });
  await page.clock.setFixedTime(NOW);
  // The browser's own text size, which a phone's text setting changes.
  const browser = await page.context().newCDPSession(page);
  await browser.send("Page.enable");
  await browser.send("Page.setFontSizes", {
    fontSizes: { standard: Math.round((16 * text) / 100) },
  });
  await drawInAndroidFont(page);
  await page.goto(host.address);
  await expect(rows(page).first()).toBeVisible();
}

const rows = (page: Page): Locator =>
  page.locator('[data-part="row"]').filter({ visible: true });
const more = (page: Page): Locator => page.locator("button.more");

async function screenshot(page: Page, name: string): Promise<void> {
  const path = join(process.cwd(), "test-results", "screenshots", "phone-fit", name);
  mkdirSync(dirname(path), { recursive: true });
  await page.screenshot({ path: `${path}.png` });
}

/** What scrolls, sticks out of the screen, or is cut off in `selector`. */
function faults(page: Page, selector: string): Promise<readonly string[]> {
  return page.evaluate((within) => {
    const root = document.documentElement;
    const found: string[] = [];
    if (root.scrollHeight > window.innerHeight) found.push("the page scrolls down");
    if (root.scrollWidth > window.innerWidth) found.push("the page scrolls sideways");
    for (const element of document.querySelectorAll(`${within} *`)) {
      const box = element.getBoundingClientRect();
      if (box.width === 0 || element.closest("svg, .sr-only, h2") !== null) continue;
      const name = `${element.className} "${element.textContent.slice(0, 40)}"`;
      if (box.right > window.innerWidth + 1 || box.left < -1) {
        found.push(`off the side: ${name}`);
      }
      // An inline element has no width of its own to be too narrow.
      if (element.clientWidth > 0 && element.scrollWidth > element.clientWidth + 1) {
        found.push(`too wide: ${name}`);
      }
      if (
        getComputedStyle(element).overflowY === "hidden" &&
        element.scrollHeight > element.clientHeight + 1
      ) {
        found.push(`cut below: ${name}`);
      }
    }
    return found;
  }, selector);
}

/** Every share left that the page was sent for the accounts of one row. */
function sharesOf(sent: PhonePage, row: string): readonly number[] {
  return sent.accounts
    .filter(({ id, group }) => id === row || group?.id === row)
    .flatMap((account) => (account.monitoring_enabled ? account.windows : []))
    .flatMap(({ measurement }) => remainingPercent(measurement) ?? []);
}

for (const screen of ["large", "small"] as const) {
  for (const text of TEXT_SIZES) {
    for (const style of ["ring", "bar"] as const) {
      for (const size of SAMPLE_SIZES) {
        test(`${String(size)} accounts, ${screen} phone, ${String(text)}% text, ${style}s`, async ({
          page,
          host,
        }) => {
          host.page = samplePage(size, { indicator_style: style });
          await open(page, host, screen, text);
          const ids = [
            ...new Set(host.page.accounts.map(({ id, group }) => group?.id ?? id)),
          ];
          expect(ids).toHaveLength(size);

          const seen: string[] = [];
          for (let turn = 1; seen.length < size; turn += 1) {
            expect(turn).toBeLessThanOrEqual(size);
            // An account with two groups of models is taller than the small
            // screen at the largest text. Alone on its page, it may scroll.
            const tall =
              screen === "small" && text === 200 && (await rows(page).count()) === 1;
            expect(
              (await faults(page, ".frame")).filter(
                (fault) => !tall || fault !== "the page scrolls down",
              ),
            ).toEqual([]);
            await screenshot(
              page,
              `${screen}-${String(text)}-${style}-${String(size)}-page-${String(turn)}`,
            );
            const here = await rows(page).evaluateAll((all) =>
              all.map((row) => row.getAttribute("data-row") ?? ""),
            );
            expect(here.length).toBeGreaterThan(0);
            seen.push(...here);
            if (turn === 1 && here.length < size) {
              const hidden = ids.filter((id) => !here.includes(id));
              const lowest = Math.min(...hidden.flatMap((id) => sharesOf(host.page, id)));
              await expect(more(page)).toContainText(
                `${String(hidden.length)} more account`,
              );
              await expect(more(page)).toContainText(`lowest ${lowest.toFixed(0)}% left`);
            }
            if (seen.length < size) await more(page).click();
          }
          expect([...seen].sort()).toEqual([...ids].sort());
          if ((await more(page).count()) > 0) {
            await expect(more(page)).toContainText(`of ${String(size)} accounts`);
          }

          // The counts are all here, or a row says how many sources there are.
          const table = page.getByRole("table");
          if (await table.isVisible()) {
            const links = host.page.accounts.some(
              ({ provider_id }) => provider_id === "cursor",
            )
              ? 1
              : 0;
            await expect(table.getByRole("row")).toHaveCount(
              1 + host.page.tokens.length + links,
            );
          } else {
            await expect(
              page.getByRole("button", { name: "Tokens used 3 sources" }),
            ).toBeVisible();
          }
        });
      }
    }
  }
}

/** The approved preview's own counts: the rows that share one page. */
const ON_ONE_PAGE: readonly (readonly [
  screen: keyof typeof SCREENS,
  text: number,
  size: SampleSize,
  open: boolean,
])[] = [
  ["large", 100, 12, true],
  ["large", 130, 7, false],
  ["small", 100, 7, true],
  ["small", 130, 3, false],
];

for (const [screen, text, size, openTable] of ON_ONE_PAGE) {
  test(`${String(size)} accounts share one ${screen} page at ${String(text)}% text`, async ({
    page,
    host,
  }) => {
    host.page = samplePage(size);
    await open(page, host, screen, text);
    await expect(rows(page)).toHaveCount(size);
    await expect(more(page)).toHaveCount(0);
    await expect(page.getByRole("table")).toBeVisible({ visible: openTable });
  });
}

// A name alone tells two accounts of one provider apart, and a state in words
// is never left to a color.
test("a row names its account only beside another of its provider", async ({
  page,
  host,
}) => {
  host.page = samplePage(12);
  await open(page, host, "large", 100);
  const rowOf = (name: string): Locator => rows(page).filter({ hasText: name });
  await expect(rowOf("✳Claude")).toHaveText([/Home Claude/, /Work Claude/]);
  await expect(rowOf("Codex")).not.toContainText("Personal Codex");
  await expect(rowOf("Cursor")).toContainText("Rate limited");
});
