/** The phone page's own way to the computer: plain HTTP requests, no host IPC. */
import type { PhonePage } from "../generated/bindings";
import { KEPT_SINCE, MARKER, SNAPSHOT_PATH } from "./kept";

/** What asking for the page came back with. */
export type Answer =
  | {
      readonly kind: "page";
      readonly page: PhonePage;
      /** When the computer sent it. */
      readonly receivedAt: number;
      /** Whether the computer has stopped answering since. */
      readonly away: boolean;
    }
  /** This browser is not paired, or no longer. */
  | { readonly kind: "unpaired" }
  /** Quota refuses this visitor whatever they type. */
  | { readonly kind: "refused" }
  /** The computer did not answer and nothing is kept. */
  | { readonly kind: "silent" };

/** What typing a code came back with. */
export type PairingAnswer = "paired" | "wrong_code" | "refused" | "silent";

export async function readPage(): Promise<Answer> {
  let response: Response;
  try {
    response = await fetch(SNAPSHOT_PATH, { cache: "no-store" });
  } catch {
    return { kind: "silent" };
  }
  if (!response.headers.has(MARKER)) {
    return { kind: "silent" };
  }
  if (response.status === 401) {
    return { kind: "unpaired" };
  }
  if (response.status === 403 || response.status === 421) {
    return { kind: "refused" };
  }
  if (!response.ok) {
    return { kind: "silent" };
  }
  const since = response.headers.get(KEPT_SINCE);
  try {
    // The host and this page are built together, from one generated type.
    const page = (await response.json()) as PhonePage;
    return since === null
      ? { kind: "page", page, receivedAt: Date.now(), away: false }
      : { kind: "page", page, receivedAt: Date.parse(since), away: true };
  } catch {
    return { kind: "silent" };
  }
}

/** Sends the typed code. On success the browser keeps the key in a cookie. */
export async function sendCode(code: string): Promise<PairingAnswer> {
  try {
    const response = await fetch("/api/pair", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ code }),
    });
    if (!response.headers.has(MARKER)) {
      return "silent";
    }
    if (response.ok) {
      return "paired";
    }
    const { error } = (await response.json()) as { readonly error: string };
    return error === "code_refused"
      ? "wrong_code"
      : response.status >= 500
        ? "silent"
        : "refused";
  } catch {
    return "silent";
  }
}
