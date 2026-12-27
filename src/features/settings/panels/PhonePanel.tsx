/**
 * The phone page's settings.
 *
 * The page is off until the person turns it on. The panel then asks which of the
 * computer's addresses the phone will open. The first such pick lets the host
 * answer on every network; before it, only the computer itself reaches the
 * page. The picked address is shown as a QR code beside a one-time code, which
 * is shown once, here, and disappears when a phone uses it.
 */
import { useCallback, useEffect, useRef, useState, type JSX } from "react";

import type {
  PairedPhone,
  PhoneAddress,
  PhonePageSettings,
  PhonePageStatus,
  PhonePairingCode,
  Preferences,
} from "../../../generated/bindings";
import { formatAge, instantOf } from "../../../shared/format/duration";
import { launch } from "../../../shared/ipc/report";
import { Dialog } from "../../../shared/ui/Dialog";
import { SettingRow, SettingsTitle, Switch } from "../Primitives";
import { LoginLimit, OtherAddress } from "./PhoneNetwork";
import { AddressChoice, Notice, PairingCode } from "./PhonePairing";

/** How often the panel asks whether a phone has used the code on screen. */
export const PAIRING_POLL_MS = 2000;

/** What the panel may ask the host to do. */
export interface PhoneActions {
  readonly read: () => Promise<PhonePageStatus | null>;
  /** Answers the new status, or the words for why the settings were refused. */
  readonly save: (settings: PhonePageSettings) => Promise<PhonePageStatus | string>;
  readonly addresses: () => Promise<readonly PhoneAddress[] | null>;
  readonly startPairing: () => Promise<PhonePairingCode | null>;
  readonly cancelPairing: () => Promise<boolean>;
  readonly remove: (phoneId: string) => Promise<PhonePageStatus | null>;
  readonly removeLimit: () => Promise<PhonePageStatus | null>;
}

/** What stands between the switch and the paired phones. */
type Step =
  | { readonly kind: "idle" }
  | { readonly kind: "looking" }
  | {
      readonly kind: "asking";
      readonly addresses: readonly PhoneAddress[];
      readonly picked: PhoneAddress | null;
      readonly code: PhonePairingCode | null;
    };

const IDLE: Step = { kind: "idle" };

/** The step to go on from when what it waited for will not come. */
function retryable(step: Step): Step {
  if (step.kind === "looking") {
    return IDLE;
  }
  return step.kind === "asking" && step.code === null ? { ...step, picked: null } : step;
}

interface Refusal {
  readonly by: "switch" | "form";
  readonly reason: string;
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
  const [step, setStep] = useState<Step>(IDLE);
  /** Why a save was refused, said beside the control that asked for it. */
  const [refused, setRefused] = useState<Refusal | null>(null);
  const [saves, setSaves] = useState(0);
  /** Counts what the person started, so an answer to something older is dropped. */
  const attempt = useRef(0);
  /** One save at a time: each starts from the settings the last one left. */
  const saving = useRef(false);
  const shown = step.kind === "asking" && step.code !== null;

  const receive = useCallback((asked: number, next: PhonePageStatus | null): void => {
    if (next === null || asked !== attempt.current) {
      return;
    }
    setStatus(next);
    // The host forgets a code once it is used, spent, or too old.
    if (next.pairing_expires_at === null) {
      setStep((current) =>
        current.kind === "asking" && current.code !== null ? IDLE : current,
      );
    }
  }, []);

  useEffect(() => {
    const read = (): void => {
      const asked = attempt.current;
      launch(
        actions.read().then((next) => {
          receive(asked, next);
        }),
      );
    };
    read();
    const timer = shown ? window.setInterval(read, PAIRING_POLL_MS) : undefined;
    return () => {
      window.clearInterval(timer);
    };
  }, [actions, receive, shown]);

  const ask = async (): Promise<void> => {
    const mine = ++attempt.current;
    setStep({ kind: "looking" });
    const addresses = await actions.addresses();
    if (mine === attempt.current) {
      setStep(
        addresses === null
          ? IDLE
          : { kind: "asking", addresses, picked: null, code: null },
      );
    }
  };

  /** Saves, and answers the new status, or `null` after saying why it was not. */
  const store = async (
    settings: PhonePageSettings,
    by: Refusal["by"],
  ): Promise<PhonePageStatus | null> => {
    const mine = ++attempt.current;
    saving.current = true;
    setRefused(null);
    const answer = await actions.save(settings).finally(() => {
      saving.current = false;
    });
    if (typeof answer === "string") {
      setRefused({ by, reason: answer });
      // The save dropped the answer a step was waiting for.
      if (mine === attempt.current) {
        setStep(retryable);
      }
      return null;
    }
    setStatus(answer);
    setSaves((count) => count + 1);
    return answer;
  };

