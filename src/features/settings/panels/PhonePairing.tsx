/**
 * What stands under the Phone page switch while a phone is being paired: the
 * QR code beside its one-time code, or what keeps a phone from the page.
 */
import type { JSX, ReactNode } from "react";

import type {
  PhonePairingCode,
  PhoneProblem,
  TailscalePage,
} from "../../../generated/bindings";
import { instantOf } from "../../../shared/format/duration";
import { QrCode } from "./QrCode";

/** Lets Quota set up Tailscale on Linux. The host copies the same words. */
const PERMISSION_COMMAND = "sudo tailscale set --operator=$USER";

/** Where to scan, and what to type there, while a phone may use the code. */
export function PairingCode({
  code,
  onTailscale,
  now,
  onCancel,
}: {
  readonly code: PhonePairingCode;
  /** Whether the phone needs Tailscale, not another private network. */
  readonly onTailscale: boolean;
  readonly now: number;
  readonly onCancel: () => void;
}): JSX.Element {
  const left = Math.max(
    1,
    // Not rounded up: the window's clock ticks, so it can trail the host's.
    Math.round(((instantOf(code.expires_at) ?? now) - now) / 60_000),
  );
  return (
    <div className="phone-pair" role="status">
      <div>
        <QrCode address={code.address} />
        <p className="phone-address">
          {code.address.replace(/^https:\/\//, "").replace(/\/$/, "")}
        </p>
      </div>
      <div className="phone-steps">
        <div>
          <strong>1. Scan this with your phone&apos;s camera</strong>
          {onTailscale ? <p>Tailscale must be on, on your phone too.</p> : null}
        </div>
        <div>
          <strong>2. Type this code on the page that opens</strong>
          <output aria-label="Pairing code">
            {code.code.slice(0, 4)} {code.code.slice(4)}
          </output>
          <p>
            Works once, for {left} more {left === 1 ? "minute" : "minutes"}.
          </p>
        </div>
        <div>
          <button type="button" className="button" onClick={onCancel}>
            Cancel
          </button>
        </div>
      </div>
    </div>
  );
}

/** What is missing or refused, in place of the QR code, and the way on. */
export function PairingProblem({
  problem,
  onRetry,
  onOpen,
  onCopy,
}: {
  readonly problem: PhoneProblem;
  readonly onRetry: () => void;
  readonly onOpen: (page: TailscalePage) => void;
  readonly onCopy: () => void;
}): JSX.Element {
  const retry = (primary: boolean): JSX.Element => (
    <button
      type="button"
      className={primary ? "button primary" : "button"}
      onClick={onRetry}
    >
      Try again
    </button>
  );
  const open = (page: TailscalePage, label: string): JSX.Element => (
    <button
      type="button"
      className="button primary"
      onClick={() => {
        onOpen(page);
      }}
    >
      {label}
    </button>
  );
  switch (problem.kind) {
    case "tailscale_missing":
      return (
        <Notice
          title="Quota needs Tailscale to reach your phone"
          actions={
            <>
              {open("download", "Get Tailscale")}
              {retry(false)}
            </>
          }
        >
          <p>
            Install it on this computer and on your phone, and sign in to both with the
            same account. It has a free personal plan.
          </p>
        </Notice>
      );
    case "tailscale_disconnected":
      return (
        <Notice title="Tailscale is not connected on this computer" actions={retry(true)}>
          <p>Open Tailscale and sign in, then try again.</p>
        </Notice>
      );
    case "https_off":
      return (
        <Notice
          title="Your Tailscale network needs HTTPS turned on"
          actions={
            <>
              {open("https_settings", "Open Tailscale's settings")}
              {retry(false)}
            </>
          }
        >
          <p>
            You do this once. It puts your computer&apos;s name, not the page, on a public
            list of certificates.
          </p>
        </Notice>
      );
    case "not_permitted":
      return (
        <Notice
          title="Tailscale does not let Quota set this up"
          actions={
            <>
              {retry(true)}
              <button type="button" className="button" onClick={onCopy}>
                Copy
              </button>
            </>
          }
        >
          <p>Run this once in a terminal, then try again.</p>
          <code>{PERMISSION_COMMAND}</code>
        </Notice>
      );
    case "no_address":
      return (
        <Notice title="Quota could not get a private address" actions={retry(true)}>
          <p>{problem.reason}</p>
        </Notice>
      );
  }
}

function Notice({
  title,
  children,
  actions,
}: {
  readonly title: string;
  readonly children: ReactNode;
  readonly actions: ReactNode;
}): JSX.Element {
  return (
    <div className="phone-notice" role="status">
      <strong>{title}</strong>
      {children}
      <div className="button-row">{actions}</div>
    </div>
  );
}
