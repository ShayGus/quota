/**
 * The phone page: the overview's readings, read-only, on one screen.
 *
 * Nothing here changes anything on the computer. What needs doing there, such
 * as a reconnect, is said in the account's row and done in Quota.
 */
import type { JSX } from "react";

import { Logo } from "../shared/ui/Icon";
import { OnePage } from "./OnePage";
import { PairForm } from "./PairForm";
import { usePhonePage } from "./usePhonePage";

export function PhoneApp(): JSX.Element {
  const { answer, read } = usePhonePage();
  if (answer?.kind === "page") {
    return (
      <OnePage page={answer.page} keptSince={answer.away ? answer.receivedAt : null} />
    );
  }
  return (
    <div className="notice">
      <header className="phone-header">
        <Logo />
        <h1>Quota</h1>
      </header>
      <main>
        {answer === null ? null : answer.kind === "unpaired" ? (
          <PairForm onPaired={read} />
        ) : answer.kind === "refused" ? (
          <Message
            title="Quota does not show this page to you"
            text="Scan the QR code in Quota on the computer, under Settings, Phone. A Tailscale limit saved there can also refuse you."
          />
        ) : (
          <Message
            title="Your computer did not answer"
            text="Check that it is on, that Quota is running, and that this phone is on the same network or on Tailscale."
          />
        )}
      </main>
    </div>
  );
}

function Message({
  title,
  text,
}: {
  readonly title: string;
  readonly text: string;
}): JSX.Element {
  return (
    <div className="empty">
      <h2>{title}</h2>
      <p>{text}</p>
    </div>
  );
}
