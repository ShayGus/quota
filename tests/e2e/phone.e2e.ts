/**
 * The phone page against the real host: from the switch to a phone that shows
 * the accounts, and what is refused on the way.
 *
 * The screens' look is tested in `tests/ui`. Here a phone is a picture of the
 * settings window, read as its camera would, and the requests its browser then
 * sends to the address in that picture. Tailscale is a stand-in; see
 * `tailscale.ts`. The page is open on every network while a journey runs, so
 * these run only where the networks are made up or the computer is thrown away
 * afterwards (`tools/e2e/run.mjs`).
 *
 * Intent: the request behind this change. The person picks where the phone
 * opens the page, the QR code holds that with the port, and the page answers on
 * every network. From its review: not before that pick, not even on a page an
 * earlier version left on. A sign-in limit saved earlier stays in force until
 * it is removed.
 */
import { execFileSync } from "node:child_process";
import { request } from "node:http";
import { networkInterfaces } from "node:os";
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
/** What a proxy on this computer, such as Tailscale Serve, is asked for. */
const HOST_NAME = "quota.example.ts.net";
const PAIR = '//button[normalize-space(.)="Pair a phone"]';
const OTHER_ADDRESS = '//summary[normalize-space(.)="Use another address or port"]';
const SAVE = '//button[normalize-space(.)="Save"]';

/** WebDriver's codes for the End and Backspace keys. */
const END = "\uE010";
const BACKSPACE = "\uE003";

/** Whose networks these are; unset on a computer someone uses. */
const NETWORKS = process.env["QUOTA_TEST_NETWORKS"] ?? "";
const MAY_OPEN = ["made-up", "disposable"].includes(NETWORKS);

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
  readonly type: string | null;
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
            type: reply.headers["content-type"] ?? null,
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

/** This computer's addresses on private networks, as Node finds them. */
function privateAddresses(): string[] {
  return Object.values(networkInterfaces())
    .flatMap((addresses) => addresses ?? [])
    .filter(({ family, internal }) => family === "IPv4" && !internal)
    .map(({ address }) => address)
    .filter((address) => /^(10|192\.168|172\.(1[6-9]|2\d|3[01]))\./.test(address));
}

/** The private addresses of this computer at which the page is shown at `port`. */
async function shownAt(port: number): Promise<string[]> {
  const shown: string[] = [];
  for (const address of privateAddresses()) {
    const reply = await ask(`http://${address}:${String(port)}/`, "/").catch(
      (error: unknown) => {
        // Nothing listens there. Any other failure is a fault of its own.
        if (String(error).includes("ECONNREFUSED")) return null;
        throw error;
      },
    );
    if (reply !== null) {
      expect(reply.status).toBe(200);
      shown.push(address);
    }
  }
  return shown;
}

/** Picks an address by its name, then reads the picture and the code. */
async function scan(
  app: RunningApp,
  place: string,
): Promise<{ address: string; code: string }> {
  await click(app, `//label[contains(., "${place}")]//input`);
  const shown = await waitFor("the pairing code", () =>
    app.session.find('[aria-label="Pairing code"]').catch(() => null),
  );
  const code = (await shown.text()).replaceAll(/\D/g, "");
  const address = await waitFor("a QR code in the window", async () =>
    qrTextIn(Buffer.from(await app.session.screenshot(), "base64")),
  );
  return { address, code };
}

/**
 * Leaves the closed app's database as version 0.1.13 would, with a page set up
 * there: before the last migration, and on at `HOST_NAME`. Returns its port.
 */
function setUpEarlier(login: string | null): number {
  const file = join(world.config, DEV_IDENTIFIER, "sample", "quota.sqlite");
  // Bun runs this suite, so its SQLite is there wherever the suite is.
  const script = `
    const { Database } = require("bun:sqlite");
    const saved = new Database(process.env.FILE, { readwrite: true });
    saved.run("ALTER TABLE phone_page DROP COLUMN every_network");
    saved.run("DELETE FROM schema_migrations WHERE version = 9");
    saved.run("UPDATE phone_page SET tailscale_login = ?, host_names_json = ?", [
      process.env.LOGIN || null,
      JSON.stringify([process.env.HOST_NAME]),
    ]);
    console.log(saved.query("SELECT port FROM phone_page WHERE enabled = 1").get().port);`;
  const port = execFileSync("bun", ["-e", script], {
    env: { ...process.env, FILE: file, LOGIN: login ?? "", HOST_NAME },
    encoding: "utf8",
  });
  // `bun -e` can end well after an error, so the answer is what tells.
  expect(port.trim()).toMatch(/^\d+$/);
  return Number(port);
}

