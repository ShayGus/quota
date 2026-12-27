/** Keeps the page current while someone is looking at it. */
import { useCallback, useEffect, useState } from "react";

import { readPage, type Answer } from "./transport";

/** How often a page in view asks again. The computer checks far less often. */
export const READ_EVERY_MS = 60_000;

/** The last answer, or `null` before the first, and a way to ask again now. */
export function usePhonePage(): {
  readonly answer: Answer | null;
  readonly read: () => Promise<void>;
} {
  const [answer, setAnswer] = useState<Answer | null>(null);
  const read = useCallback(async (): Promise<void> => {
    const askedAt = Date.now();
    const next = await readPage();
    setAnswer((last) => settle(last, next, askedAt));
  }, []);

  useEffect(() => {
    const readIfVisible = (): void => {
      if (document.visibilityState === "visible") {
        read().catch((error: unknown) => {
          console.error("the page could not be read", error);
        });
      }
    };
    readIfVisible();
    const timer = window.setInterval(readIfVisible, READ_EVERY_MS);
    document.addEventListener("visibilitychange", readIfVisible);
    // A first visit is not under the worker yet. Asking again once it is
    // makes the worker keep the page it would otherwise never have seen.
    const worker = "serviceWorker" in navigator ? navigator.serviceWorker : null;
    worker?.addEventListener("controllerchange", readIfVisible);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", readIfVisible);
      worker?.removeEventListener("controllerchange", readIfVisible);
    };
  }, [read]);

  return { answer, read };
}

/**
 * The answer to show after `next`. A computer that stops answering leaves the
 * page on screen, which from then on states its age.
 */
function settle(last: Answer | null, next: Answer, askedAt: number): Answer {
  if (next.kind !== "silent" || last?.kind !== "page") {
    return next;
  }
  return { ...last, keptSince: last.keptSince ?? askedAt - READ_EVERY_MS };
}
