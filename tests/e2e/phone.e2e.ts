/**
 * The phone page against the real host: from the switch to a phone that shows
 * the accounts, and what is refused on the way.
 *
 * The screens' look is tested in `tests/ui`. Here a phone is a picture of the
 * settings window, read as its camera would, and the requests its browser then
 * sends to the address in that picture. Tailscale is a stand-in; see
 * `tailscale.ts`. Intent: the request behind this change. The page answers on
 * every network, the person picks its address, and the QR code holds that with
 * the port. A sign-in limit saved earlier stays in force until it is removed.
 */
import { execFileSync } from "node:child_process";
import { request } from "node:http";
import { join } from "node:path";
import process from "node:process";

import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { qrTextIn } from "../support/qr";
import {
  DEV_IDENTIFIER,
  findWindow,
  freePort,
  Sandbox,
  waitUntilVisible,
  type RunningApp,
} from "./sandbox";
import { COMPUTER, StandIn } from "./tailscale";
import { waitFor } from "./webdriver";

const EXE = process.platform === "win32" ? ".exe" : "";
const SAMPLE_APP =
  process.env["QUOTA_E2E_SAMPLE_APP"] ??
  join("src-tauri", "target", "e2e", `quota-sample${EXE}`);

const PHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X)";
const TOGGLE = '//button[@aria-label="Phone page"]';
const PAIR = '//button[normalize-space(.)="Pair a phone"]';
const OTHER_ADDRESS = '//summary[normalize-space(.)="Use another address or port"]';
const SAVE = '//button[normalize-space(.)="Save"]';

/** WebDriver's codes for the End and Backspace keys. */
const END = "\uE010";
const BACKSPACE = "\uE003";

let world: Sandbox;
let tailscale: StandIn;

beforeEach(async () => {
  world = await Sandbox.create("phone-page");
  tailscale = new StandIn(world.root);
});

afterEach(async () => {
  await world.destroy();
});

interface Reply {
  readonly status: number;
  readonly body: string;
  readonly cookie: string | null;
}

/**
 * Sends one request the way a phone's browser would. A name only Tailscale can
 * look up is reached at `through` instead. `fetch` cannot set the Host, which
 * the page checks.
 */
