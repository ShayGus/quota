/**
 * The phone page against the real host: from the switch to a phone that shows
 * the accounts, and what is refused on the way.
 *
 * The screens' look is tested in `tests/ui`. Here a phone is a picture of the
 * settings window, read as its camera would, and the requests its browser then
 * sends to the address in that picture. Tailscale is a stand-in; see
 * `tailscale.ts`. The journeys follow the approved plan for setting up a phone:
 * turning the page on is enough, Serve's other entries are never replaced, and
 * a sign-in limit saved earlier stays in force.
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
import { COMPUTER, entry, StandIn } from "./tailscale";
import { waitFor } from "./webdriver";

const EXE = process.platform === "win32" ? ".exe" : "";
const SAMPLE_APP =
  process.env["QUOTA_E2E_SAMPLE_APP"] ??
  join("src-tauri", "target", "e2e", `quota-sample${EXE}`);

const PHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X)";
const TOGGLE = '//button[@aria-label="Phone page"]';
const PAIR = '//button[normalize-space(.)="Pair a phone"]';
const RETRY = '//button[normalize-space(.)="Try again"]';
const OTHER_NETWORK = '//summary[normalize-space(.)="Use another private network"]';
const SAVE = '//button[normalize-space(.)="Save"]';

/** WebDriver's codes for the End and Backspace keys. */
const END = "\uE010";
const BACKSPACE = "\uE003";

let world: Sandbox;
let tailscale: StandIn;

beforeEach(async () => {
  world = await Sandbox.create("phone-page");
  tailscale = await StandIn.create(world.root);
});

afterEach(async () => {
  await tailscale.close();
  await world.destroy();
});

interface Reply {
  readonly status: number;
  readonly body: string;
  readonly cookie: string | null;
}

/**
 * Sends one request the way a phone's browser would, to whatever stands behind
 * `address` on `port`. `fetch` cannot set the Host, which the page checks.
 */
