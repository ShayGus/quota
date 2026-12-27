/**
 * The phone page against the real host: the switch, the code, what a phone is
 * sent, and what everyone else is refused.
 *
 * The page's own look is tested in `tests/ui/phone.spec.ts`. Here a phone is
 * the requests it sends, to the port the built application really opens.
 */
import { request } from "node:http";
import { join } from "node:path";
import process from "node:process";

import { afterEach, describe, expect, it } from "vitest";

import { findWindow, Sandbox, waitUntilVisible, type RunningApp } from "./sandbox";
import { waitFor } from "./webdriver";

const EXE = process.platform === "win32" ? ".exe" : "";
const SAMPLE_APP =
  process.env["QUOTA_E2E_SAMPLE_APP"] ??
  join("src-tauri", "target", "e2e", `quota-sample${EXE}`);

/** The port the page uses until someone chooses another. */
const PORT = 47_823;
const PHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X)";

let world: Sandbox | null = null;

afterEach(async () => {
  await world?.destroy();
  world = null;
});

interface Reply {
  readonly status: number;
  readonly body: string;
  readonly cookie: string | null;
}

/** Sends one request the way a phone's browser would. `fetch` sets no Host. */
function ask(
  path: string,
  headers: Readonly<Record<string, string>> = {},
  body?: string,
): Promise<Reply> {
  return new Promise((resolve, reject) => {
    const sent = request(
      {
        host: "127.0.0.1",
        port: PORT,
        path,
        method: body === undefined ? "GET" : "POST",
        headers: {
          Host: "localhost",
          "User-Agent": PHONE,
          ...(body === undefined
            ? {}
            : {
                Origin: "https://localhost",
                "Content-Type": "application/json",
                "Content-Length": String(Buffer.byteLength(body)),
              }),
          ...headers,
        },
      },
      (reply) => {
        const chunks: Buffer[] = [];
        reply.on("data", (chunk: Buffer) => chunks.push(chunk));
        reply.on("end", () => {
          resolve({
            status: reply.statusCode ?? 0,
            body: Buffer.concat(chunks).toString("utf8"),
            cookie: reply.headers["set-cookie"]?.[0]?.split(";")[0] ?? null,
          });
        });
      },
    );
    sent.on("error", reject);
    sent.end(body);
  });
}

/** Clicks what an XPath finds, once the window has drawn it. */
async function click(app: RunningApp, xpath: string): Promise<void> {
  const found = await waitFor(xpath, () =>
    app.session.find(xpath, "xpath").catch(() => null),
  );
  await found.click();
}

async function openPhoneSettings(app: RunningApp): Promise<void> {
  await app.session.switchTo(await findWindow(app.session, "overview"));
  await waitUntilVisible(app.session, "the overview");
  await click(app, '//button[@aria-label="Settings"]');
  await app.session.switchTo(await findWindow(app.session, "settings"));
  await waitUntilVisible(app.session, "the settings window");
  await click(app, '//button[normalize-space(.)="Phone"]');
}

describe("the phone page", () => {
  it("is off until turned on, answers only a paired phone, and forgets a removed one", async () => {
    world = await Sandbox.create("phone-page");
    let app = await world.launch(SAMPLE_APP);
    await openPhoneSettings(app);
    await expect(ask("/")).rejects.toThrow("ECONNREFUSED");

    await click(app, '//button[@aria-label="Phone page"]');
    const address = await waitFor("the address field", () =>
      app.session.find('input[placeholder^="my-computer"]').catch(() => null),
    );
    await address.type("https://localhost/");
    await click(app, '//button[normalize-space(.)="Save"]');
    await click(app, '//button[normalize-space(.)="Pair a phone"]');
    const code = await waitFor("the code", () =>
      app.session
        .find('[aria-label="Pairing code"]')
        .then((shown) => shown.text())
        .catch(() => null),
    );
    await world.screenshot(app.session, "phone-code");

    // The page's own files need no pairing; everything about accounts does.
    expect((await ask("/")).status).toBe(200);
    expect((await ask("/api/snapshot")).status).toBe(401);
    expect(
      (await ask("/api/snapshot", { "Tailscale-User-Login": "you@example.com" })).status,
    ).toBe(401);
    expect((await ask("/", { Host: "elsewhere.example" })).status).toBe(421);

    const digits = code.replaceAll(/\D/g, "");
    const paired = await ask("/api/pair", {}, JSON.stringify({ code: digits }));
    expect(paired.status).toBe(200);
    const phone = { Cookie: paired.cookie ?? "" };
    expect((await ask("/api/pair", {}, JSON.stringify({ code: digits }))).status).toBe(
      403,
    );
    expect((await ask("/api/snapshot", phone)).body).toContain('"name":"Personal"');

    // The phone reads the names the way the computer shows them.
    await click(app, '//button[normalize-space(.)="Privacy"]');
    await click(app, '//button[@aria-label="Hide account names"]');
    await waitFor("the hidden names", async () =>
      (await ask("/api/snapshot", phone)).body.includes('"name":"Personal"')
        ? null
        : true,
    );
    await app.stop();

    // A restart serves the page again to the same phone.
    app = await world.launch(SAMPLE_APP);
    await openPhoneSettings(app);
    expect((await ask("/api/snapshot", phone)).status).toBe(200);
    await click(app, '//button[@aria-label="Remove iPhone"]');
    await click(app, '//dialog//button[normalize-space(.)="Remove"]');
    await waitFor("the removed phone to be refused", async () =>
      (await ask("/api/snapshot", phone)).status === 401 ? true : null,
    );
    await app.stop();
  });
});