function ask(
  address: string,
  path: string,
  headers: Readonly<Record<string, string>> = {},
  body?: string,
  through = new URL(address).hostname,
): Promise<Reply> {
  const opened = new URL(address);
  return new Promise((resolve, reject) => {
    const sent = request(
      {
        host: through,
        port: opened.port,
        path,
        method: body === undefined ? "GET" : "POST",
        headers: {
          Host: opened.host,
          "User-Agent": PHONE,
          ...(body === undefined
            ? {}
            : {
                Origin: opened.origin,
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

const typed = (code: string): string => JSON.stringify({ code });

/** Clicks what an XPath finds, once the window has drawn it. */
async function click(app: RunningApp, xpath: string): Promise<void> {
  const found = await waitFor(xpath, () =>
    app.session.find(xpath, "xpath").catch(() => null),
  );
  await found.click();
}

async function shows(app: RunningApp, text: string): Promise<void> {
  await waitFor(`"${text}"`, () =>
    app.session.find(`//*[contains(text(), "${text}")]`, "xpath").catch(() => null),
  );
}

async function openPhoneSettings(app: RunningApp): Promise<void> {
  await app.session.switchTo(await findWindow(app.session, "overview"));
  await waitUntilVisible(app.session, "the overview");
  await click(app, '//button[@aria-label="Settings"]');
  await app.session.switchTo(await findWindow(app.session, "settings"));
  await waitUntilVisible(app.session, "the settings window");
  await click(app, '//button[normalize-space(.)="Phone"]');
}

async function start(): Promise<RunningApp> {
  const app = await world.launch(SAMPLE_APP, tailscale.environment);
  await openPhoneSettings(app);
  return app;
}

/** Picks an address by its name, then reads the picture and the code. */
async function scan(
  app: RunningApp,
  place: string,
): Promise<{ address: string; code: string }> {
  await click(app, `//label[.//strong[.="${place}"]]//input`);
  const shown = await waitFor("the pairing code", () =>
    app.session.find('[aria-label="Pairing code"]').catch(() => null),
  );
  const code = (await shown.text()).replaceAll(/\D/g, "");
  const address = await waitFor("a QR code in the window", async () =>
    qrTextIn(Buffer.from(await app.session.screenshot(), "base64")),
  );
  return { address, code };
}

/** Limits the closed app's page to one sign-in, as version 0.1.13 could. */
function limitedEarlier(login: string): void {
  const file = join(world.config, DEV_IDENTIFIER, "sample", "quota.sqlite");
  // Bun runs this suite, so its SQLite is there wherever the suite is.
  const script = `
    const { Database } = require("bun:sqlite");
    const saved = new Database(process.env.FILE, { readwrite: true });
    const change = "UPDATE phone_page SET tailscale_login = ?";
    console.log(saved.run(change, [process.env.LOGIN]).changes);`;
  const changed = execFileSync("bun", ["-e", script], {
    env: { ...process.env, FILE: file, LOGIN: login },
    encoding: "utf8",
  });
  // `bun -e` can end well after an error, so the count is what tells.
  expect(changed.trim()).toBe("1");
}

describe("setting up a phone", () => {
  it("opens the local network address with one scan and the code, until removed", async () => {
    let app = await start();
    const off = await waitFor("the switch", () =>
      app.session.find(TOGGLE, "xpath").catch(() => null),
    );
    expect(await off.attribute("aria-checked")).toBe("false");
    await click(app, TOGGLE);
    const { address, code } = await scan(app, "Local network");
    await world.screenshot(app.session, "phone-code");
    // The address of a network, not of this computer alone, and its port.
    expect(address).toMatch(/^http:\/\/(10|172|192)\.\d+\.\d+\.\d+:\d+\/$/);

    // The page's own files need no pairing; everything about accounts does.
    expect((await ask(address, "/")).status).toBe(200);
    expect((await ask(address, "/api/snapshot")).status).toBe(401);
    const elsewhere = { Host: "elsewhere.example" };
    expect((await ask(address, "/", elsewhere)).status).toBe(421);

    const paired = await ask(address, "/api/pair", {}, typed(code));
    expect(paired.status).toBe(200);
    const phone = { Cookie: paired.cookie ?? "" };
    expect((await ask(address, "/api/pair", {}, typed(code))).status).toBe(403);
    expect((await ask(address, "/api/snapshot", phone)).body).toContain(
      '"name":"Personal"',
    );

    // The phone reads the names the way the computer shows them.
    await click(app, '//button[normalize-space(.)="Privacy"]');
    await click(app, '//button[@aria-label="Hide account names"]');
    await waitFor("the hidden names", async () =>
      (await ask(address, "/api/snapshot", phone)).body.includes('"name":"Personal"')
        ? null
        : true,
    );
    await app.stop();

    // A restart serves the page again to the same phone.
    app = await start();
    expect((await ask(address, "/api/snapshot", phone)).status).toBe(200);
    await click(app, '//button[@aria-label="Remove iPhone"]');
    await click(app, '//dialog//button[normalize-space(.)="Remove"]');
    await waitFor("the removed phone to be refused", async () =>
      (await ask(address, "/api/snapshot", phone)).status === 401 ? true : null,
    );

    await click(app, TOGGLE);
    await waitFor("the page to close", () =>
      ask(address, "/").then(
        () => null,
        (error: unknown) => String(error).includes("ECONNREFUSED") || null,
      ),
    );
    await app.stop();
  });

  it("offers this computer's Tailscale name and address, and only reads them", async () => {
    tailscale.connect();
    const app = await start();
    // Opening Settings asks nothing of Tailscale.
    expect(tailscale.calls()).toEqual([]);
    await click(app, TOGGLE);
    const byNumber = await scan(app, "Tailscale address");
    expect(byNumber.address).toMatch(
      new RegExp(`^http://${COMPUTER.number.replaceAll(".", "\\.")}:\\d+/$`),
    );
    await click(app, '//label[.//strong[.="Tailscale name"]]//input');
    const byName = await waitFor("the name's QR code", async () => {
      const text = qrTextIn(Buffer.from(await app.session.screenshot(), "base64"));
      return text === byNumber.address ? null : text;
    });
    await world.screenshot(app.session, "phone-tailscale");
    expect(byName).toBe(byNumber.address.replace(COMPUTER.number, COMPUTER.name));

    const body = typed(byNumber.code);
    const paired = await ask(byName, "/api/pair", {}, body, "127.0.0.1");
    expect(paired.status).toBe(200);
    const phone = { Cookie: paired.cookie ?? "" };
    const page = await ask(byName, "/api/snapshot", phone, undefined, "127.0.0.1");
    expect(page.status).toBe(200);
    expect(new Set(tailscale.calls())).toEqual(new Set(["status --peers=false --json"]));
    await app.stop();
  });

  it("keeps an earlier version's sign-in limit until it is removed", async () => {
    let app = await start();
    await click(app, TOGGLE);
    const { address } = await scan(app, "Local network");
    await app.stop();
    limitedEarlier("you@example.com");

    app = await start();
    await shows(app, "Limited to you@example.com");
    // Nobody on the network can claim the sign-in, not even by its name.
    const claimed = { "Tailscale-User-Login": "you@example.com" };
    expect((await ask(address, "/api/snapshot", claimed)).status).toBe(403);
    await click(app, PAIR);
    await shows(app, "The limit keeps every phone out");
    await world.screenshot(app.session, "phone-limit");

    await click(app, '//button[normalize-space(.)="Remove limit"]');
    await click(app, '//dialog//button[normalize-space(.)="Remove"]');
    await waitFor("the limit to end", async () =>
      (await ask(address, "/api/snapshot")).status === 401 ? true : null,
    );
    await click(app, PAIR);
    const next = await scan(app, "Local network");
    expect((await ask(next.address, "/api/pair", {}, typed(next.code))).status).toBe(200);
    await app.stop();
  });

  it("offers a typed address, and moves to a typed port", async () => {
    const app = await start();
    await click(app, TOGGLE);
    // The list pushes what stands below it down, away from a click on its way.
    await shows(app, "Local network");
    const page = await freePort();
    await click(app, OTHER_ADDRESS);
    const port = await app.session.find('//label[.="Port"]/following::input[1]', "xpath");
    await port.type(END + BACKSPACE.repeat(5) + String(page));
    const address = await app.session.find(
      'input[placeholder="https://quota.example.com"]',
    );
    await address.type("https://quota.example.com/");
    await click(app, SAVE);
    const own = await scan(app, "Your own address");
    expect(own.address).toBe("https://quota.example.com/");
    // What a proxy at that address passes on to the page.
    const passed = { Host: "quota.example.com", Origin: "https://quota.example.com" };
    const paired = await ask(
      `http://127.0.0.1:${String(page)}/`,
      "/api/pair",
      passed,
      typed(own.code),
    );
    expect(paired.status).toBe(200);
    expect(paired.cookie).toMatch(/^__Host-quota_phone=/);
    await app.stop();
  });
});
