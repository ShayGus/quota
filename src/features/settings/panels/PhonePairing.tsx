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
      for: "For a phone on the same network. Not encrypted.",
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

/** What to call an address: with its connection, when several are alike. */
function nameOf(address: PhoneAddress, all: readonly PhoneAddress[]): string {
  const { name } = PLACES[address.kind];
  const alike = all.filter(({ kind }) => kind === address.kind).length > 1;
  return alike && address.connection !== null ? `${name} (${address.connection})` : name;
}

/**
 * The question the QR code answers: where the phone will open the page. It also
 * says what the answer does to who can reach the page: the first one opens it,
 * and none of them limits it, which a list of networks could suggest.
 */
export function AddressChoice({
  addresses,
  picked,
  open,
  limited,
  onPick,
}: {
  readonly addresses: readonly PhoneAddress[];
  readonly picked: PhoneAddress | null;
  /** Whether a pick has already opened the page to other networks. */
  readonly open: boolean;
  /** Whether a saved limit admits one Tailscale account alone. */
  readonly limited: boolean;
  readonly onPick: (address: PhoneAddress) => void;
}): JSX.Element {
  return (
    <fieldset className="phone-places">
      <legend>Where will your phone open the page?</legend>
      {addresses.every(({ kind }) => kind === "own") ? null : (
        <p>
          {open
            ? "The page answers on every private network this computer is on, and on Tailscale. Your pick only sets the address in the QR code."
            : "Only this computer can open the page now. Picking one of its addresses opens the page to every private network it is on, and to Tailscale. The QR code holds the address you pick."}
        </p>
      )}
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
            <strong>{nameOf(address, addresses)}</strong>
            <span className="phone-address">{address.url.replace(/\/$/, "")}</span>
            <span>
              {address.kind === "own" && limited
                ? "Opens only through Tailscale Serve on this computer, for the account above."
                : PLACES[address.kind].for}
            </span>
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