describe.skipIf(!MAY_OPEN)("setting up a phone", () => {
  it("opens the local network address with one scan and the code, until removed", async () => {
    let app = await start();
    const off = await waitFor("the switch", () =>
      app.session.find(TOGGLE, "xpath").catch(() => null),
    );
    expect(await off.attribute("aria-checked")).toBe("false");
    await click(app, TOGGLE);
    await shows(app, "Where will your phone open the page?");
    const panel = await app.session.find("fieldset.phone-places");
    const listed = [...(await panel.text()).matchAll(/http:\/\/([\d.]+):(\d+)/g)];
    const [first] = privateAddresses();
    if (first === undefined) throw new Error("this journey needs a private network");
    expect(listed.map((match) => match[1]).sort()).toEqual(privateAddresses().sort());
    // One to pick and one to leave.
    if (NETWORKS === "made-up") expect(privateAddresses()).toHaveLength(2);
    const port = Number(listed[0]?.[2]);
    // On, and asked: still for this computer alone.
    expect(await shownAt(port)).toEqual([]);

    const { address, code } = await scan(app, first);
    await world.screenshot(app.session, "phone-code");
    expect(address).toBe(`http://${first}:${String(port)}/`);
    // The pick is the phone's address, not a limit to one network.
    expect(await shownAt(port)).toEqual(privateAddresses());

    // The page's own files need no pairing; everything about accounts does.
    expect((await ask(address, "/")).status).toBe(200);
    expect((await ask(address, "/api/snapshot")).status).toBe(401);
    const elsewhere = { Host: "elsewhere.example" };
    expect((await ask(address, "/", elsewhere)).status).toBe(421);
    const neighbour = { Host: `192.0.2.66:${String(port)}` };
    expect((await ask(address, "/", neighbour)).status).toBe(421);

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

  // Source: Chrome on Android could not install 0.1.15, whose release build
  // answered 404 for the manifest. Only the built app has the lookup that failed.
  it("sends a browser the manifest and every icon it names, to install the page", async () => {
    const app = await start();
    await click(app, TOGGLE);
    const [first = ""] = privateAddresses();
    const { address } = await scan(app, first);

    const page = await ask(address, "/");
    const path = /<link rel="manifest" href="([^"]+)"/.exec(page.body)?.[1];
    if (path === undefined) throw new Error("the page names no manifest");
    const manifest = await ask(address, path);
    expect(manifest).toMatchObject({ status: 200, type: "application/manifest+json" });

    const { icons } = JSON.parse(manifest.body) as {
      icons: { src: string; type: string }[];
    };
    expect(icons).not.toHaveLength(0);
    for (const { src, type } of icons) {
      expect(await ask(address, src), src).toMatchObject({ status: 200, type });
    }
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
    await click(app, '//label[contains(., "Tailscale name")]//input');
    const byName = await waitFor("the name's QR code", async () => {
      const text = qrTextIn(Buffer.from(await app.session.screenshot(), "base64"));
      return text === byNumber.address ? null : text;
    });
    await world.screenshot(app.session, "phone-tailscale");
    expect(byName).toBe(byNumber.address.replace(COMPUTER.number, COMPUTER.name));

    // Only Tailscale could look the name up. Nothing here shows that another
    // device reaches either address.
    const body = typed(byNumber.code);
    const through = COMPUTER.number;
    expect((await ask(byNumber.address, "/")).status).toBe(200);
    const paired = await ask(byName, "/api/pair", {}, body, through);
    expect(paired.status).toBe(200);
    const phone = { Cookie: paired.cookie ?? "" };
    await app.stop();

    // After a restart the phone's visit is what looks the name up.
    const again = await world.launch(SAMPLE_APP, tailscale.environment);
    await findWindow(again.session, "overview");
    const page = await ask(byName, "/api/snapshot", phone, undefined, through);
    expect(page.status).toBe(200);
    const other = { Host: "other-computer.example.ts.net" };
    expect((await ask(byName, "/", other, undefined, through)).status).toBe(421);
    expect(new Set(tailscale.calls())).toEqual(new Set(["status --peers=false --json"]));
    await again.stop();
  });

  it("keeps an earlier version's sign-in limit, and its way in, until it is removed", async () => {
    let app = await start();
    await click(app, TOGGLE);
    await shows(app, "Where will your phone open the page?");
    await app.stop();
    const port = setUpEarlier("you@example.com");
    const page = `http://127.0.0.1:${String(port)}/`;
    /** A request Tailscale Serve carries for a signed-in visitor. */
    const served = (login: string): Record<string, string> => ({
      Host: HOST_NAME,
      Origin: `https://${HOST_NAME}`,
      "Tailscale-User-Login": login,
    });

    app = await start();
    await shows(app, "Limited to you@example.com");
    const other = served("someone@example.com");
    expect((await ask(page, "/api/snapshot", other)).status).toBe(403);
    await click(app, PAIR);
    const { address, code } = await scan(app, "Your own address");
    await world.screenshot(app.session, "phone-limit");
    expect(address).toBe(`https://${HOST_NAME}/`);
    const you = served("you@example.com");
    const paired = await ask(page, "/api/pair", you, typed(code));
    expect(paired.status).toBe(200);
    const phone = { ...you, Cookie: paired.cookie ?? "" };
    expect((await ask(page, "/api/snapshot", phone)).status).toBe(200);
    expect(await shownAt(port)).toEqual([]);

    await click(app, '//button[normalize-space(.)="Remove limit"]');
    await click(app, '//dialog//button[normalize-space(.)="Remove"]');
    await waitFor("the limit to end", async () =>
      (await ask(page, "/api/snapshot", other)).status === 401 ? true : null,
    );
    // That lets other accounts in, and no other network.
    expect(await shownAt(port)).toEqual([]);
    await app.stop();
  });

  it("keeps a page from an earlier version on this computer until an address is picked", async () => {
    let app = await start();
    await click(app, TOGGLE);
    await shows(app, "Where will your phone open the page?");
    await app.stop();
    const port = setUpEarlier(null);
    const page = `http://127.0.0.1:${String(port)}/`;
    const served = { Host: HOST_NAME };

    app = await start();
    expect((await ask(page, "/", served)).status).toBe(200);
    expect(await shownAt(port)).toEqual([]);
    // A save of something else restarts the page, and opens nothing.
    await click(app, OTHER_ADDRESS);
    await click(app, SAVE);
    await shows(app, "Where will your phone open the page?");
    expect((await ask(page, "/", served)).status).toBe(200);
    expect(await shownAt(port)).toEqual([]);

    const [first = ""] = privateAddresses();
    const { address } = await scan(app, first);
    expect(address).toBe(`http://${first}:${String(port)}/`);
    expect(await shownAt(port)).toEqual(privateAddresses());
    // The way in it had still works.
    expect((await ask(page, "/", served)).status).toBe(200);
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