  const pick = async (
    address: PhoneAddress,
    settings: PhonePageSettings,
  ): Promise<void> => {
    if (step.kind !== "asking" || saving.current) {
      return;
    }
    const opens = address.kind !== "own" && !settings.every_network;
    // Opening the page to more networks withdraws a code still waiting.
    setStep({ ...step, picked: address, code: opens ? null : step.code });
    if (opens) {
      const opened = await store({ ...settings, every_network: true }, "switch");
      if (opened?.state.kind !== "serving") {
        return;
      }
    } else if (step.picked !== null) {
      // The code says nothing about the address, so another pick keeps it.
      return;
    }
    const mine = ++attempt.current;
    const code = await actions.startPairing();
    if (mine === attempt.current) {
      setStep((current) =>
        current.kind !== "asking"
          ? current
          : { ...current, code, picked: code === null ? null : current.picked },
      );
    }
  };

  const save = async (settings: PhonePageSettings, by: Refusal["by"]): Promise<void> => {
    if (saving.current) {
      return;
    }
    const answer = await store(settings, by);
    if (answer === null) {
      return;
    }
    attempt.current += 1;
    // Saving withdraws a code still waiting.
    setStep(IDLE);
    if (answer.state.kind === "serving") {
      await ask();
    }
  };

  const cancel = (): void => {
    attempt.current += 1;
    setStep(IDLE);
    launch(actions.cancelPairing());
  };

  const keep = (answer: Promise<PhonePageStatus | null>): void => {
    launch(
      answer.then((next) => {
        if (next !== null) setStatus(next);
      }),
    );
  };

  const settings = status?.settings;
  const on = settings?.enabled === true;
  const limited = status !== null && status.tailscale_login !== null;

  return (
    <>
      <SettingsTitle
        title="Phone"
        intro="See your account use in your phone's browser, over your own private network."
      />
      {status === null || settings === undefined ? null : (
        <>
          <SettingRow
            label="Phone page"
            description="A read-only page for your phone's browser. Only the phones you pair can see your accounts."
            control={
              <Switch
                checked={on}
                label="Phone page"
                onChange={(enabled) => {
                  launch(save({ ...settings, enabled }, "switch"));
                }}
              />
            }
          />
          {on && status.tailscale_login !== null ? (
            <LoginLimit
              login={status.tailscale_login}
              hidden={preferences.privacy.alias_mode === "stable_aliases"}
              onRemove={() => {
                // The addresses on screen leave out those the limit rules out.
                cancel();
                keep(actions.removeLimit());
              }}
            />
          ) : null}
          {refused?.by === "switch" ? (
            <p className="phone-problem" role="alert">
              {refused.reason}
            </p>
          ) : null}
          {!on ? null : status.state.kind === "failed" ? (
            <Notice
              title="Quota could not open the page"
              onRetry={() => {
                launch(save(settings, "switch"));
              }}
            >
              {status.state.reason}
            </Notice>
          ) : step.kind === "looking" ? (
            <p className="phone-looking" role="status">
              Finding this computer&apos;s addresses
            </p>
          ) : step.kind === "idle" ? (
            <div className="phone-idle">
              <button
                type="button"
                className="button"
                onClick={() => {
                  launch(ask());
                }}
              >
                Pair a phone
              </button>
            </div>
          ) : step.addresses.length === 0 ? (
            <Notice
              title={
                limited
                  ? "The limit needs your own address"
                  : "This computer is not on a network"
              }
              onRetry={() => {
                launch(ask());
              }}
            >
              {limited
                ? "Only Tailscale Serve on this computer tells Quota who is asking. Enter the address it gives the page under Use another address or port, or remove the limit."
                : "Connect it to Wi-Fi, a cable or Tailscale, then try again."}
            </Notice>
          ) : (
            <>
              <AddressChoice
                addresses={step.addresses}
                picked={step.picked}
                open={settings.every_network}
                limited={limited}
                onPick={(address) => {
                  launch(pick(address, settings));
                }}
              />
              {step.picked === null || step.code === null ? null : (
                <PairingCode
                  address={step.picked}
                  code={step.code}
                  now={now}
                  onCancel={cancel}
                />
              )}
            </>
          )}
          <Phones
            phones={status.phones}
            now={now}
            onRemove={(phoneId) => {
              keep(actions.remove(phoneId));
            }}
          />
          {on ? (
            <OtherAddress
              // Every save shows what the host kept, and so does a port the
              // host moved to by itself.
              key={`${String(saves)}:${String(settings.port)}`}
              settings={settings}
              problem={refused?.by === "form" ? refused.reason : null}
              onSave={(next) => {
                launch(save(next, "form"));
              }}
            />
          ) : null}
        </>
      )}
    </>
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
            It will no longer open the page. If it kept the last page, that is deleted
            when it next reaches this computer.
          </p>
        </Dialog>
      )}
    </>
  );
}
