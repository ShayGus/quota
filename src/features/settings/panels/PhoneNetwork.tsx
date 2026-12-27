/**
 * Who may reach the phone page and how, for the two setups most people never
 * see: a sign-in limit an earlier version saved, and an address or a port of
 * the person's own.
 */
import { useEffect, useId, useRef, useState, type JSX } from "react";

import type { PhonePageSettings } from "../../../generated/bindings";
import { Dialog } from "../../../shared/ui/Dialog";
import { SettingRow } from "../Primitives";

/** The sign-in limit an earlier version saved, and the one way to end it. */
export function LoginLimit({
  login,
  hidden,
  onRemove,
}: {
  readonly login: string;
  readonly hidden: boolean;
  readonly onRemove: () => void;
}): JSX.Element {
  const [asking, setAsking] = useState(false);
  return (
    <>
      <SettingRow
        label={`Limited to ${hidden ? "••••••••" : login}`}
        description="Set in an earlier version. Quota refuses every other Tailscale account."
        control={
          <button
            type="button"
            className="button"
            onClick={() => {
              setAsking(true);
            }}
          >
            Remove limit
          </button>
        }
      />
      {asking ? (
        <Dialog
          title="Remove this limit?"
          confirmLabel="Remove"
          onConfirm={onRemove}
          onClose={() => {
            setAsking(false);
          }}
        >
          <p>
            Any Tailscale account that reaches the page could then open it. A phone still
            needs a code from you.
          </p>
        </Dialog>
      ) : null}
    </>
  );
}

/** The ports the host takes; the lower ones need an administrator. */
const PORTS = { lowest: 1024, highest: 65_535 } as const;

/** An address the host cannot find by itself, and the port. */
export function OtherAddress({
  settings,
  problem,
  onSave,
}: {
  readonly settings: PhonePageSettings;
  readonly problem: string | null;
  readonly onSave: (typed: Pick<PhonePageSettings, "port" | "host_names">) => void;
}): JSX.Element {
  const id = useId();
  const [address, setAddress] = useState(settings.host_names.join(", "));
  const [port, setPort] = useState(String(settings.port));
  const [portRefused, setPortRefused] = useState(false);
  const shownProblem = portRefused
    ? `Use a port from ${String(PORTS.lowest)} to ${String(PORTS.highest)}.`
    : problem;
  const save = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    // The words push the button down, past the edge of a window of usual height.
    if (shownProblem !== null) {
      save.current?.scrollIntoView({ block: "nearest" });
    }
  }, [shownProblem]);
  return (
    <details className="phone-other">
      <summary>Use another address or port</summary>
      <p>For a VPN or proxy of your own. Quota then offers the address as a choice.</p>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          const typed = Number(port);
          const usable =
            /^\d+$/.test(port) && typed >= PORTS.lowest && typed <= PORTS.highest;
          setPortRefused(!usable);
          if (usable) {
            onSave({
              port: typed,
              host_names: address.split(/[\s,]+/).filter((name) => name !== ""),
            });
          }
        }}
      >
        <label className="field-label" htmlFor={`${id}-address`}>
          Address your phone opens
        </label>
        <input
          id={`${id}-address`}
          type="text"
          autoComplete="off"
          spellCheck={false}
          placeholder="https://quota.example.com"
          value={address}
          onChange={(event) => {
            setAddress(event.currentTarget.value);
          }}
        />
        <label className="field-label" htmlFor={`${id}-port`}>
          Port
        </label>
        <input
          id={`${id}-port`}
          className="phone-port"
          type="text"
          inputMode="numeric"
          autoComplete="off"
          value={port}
          aria-invalid={portRefused}
          onChange={(event) => {
            setPort(event.currentTarget.value.trim());
            setPortRefused(false);
          }}
        />
        {shownProblem === null ? null : (
          <p className="phone-problem" role="alert">
            {shownProblem}
          </p>
        )}
        <button type="submit" className="button" ref={save}>
          Save
        </button>
      </form>
    </details>
  );
}
