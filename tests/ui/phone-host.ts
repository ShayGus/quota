/**
 * A stand-in for the host's phone server, for the phone page's own tests.
 *
 * It serves the built page and answers the two paths the page asks for. The
 * real server's rules are tested where they live, in
 * `src-tauri/src/phone/tests.rs`, and the two together in
 * `tests/e2e/phone.e2e.ts`; here only the answers matter.
 */
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { join } from "node:path";
import process from "node:process";

import type { Page } from "@playwright/test";

import type {
  AccountSnapshot,
  PhoneAccount,
  PhonePage,
} from "../../src/generated/bindings";
import { claudeCodeTokens, codexTokens, openRouterTokens } from "../fixtures";
import { openRouterGroup, overviewAccounts } from "./scenarios";

const FILES: Readonly<Record<string, readonly [file: string, type: string]>> = {
  "/": ["index.html", "text/html; charset=utf-8"],
  "/app.js": ["app.js", "text/javascript; charset=utf-8"],
  "/app.css": ["app.css", "text/css; charset=utf-8"],
  "/sw.js": ["sw.js", "text/javascript; charset=utf-8"],
  "/icon.png": ["icon.png", "image/png"],
  "/manifest.webmanifest": ["manifest.webmanifest", "application/manifest+json"],
  "/icon-192.png": ["icon-192.png", "image/png"],
  "/icon-512.png": ["icon-512.png", "image/png"],
  "/icon-maskable.png": ["icon-maskable.png", "image/png"],
};

export const CODE = "40718256";

/** Android's own font, Roboto, whose letters decide what fits on its phones. */
const ROBOTO = readFileSync(join(import.meta.dirname, "fonts", "roboto-latin.woff2"));

/** Draws the page in Android's font, under the name the page asks for first. */
export async function drawInAndroidFont(page: Page): Promise<void> {
  await page.addInitScript((data) => {
    const bytes = Uint8Array.from(atob(data), (letter) => letter.charCodeAt(0));
    document.fonts.add(new FontFace("Segoe UI", bytes, { weight: "100 900" }));
  }, ROBOTO.toString("base64"));
}

/** How the computer behaves, changed by a test as it goes. */
export interface PhoneHost {
  readonly address: string;
  page: PhonePage;
  paired: boolean;
  /**
   * `away` is what a private network's own proxy answers for a computer that
   * is on while Quota is not: an error that does not come from Quota.
   */
  state: "answering" | "away";
  /** Whether Settings still holds the address this phone opens. */
  addressKnown: boolean;
  /** Paths the proxy in between fails to carry. */
  readonly lost: Set<string>;
  close: () => Promise<void>;
}

/** The desktop scenario's accounts, reduced to what a phone is sent. */
export function phonePage(overrides: Partial<PhonePage> = {}): PhonePage {
  const accounts = [
    ...overviewAccounts().filter(({ provider_id }) => provider_id !== "openrouter"),
    ...openRouterGroup(),
  ];
  const [key] = openRouterGroup();
  if (key?.group == null) throw new Error("the sample group has no first key");
  return {
    generated_at: new Date().toISOString(),
    monitoring_paused: false,
    indicator_style: "ring",
    account_sort: "least_remaining",
    account_order: [],
    accounts: accounts.map(phoneAccount),
    groups: [
      {
        id: key.group.id,
        provider_id: "openrouter",
        name: key.group.name,
        account_ids: openRouterGroup().map(({ account_id }) => account_id),
        key_spend: key.key_spend,
        spend_shown: true,
        usage_page: "https://openrouter.ai/activity",
      },
    ],
    tokens: [codexTokens(), openRouterTokens(), claudeCodeTokens()].map((reading) => ({
      ...reading,
      models: [],
    })),
    ...overrides,
  };
}

export function phoneAccount(account: AccountSnapshot): PhoneAccount {
  return {
    id: account.account_id,
    provider_id: account.provider_id,
    name: account.nickname,
    connection_ordinal: account.connection_ordinal,
    monitoring_enabled: account.monitoring_enabled,
    connection_state: account.connection_state,
    fetch_state: account.fetch_state,
    last_success_at: account.last_success_at,
    order:
      account.order.kind === "ranked"
        ? { kind: "ranked", remaining_percent: account.order.value.remaining_percent }
        : { kind: "unranked", reason: account.order.value.reason },
    windows: account.windows.map((window) => ({
      id: window.id,
      account_wide: window.scope.resource === "account",
      label: window.scope.label,
      category: window.category,
      metric_role: window.metric_role,
      measurement: window.measurement,
      boundary: window.boundary,
      valid_until: window.valid_until,
    })),
    balance: account.balance,
    key_spend: account.key_spend,
    show_key_limit: account.show_key_limit,
    group:
      account.group === null
        ? null
        : { id: account.group.id, key_shown: account.group.key_shown },
    usage_page: `https://${account.provider_id}.example/usage`,
  };
}

export async function startPhoneHost(): Promise<PhoneHost> {
  const server = createServer((request, response) => {
    if (host.state === "away") {
      response.writeHead(502).end();
      return;
    }
    const answer = (status: number, type: string, body: string | Buffer): void => {
      response
        .writeHead(status, {
          "X-Quota-Phone": "1",
          "Cache-Control": "no-store",
          "Content-Type": type,
        })
        .end(body);
    };
    const json = (status: number, body: unknown): void => {
      answer(status, "application/json", JSON.stringify(body));
    };
    const path = request.url ?? "/";
    if (host.lost.has(path)) {
      response.writeHead(502).end();
      return;
    }
    if (!host.addressKnown) {
      json(421, { error: "unknown_host" });
      return;
    }
    const file = FILES[path];
    if (file !== undefined) {
      const [name, type] = file;
      answer(200, type, readFileSync(join(process.cwd(), "dist", "phone", name)));
    } else if (path === "/api/snapshot") {
      if (host.paired) json(200, host.page);
      else json(401, { error: "unpaired" });
    } else if (path === "/api/pair") {
      let sent = "";
      request.on("data", (chunk: Buffer) => (sent += chunk.toString("utf8")));
      request.on("end", () => {
        host.paired = (JSON.parse(sent) as { code: string }).code === CODE;
        if (host.paired) json(200, { paired: true });
        else json(403, { error: "code_refused" });
      });
    } else {
      json(404, { error: "not_found" });
    }
  });
  await new Promise<void>((resolve) => {
    server.listen(0, "127.0.0.1", resolve);
  });
  const host: PhoneHost = {
    address: `http://127.0.0.1:${String((server.address() as AddressInfo).port)}/`,
    page: phonePage(),
    paired: false,
    state: "answering",
    addressKnown: true,
    lost: new Set(),
    close: () =>
      new Promise((resolve) => {
        server.close(() => {
          resolve();
        });
        server.closeAllConnections();
      }),
  };
  return host;
}
