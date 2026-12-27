/**
 * The phone page's service worker: it keeps the last page the computer sent.
 *
 * Everything is asked of the computer first. Only when it does not answer is
 * the kept copy served, marked with its age. When Quota itself says this
 * browser is not paired, or may not visit, the kept page is deleted. An error
 * from whatever carries the request, such as a proxy whose computer is off,
 * says nothing about the pairing and deletes nothing.
 */
import { KEPT_SINCE, MARKER, SNAPSHOT_PATH } from "./kept";

/** The parts of the worker's global scope used here. The browser types this
 * project compiles with describe a window, which has none of them. */
interface WorkerScope {
  readonly location: Location;
  readonly clients: { readonly claim: () => Promise<void> };
  readonly skipWaiting: () => Promise<void>;
  readonly addEventListener: {
    (type: "install" | "activate", listener: (event: LifecycleEvent) => void): void;
    (type: "fetch", listener: (event: RequestEvent) => void): void;
  };
}

interface LifecycleEvent {
  readonly waitUntil: (work: Promise<unknown>) => void;
}

interface RequestEvent extends LifecycleEvent {
  readonly request: Request;
  readonly respondWith: (response: Promise<Response>) => void;
}

declare const self: WorkerScope;

const FILES = "quota-files";
const PAGE = "quota-page";
const SHELL: readonly string[] = ["/", "/app.js", "/app.css", "/icon.png"];

/** A sleeping computer never answers at all, so waiting has to end. */
const ANSWER_MS = 8000;

self.addEventListener("install", (event) => {
  event.waitUntil(
    Promise.all(SHELL.map((path) => fromComputer(path)))
      .then(() => self.skipWaiting())
      // The next visit installs again; the page works without a worker.
      .catch((error: unknown) => {
        console.warn("the phone page could not be kept for offline use", error);
      }),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(self.clients.claim());
});

self.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  const kept = url.pathname === SNAPSHOT_PATH || SHELL.includes(url.pathname);
  if (url.origin === self.location.origin && event.request.method === "GET" && kept) {
    event.respondWith(answer(url.pathname));
  }
});

async function answer(path: string): Promise<Response> {
  let response: Response;
  try {
    response = await fromComputer(path);
  } catch {
    return (await caches.match(path)) ?? Response.error();
  }
  if (response.headers.has(MARKER)) {
    return response;
  }
  return (await caches.match(path)) ?? response;
}

/** Asks the computer, and keeps or deletes what its answer says to. */
async function fromComputer(path: string): Promise<Response> {
  const response = await fetch(path, {
    cache: "no-store",
    credentials: "same-origin",
    signal: AbortSignal.timeout(ANSWER_MS),
  });
  if (!response.headers.has(MARKER)) {
    return response;
  }
  if (response.status === 401 || response.status === 403) {
    await caches.delete(PAGE);
  } else if (response.ok) {
    await keep(path, response.clone());
  }
  return response;
}

async function keep(path: string, response: Response): Promise<void> {
  if (path !== SNAPSHOT_PATH) {
    const files = await caches.open(FILES);
    await files.put(path, response);
    return;
  }
  const headers = new Headers(response.headers);
  headers.set(KEPT_SINCE, new Date().toISOString());
  const page = await caches.open(PAGE);
  await page.put(path, new Response(await response.blob(), { headers }));
}