function ask(
  port: number,
  address: string,
  path: string,
  headers: Readonly<Record<string, string>> = {},
  body?: string,
): Promise<Reply> {
  const opened = new URL(address);
  return new Promise((resolve, reject) => {
    const sent = request(
      {
        host: "127.0.0.1",
        port,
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

/** What a person has in front of them: the picture to scan and the code. */
async function scan(app: RunningApp): Promise<{ address: string; code: string }> {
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
  it("takes the switch, one scan and the code, and off undoes it", async () => {
    tailscale.install();
    let app = await start();
    const off = await waitFor("the switch", () =>
      app.session.find(TOGGLE, "xpath").catch(() => null),
    );
    expect(await off.attribute("aria-checked")).toBe("false");
    // Reading the settings asks nothing of Tailscale.
    expect(tailscale.calls()).toEqual([]);

    await click(app, TOGGLE);
    const { address, code } = await scan(app);
    await world.screenshot(app.session, "phone-code");
    expect(address).toBe(`https://${COMPUTER}/`);
    const target = tailscale.serve.Web?.[`${COMPUTER}:443`]?.Handlers["/"]?.Proxy ?? "";
    expect(target).toMatch(/^http:\/\/127\.0\.0\.1:\d+$/);
    expect(tailscale.serve).toEqual(entry(443, target));

    // The page's own files need no pairing; everything about accounts does.
    const door = tailscale.port;
    expect((await ask(door, address, "/")).status).toBe(200);
    expect((await ask(door, address, "/api/snapshot")).status).toBe(401);
    const page = Number(new URL(target).port);
    expect((await ask(page, "https://elsewhere.example/", "/")).status).toBe(421);

    const paired = await ask(door, address, "/api/pair", {}, typed(code));
    expect(paired.status).toBe(200);
    const phone = { Cookie: paired.cookie ?? "" };
    expect((await ask(door, address, "/api/pair", {}, typed(code))).status).toBe(403);
    expect((await ask(door, address, "/api/snapshot", phone)).body).toContain(
      '"name":"Personal"',
    );

    // The phone reads the names the way the computer shows them.
    await click(app, '//button[normalize-space(.)="Privacy"]');
    await click(app, '//button[@aria-label="Hide account names"]');
    await waitFor("the hidden names", async () =>
      (await ask(door, address, "/api/snapshot", phone)).body.includes(
        '"name":"Personal"',
      )
        ? null
        : true,
    );
    await app.stop();

    // A restart serves the page again to the same phone.
    app = await start();
    expect((await ask(door, address, "/api/snapshot", phone)).status).toBe(200);
    await click(app, '//button[@aria-label="Remove iPhone"]');
    await click(app, '//dialog//button[normalize-space(.)="Remove"]');
    await waitFor("the removed phone to be refused", async () =>
      (await ask(door, address, "/api/snapshot", phone)).status === 401 ? true : null,
    );

    await click(app, TOGGLE);
    await waitFor("the page to close", () =>
      ask(page, address, "/").then(
        () => null,
        (error: unknown) => String(error).includes("ECONNREFUSED") || null,
      ),
    );
    await waitFor("Quota's entry to go", () =>
      Promise.resolve(Object.keys(tailscale.serve).length === 0 || null),
    );
    // Its status is asked for without the other computers, and Funnel never runs.
    expect(new Set(tailscale.calls())).toEqual(
      new Set([
        "status --peers=false --json",
        "serve status --json",
        `serve --bg --https=443 ${target}`,
        "serve --https=443 --set-path=/ off",
      ]),
    );
    await app.stop();
  });

  it("leaves what Serve already carries alone, and says when no port is free", async () => {
    tailscale.install();
    const theirs = entry(443, "http://127.0.0.1:3000");
    tailscale.serve = theirs;
    const app = await start();
    await click(app, TOGGLE);
    expect((await scan(app)).address).toBe(`https://${COMPUTER}:8443/`);
    expect(tailscale.serve.Web?.[`${COMPUTER}:443`]).toEqual(
      theirs.Web?.[`${COMPUTER}:443`],
    );
    await click(app, TOGGLE);
    await waitFor("only Quota's entry to go", () =>
      Promise.resolve(JSON.stringify(tailscale.serve) === JSON.stringify(theirs) || null),
    );

    const other = entry(8443, "http://127.0.0.1:3001");
    const full = {
      TCP: { ...theirs.TCP, ...other.TCP },
      Web: { ...theirs.Web, ...other.Web },
    };
    tailscale.serve = full;
    await click(app, TOGGLE);
    await shows(app, "Other programs already use ports 443 and 8443");
    await world.screenshot(app.session, "phone-ports-taken");
    expect(tailscale.serve).toEqual(full);
    await app.stop();
  });

  it("says what Tailscale lacks, one step at a time, until it works", async () => {
    const app = await start();
    await click(app, TOGGLE);
    await shows(app, "Quota needs Tailscale to reach your phone");
    tailscale.disconnect();
    tailscale.install();
    await click(app, RETRY);
    await shows(app, "Tailscale is not connected on this computer");
    tailscale.connect({ https: false });
    await click(app, RETRY);
    await shows(app, "Your Tailscale network needs HTTPS turned on");
    await world.screenshot(app.session, "phone-https-off");
    expect(tailscale.serve).toEqual({});

    tailscale.connect();
    await click(app, RETRY);
    const { address } = await scan(app);
    expect(address).toBe(`https://${COMPUTER}/`);

    // Published later, even the page's own address is refused, and left as it is.
    const published = {
      ...tailscale.serve,
      AllowFunnel: { [`${COMPUTER}:443`]: true },
    };
    tailscale.serve = published;
    await click(app, '//button[normalize-space(.)="Cancel"]');
    await click(app, PAIR);
    await shows(app, "is public through Tailscale Funnel");
    expect(tailscale.serve).toEqual(published);
    expect((await ask(tailscale.port, address, "/")).status).not.toBe(200);
    await app.stop();
  });

  it("gives an earlier version's page its address and keeps its sign-in limit", async () => {
    let app = await start();
    await click(app, TOGGLE);
    await shows(app, "Quota needs Tailscale to reach your phone");
    await app.stop();
    limitedEarlier("you@example.com");
    tailscale.install();

    app = await start();
    await shows(app, "Limited to you@example.com");
    // Opening Settings alone changes nothing in Tailscale.
    expect(tailscale.serve).toEqual({});
    await click(app, PAIR);
    const { address, code } = await scan(app);
    await world.screenshot(app.session, "phone-limit");
    const door = tailscale.port;
    tailscale.visitor = "someone-else@example.com";
    expect((await ask(door, address, "/api/pair", {}, typed(code))).status).toBe(403);
    tailscale.visitor = "you@example.com";
    expect((await ask(door, address, "/api/pair", {}, typed(code))).status).toBe(200);

    // The used code leaves the window, so the next one cannot be mistaken for it.
    await shows(app, "Paired phones");

    // Every save from this screen keeps the limit; only its own button ends it.
    const moved = await freePort();
    await click(app, OTHER_NETWORK);
    const port = await app.session.find('//label[.="Port"]/following::input[1]', "xpath");
    await port.type(END + BACKSPACE.repeat(5) + String(moved));
    await click(app, SAVE);
    expect((await scan(app)).address).toBe(address);
    expect(tailscale.serve).toEqual(entry(443, `http://127.0.0.1:${String(moved)}`));
    tailscale.visitor = "someone-else@example.com";
    expect((await ask(door, address, "/api/snapshot")).status).toBe(403);
    await click(app, '//button[normalize-space(.)="Remove limit"]');
    await click(app, '//dialog//button[normalize-space(.)="Remove"]');
    await waitFor("the limit to end", async () =>
      (await ask(door, address, "/api/snapshot")).status === 401 ? true : null,
    );
    await app.stop();
  });

  it("uses another private network's address without asking Tailscale", async () => {
    const app = await start();
    await click(app, TOGGLE);
    await shows(app, "Quota needs Tailscale to reach your phone");
    const page = await freePort();
    await click(app, OTHER_NETWORK);
    const port = await app.session.find('//label[.="Port"]/following::input[1]', "xpath");
    await port.type(END + BACKSPACE.repeat(5) + String(page));
    const address = await app.session.find('input[placeholder="quota.example.com"]');
    await address.type("https://quota.example.com/");
    await click(app, SAVE);
    const shown = await scan(app);
    expect(shown.address).toBe("https://quota.example.com/");
    const paired = await ask(page, shown.address, "/api/pair", {}, typed(shown.code));
    expect(paired.status).toBe(200);
    expect(tailscale.calls()).toEqual([]);
    await app.stop();
  });
});
