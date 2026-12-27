/**
 * The token counts, read again whenever they may have moved.
 *
 * The host counts on its own schedule and publishes no event for it, so the
 * window asks when the snapshot changes, when it is looked at, and each minute.
 */
import { useEffect, useState } from "react";

import type { TokenReading } from "../generated/bindings";
import { launch } from "../shared/ipc/report";
import { actions } from "./actions";

/** How often an open window asks again. */
export const TOKEN_READ_MS = 60_000;

/** Every count kept; none until the first answer for `revision`. */
export function useTokenUsage(revision: number | null): readonly TokenReading[] {
  const [readings, setReadings] = useState<readonly TokenReading[]>([]);
  useEffect(() => {
    if (revision === null) {
      return;
    }
    let current = true;
    const read = (): void => {
      launch(
        actions.tokens.usage().then((usage) => {
          if (current && usage !== null) {
            setReadings(usage.readings);
          }
        }),
      );
    };
    read();
    const timer = window.setInterval(read, TOKEN_READ_MS);
    window.addEventListener("focus", read);
    return () => {
      current = false;
      window.clearInterval(timer);
      window.removeEventListener("focus", read);
    };
  }, [revision]);
  return readings;
}
