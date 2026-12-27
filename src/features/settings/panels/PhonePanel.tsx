/**
 * The phone page's settings.
 *
 * The page is off until the person turns it on. Quota serves it on this
 * computer only, so the panel asks for the address their private network gives
 * it, pairs a phone with a one-time code, and lists the paired phones. The
 * code is shown once, here, and disappears when a phone uses it.
 */
import { useEffect, useId, useState, type JSX } from "react";

import type {
  PairedPhone,
  PhonePageSettings,
  PhonePageStatus,
  PhonePairingCode,
  Preferences,
} from "../../../generated/bindings";
import { formatAge, instantOf } from "../../../shared/format/duration";
import { launch } from "../../../shared/ipc/report";
import { Dialog } from "../../../shared/ui/Dialog";
import { SettingRow, SettingsTitle, Switch } from "../Primitives";

/** How often the panel asks whether a phone has used the code on screen. */
export const PAIRING_POLL_MS = 2000;

/** What the panel may ask the host to do. */
export interface PhoneActions {
  readonly read: () => Promise<PhonePageStatus | null>;
  /** Answers the new status, or the words for why the settings were refused. */
  readonly save: (settings: PhonePageSettings) => Promise<PhonePageStatus | string>;
  readonly startPairing: () => Promise<PhonePairingCode | null>;
  readonly cancelPairing: () => Promise<boolean>;
  readonly remove: (phoneId: string) => Promise<PhonePageStatus | null>;
}

export function PhonePanel({
  preferences,
  actions,
  now,
}: {
  readonly preferences: Preferences;
  readonly actions: PhoneActions;
  readonly now: number;
}): JSX.Element {
  const [status, setStatus] = useState<PhonePageStatus | null>(null);
  const [code, setCode] = useState<PhonePairingCode | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [saves, setSaves] = useState(0);
  const shown = code !== null;

  useEffect(() => {
    let current = true;
    const read = (): void => {
      launch(
        actions.read().then((next) => {
          if (!current || next === null) {
            return;
          }
          setStatus(next);
          // The host forgets a code once it is used, spent, or too old.
          if (next.pairing_expires_at === null) {
            setCode(null);
          }
        }),
      );
    };
    read();
    const timer = shown ? window.setInterval(read, PAIRING_POLL_MS) : undefined;
    return () => {
      current = false;
      window.clearInterval(timer);
    };
  }, [actions, shown]);

  const save = (settings: PhonePageSettings): void => {
    setProblem(null);
    launch(
      actions.save(settings).then((answer) => {
        if (typeof answer === "string") {
          setProblem(answer);
          return;
        }
        // Saving withdraws a code still waiting.
        setCode(null);
        setStatus(answer);
        setSaves((count) => count + 1);
      }),
    );
  };

  return (
    <>
      <SettingsTitle
        title="Phone"
        intro="See your account use in your phone's browser, over your own private network."
      />
      {status === null ? null : (
        <>
          <SettingRow
            label="Phone page"
            description="A read-only page. Only the phones you pair can open it."
            control={
              <Switch
                checked={status.settings.enabled}
                label="Phone page"
                onChange={(enabled) => {
                  save({ ...status.settings, enabled });
                }}
              />
            }
          />
          {status.settings.enabled ? (
            <>
              {code === null ? (
                <ReachForm
                  // Every save shows what the host kept, even when cleaning up
                  // what was typed left the settings as they were.
                  key={saves}
                  settings={status.settings}
                  hideNames={preferences.privacy.alias_mode === "stable_aliases"}
                  problem={
                    problem ??
                    (status.state.kind === "failed" ? status.state.reason : null)
                  }
                  onSave={save}
                  onPair={
                    status.state.kind === "serving"
                      ? () => {
                          launch(actions.startPairing().then(setCode));
                        }
                      : null
                  }
                />
              ) : (
                <PairingCode
                  address={status.settings.host_names[0] ?? ""}
                  code={code}
                  now={now}
                  onCancel={() => {
                    setCode(null);
                    launch(actions.cancelPairing());
                  }}
                />
              )}
            </>
          ) : problem === null ? null : (
            <p className="phone-problem" role="alert">
              {problem}
            </p>
          )}
          <Phones
            phones={status.phones}
            now={now}
            onRemove={(phoneId) => {
              launch(
                actions.remove(phoneId).then((next) => {
                  if (next !== null) setStatus(next);
                }),
              );
            }}
          />
        </>
      )}
    </>
  );
}

/** The ports the host takes; the lower ones need an administrator. */
const PORTS = { lowest: 1024, highest: 65_535 } as const;

/**
 * Where the phone finds the page, and who else may not. A change is saved
 * before a phone is paired, so no code is given out under the old settings.
 */
