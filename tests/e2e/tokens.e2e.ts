/**
 * Token counts against the real host, asked for as counts read from this
 * computer's logs, off until the person turns them on, and without a word of
 * the conversations: the switch, a listed folder, and what the overview shows.
 *
 * Each log format is tested in `crates/quota-providers/tests/token_logs.rs`.
 */
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import process from "node:process";

import { afterEach, describe, expect, it } from "vitest";

import { findWindow, Sandbox, waitUntilVisible, type RunningApp } from "./sandbox";
import { waitFor } from "./webdriver";

const EXE = process.platform === "win32" ? ".exe" : "";
const SAMPLE_APP =
  process.env["QUOTA_E2E_SAMPLE_APP"] ??
  join("src-tauri", "target", "e2e", `quota-sample${EXE}`);

/** WebDriver's code for the Enter key. */
const ENTER = "\uE007";

const SPOKEN = "words nobody else may read";

let world: Sandbox | null = null;

afterEach(async () => {
  await world?.destroy();
  world = null;
});

/** One Claude Code reply, now: 3 + 2,000 + 15,000 + 410 tokens. */
function reply(): string {
  return JSON.stringify({
    sessionId: "s-1",
    type: "assistant",
    message: {
      id: "msg_01AbCdEfGhIjKlMnOpQrSt",
      role: "assistant",
      model: "claude-sonnet-5",
      content: [{ type: "text", text: SPOKEN }],
      usage: {
        input_tokens: 3,
        cache_creation_input_tokens: 2000,
        cache_read_input_tokens: 15_000,
        output_tokens: 410,
      },
    },
    requestId: "req_1",
    timestamp: new Date().toISOString(),
  });
}

async function click(app: RunningApp, xpath: string): Promise<void> {
  const found = await waitFor(xpath, () =>
    app.session.find(xpath, "xpath").catch(() => null),
  );
  await found.click();
}

/** Every file under a folder, whole, as text. */
function contents(folder: string): string {
  return readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => readFileSync(join(entry.parentPath, entry.name), "latin1"))
    .join("\n");
}

describe("token counts", () => {
  it("are read from a listed folder once turned on, without the conversation", async () => {
    world = await Sandbox.create("token-counts");
    const logs = join(world.home, "stand-in", "projects");
    mkdirSync(logs, { recursive: true });
    writeFileSync(join(logs, "session.jsonl"), `${reply()}\n`);

    const app = await world.launch(SAMPLE_APP);
    const overview = await findWindow(app.session, "overview");
    await app.session.switchTo(overview);
    await waitUntilVisible(app.session, "the overview");
    // The window is still growing to fit its cards, and a click aimed before it
    // grew lands on another card. The focused button takes Enter wherever it is.
    const choose = await waitFor("the way to the token settings", () =>
      app.session
        .find('//button[normalize-space(.)="Choose what is counted"]', "xpath")
        .catch(() => null),
    );
    await choose.type(ENTER);
    await app.session.switchTo(await findWindow(app.session, "settings"));
    await waitUntilVisible(app.session, "the settings window");
    const toggle = '//button[@aria-label="Count from logs"]';
    const off = await waitFor("the switch", () =>
      app.session.find(toggle, "xpath").catch(() => null),
    );
    expect(await off.attribute("aria-checked")).toBe("false");

    await click(app, toggle);
    await click(app, '//button[normalize-space(.)="Add another folder"]');
    const path = await waitFor("the folder field", () =>
      app.session.find('input[placeholder="The folder\'s whole path"]').catch(() => null),
    );
    await path.type(logs);
    await click(app, '//form//button[normalize-space(.)="Add"]');
    await waitFor("the folder to be listed", () =>
      app.session
        .find('//h4[normalize-space(.)="Folders read"]', "xpath")
        .catch(() => null),
    );
    await world.screenshot(app.session, "tokens-settings");

    // The overview asks again within a minute, so it is opened anew instead.
    await app.stop();
    const again = await world.launch(SAMPLE_APP);
    await again.session.switchTo(await findWindow(again.session, "overview"));
    const card = await waitFor("the counted card", () =>
      again.session.find('article[aria-label="Claude Code tokens"]').catch(() => null),
    );
    expect(await card.text()).toContain("This computer");
    const today = await again.session.find(
      '//article[@aria-label="Claude Code tokens"]//tr[th="Total"]/td[1]',
      "xpath",
    );
    expect(await today.text()).toBe("17.4K");
    await world.screenshot(again.session, "tokens-overview");
    await again.stop();

    // Only the counts were kept: no file Quota wrote holds the conversation.
    expect(contents(world.data)).not.toContain(SPOKEN);
  });
});
