/**
 * What stands under the Phone page switch while a phone is being paired: which
 * of the computer's addresses the phone will open, then that address as a QR
 * code beside its one-time code.
 */
import { useEffect, useRef, type JSX, type ReactNode } from "react";

import type {
  PhoneAddress,
  PhoneAddressKind,
  PhonePairingCode,
} from "../../../generated/bindings";
import { instantOf } from "../../../shared/format/duration";
import { QrCode } from "./QrCode";

const PLACES: Record<PhoneAddressKind, { readonly name: string; readonly for: string }> =
  {
    local_network: {
      name: "Local network",
      for: "For a phone on the same Wi-Fi. Not encrypted.",
    },
    tailscale_name: {
      name: "Tailscale name",
      for: "For a phone with Tailscale on, anywhere.",
    },
    tailscale_address: {
      name: "Tailscale address",
      for: "The same, if the name does not open.",
    },
    own: { name: "Your own address", for: "The one you entered below." },
  };

/** The question the QR code answers: where the phone will open the page. */
export function AddressChoice({
  addresses,
  picked,
  onPick,
}: {
  readonly addresses: readonly PhoneAddress[];
  readonly picked: PhoneAddress | null;
  readonly onPick: (address: PhoneAddress) => void;
}): JSX.Element {
  return (
    <fieldset className="phone-places">
      <legend>Where will your phone open the page?</legend>
      {addresses.map((address) => (
        <label key={address.url}>
          <input
            type="radio"
            name="phone-address"
            checked={address.url === picked?.url}
            onChange={() => {
              onPick(address);
            }}
          />
          <span>
            <strong>{PLACES[address.kind].name}</strong>
            <span className="phone-address">{address.url.replace(/\/$/, "")}</span>
            <span>{PLACES[address.kind].for}</span>
          </span>
        </label>
      ))}
    </fieldset>
  );
}

/** What to scan, and what to type there, while a phone may use the code. */
export function PairingCode({
  address,
  code,
  now,
  onCancel,
}: {
  readonly address: PhoneAddress;
  readonly code: PhonePairingCode;
  readonly now: number;
  readonly onCancel: () => void;
}): JSX.Element {
  const left = Math.max(
    1,
    // Not rounded up: the window's clock ticks, so it can trail the host's.
    Math.round(((instantOf(code.expires_at) ?? now) - now) / 60_000),
  );
  const shown = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // It opens under the question, below the edge of a window of usual height.
    shown.current?.scrollIntoView({ block: "nearest" });
  }, []);
  return (
    <div className="phone-pair" role="status" ref={shown}>
      <QrCode address={address.url} />
      <div className="phone-steps">
        <div>
          <strong>1. Scan this with your phone&apos;s camera</strong>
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

/** What keeps every phone from the page, in place of the question. */
export function Notice({
  title,
  children,
  onRetry,
}: {
  readonly title: string;
  readonly children: ReactNode;
  readonly onRetry: () => void;
}): JSX.Element {
  return (
    <div className="phone-notice" role="status">
      <strong>{title}</strong>
      <p>{children}</p>
      <button type="button" className="button" onClick={onRetry}>
        Try again
      </button>
    </div>
  );
}