function ReachForm({
  settings,
  hideNames,
  problem,
  onSave,
  onPair,
}: {
  readonly settings: PhonePageSettings;
  readonly hideNames: boolean;
  readonly problem: string | null;
  readonly onSave: (settings: PhonePageSettings) => void;
  /** Shows a code, or `null` while the page is not served. */
  readonly onPair: (() => void) | null;
}): JSX.Element {
  const id = useId();
  const [address, setAddress] = useState(settings.host_names.join(", "));
  const [login, setLogin] = useState(settings.tailscale_login ?? "");
  const [port, setPort] = useState(String(settings.port));
  const [portRefused, setPortRefused] = useState(false);
  const next: PhonePageSettings = {
    enabled: true,
    port: Number(port),
    host_names: address.split(/[\s,]+/).filter((name) => name !== ""),
    tailscale_login: login.trim() === "" ? null : login.trim(),
  };
  const changed = JSON.stringify(next) !== JSON.stringify(settings);
  const validPort =
    /^\d+$/.test(port) && next.port >= PORTS.lowest && next.port <= PORTS.highest;
  const shownProblem = portRefused
    ? `Use a port from ${String(PORTS.lowest)} to ${String(PORTS.highest)}.`
    : problem;
  return (
    <form
      className="phone-form"
      onSubmit={(event) => {
        event.preventDefault();
        setPortRefused(!validPort);
        if (validPort) onSave(next);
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
        placeholder="my-computer.example.ts.net"
        value={address}
        aria-describedby={`${id}-address-hint`}
        onChange={(event) => {
          setAddress(event.currentTarget.value);
        }}
      />
      <div className="form-hint" id={`${id}-address-hint`}>
        With Tailscale, run <code>tailscale serve --bg {settings.port}</code> and enter
        the address it prints. Do not use Tailscale Funnel: it is public.
      </div>
      <label className="field-label" htmlFor={`${id}-login`}>
        Only this Tailscale sign-in (optional)
      </label>
      <input
        id={`${id}-login`}
        type="text"
        className={hideNames ? "masked" : undefined}
        autoComplete="off"
        spellCheck={false}
        placeholder={hideNames ? undefined : "you@example.com"}
        value={login}
        aria-describedby={hideNames ? `${id}-login-hint` : undefined}
        onChange={(event) => {
          setLogin(event.currentTarget.value);
        }}
      />
      {hideNames ? (
        <div className="form-hint" id={`${id}-login-hint`}>
          Hidden while Hide account names is on.
        </div>
      ) : null}
      <details className="phone-port">
        <summary>Port</summary>
        <input
          type="text"
          inputMode="numeric"
          aria-label="Port"
          value={port}
          aria-invalid={portRefused}
          onChange={(event) => {
            setPort(event.currentTarget.value.trim());
            setPortRefused(false);
          }}
        />
      </details>
      {shownProblem === null ? null : (
        <p className="phone-problem" role="alert">
          {shownProblem}
        </p>
      )}
      {changed ? (
        <button type="submit" className="button primary">
          Save
        </button>
      ) : onPair === null ? null : (
        <button type="button" className="button" onClick={onPair}>
          Pair a phone
        </button>
      )}
    </form>
  );
}

/** The code, while a phone may use it. */
function PairingCode({
  address,
  code,
  now,
  onCancel,
}: {
  readonly address: string;
  readonly code: PhonePairingCode;
  readonly now: number;
  readonly onCancel: () => void;
}): JSX.Element {
  const left = Math.max(
    1,
    // Not rounded up: the window's clock ticks, so it can trail the host's.
    Math.round(((instantOf(code.expires_at) ?? now) - now) / 60_000),
  );
  return (
    <div className="phone-code" role="status">
      <p>
        On your phone, open <strong>https://{address}</strong> and type
      </p>
      <output aria-label="Pairing code">
        {code.code.slice(0, 4)} {code.code.slice(4)}
      </output>
      <p>
        Works once, for {left} more {left === 1 ? "minute" : "minutes"}.
      </p>
      <button type="button" className="button" onClick={onCancel}>
        Cancel
      </button>
    </div>
  );
}

/** The paired phones. Without any, there is nothing to say. */
function Phones({
  phones,
  now,
  onRemove,
}: {
  readonly phones: readonly PairedPhone[];
  readonly now: number;
  readonly onRemove: (phoneId: string) => void;
}): JSX.Element | null {
  const [removing, setRemoving] = useState<PairedPhone | null>(null);
  if (phones.length === 0) {
    return null;
  }
  return (
    <>
      <h4 className="phone-list-title">Paired phones</h4>
      {phones.map((phone) => {
        const seen = instantOf(phone.last_seen_at);
        return (
          <SettingRow
            key={phone.id}
            label={phone.label}
            description={`Last opened ${seen === null ? "at an unknown time" : formatAge(seen, now)}`}
            control={
              <button
                type="button"
                className="button"
                aria-label={`Remove ${phone.label}`}
                onClick={() => {
                  setRemoving(phone);
                }}
              >
                Remove
              </button>
            }
          />
        );
      })}
      {removing === null ? null : (
        <Dialog
          title={`Remove ${removing.label}?`}
          confirmLabel="Remove"
          onConfirm={() => {
            onRemove(removing.id);
          }}
          onClose={() => {
            setRemoving(null);
          }}
        >
          <p>
            It will no longer open the page. The last page it kept is deleted when it next
            reaches this computer.
          </p>
        </Dialog>
      )}
    </>
  );
}
