/**
 * The phone page's settings.
 *
 * The page is off until the person turns it on. The panel then asks which of the
 * computer's addresses the phone will open. The first such pick lets the host
 * answer on every network; before it, only the computer itself reaches the
 * page. An address the page answers at is shown as a QR code beside a one-time
 * code, which is shown once, here, and disappears when a phone uses it.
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
  /** Whether the page answers at one of those addresses now. */
  readonly answers: (address: PhoneAddress) => Promise<boolean>;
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
      /** Whether the page was seen to answer at the picked address. */
      readonly answers: boolean;
      readonly code: PhonePairingCode | null;
    }
  | { readonly kind: "silent" };

const IDLE: Step = { kind: "idle" };

/** The step to go on from when what it waited for will not come. */
function retryable(step: Step): Step {
  if (step.kind === "looking") {
    return IDLE;
  }
  return step.kind === "asking" && (step.code === null || !step.answers)
    ? { ...step, picked: null }
    : step;
}

/** What one control changes. The rest stays as the last save left it. */
type Change = Partial<PhonePageSettings>;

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
  const saved = useRef<PhonePageSettings | null>(null);
  /** What the person asked for during a save, to be saved after it. */
  const waiting = useRef<{ change: Change; by: Refusal["by"] } | null>(null);
  /** The latest pick, which a save that opens the page goes on with. */
  const latestPick = useRef<PhoneAddress | null>(null);
  const shown = step.kind === "asking" && step.code !== null;

  const take = useCallback((next: PhonePageStatus): void => {
    saved.current = next.settings;
    setStatus(next);
  }, []);

  const receive = useCallback(
    (asked: number, next: PhonePageStatus | null): void => {
      if (next === null || asked !== attempt.current) {
        return;
      }
      take(next);
      // The host forgets a code once it is used, spent, or too old.
      if (next.pairing_expires_at === null) {
        setStep((current) =>
          current.kind === "asking" && current.code !== null ? IDLE : current,
        );
      }
    },
    [take],
  );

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
          : { kind: "asking", addresses, picked: null, answers: false, code: null },
      );
    }
  };

  /** Saves, and answers the new status, or `null` after saying why it was not. */
  const store = async (
    change: Change,
    by: Refusal["by"],
  ): Promise<PhonePageStatus | null> => {
    if (saved.current === null) {
      return null;
    }
    const mine = ++attempt.current;
    saving.current = true;
    setRefused(null);
    const answer = await actions.save({ ...saved.current, ...change }).finally(() => {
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
    take(answer);
    setSaves((count) => count + 1);
    return answer;
  };

  /** Starts the save that waited for the last one, if there is one. */
  const saveWaiting = (): boolean => {
    const next = waiting.current;
    waiting.current = null;
    if (next !== null) {
      launch(save(next.change, next.by));
    }
    return next !== null;
  };

  const pick = async (address: PhoneAddress): Promise<void> => {
    if (step.kind !== "asking") {
      return;
    }
    latestPick.current = address;
    const opens = address.kind !== "own" && saved.current?.every_network === false;
    // Opening the page to more networks withdraws a code still waiting.
    let code = opens ? null : step.code;
    setStep({ ...step, picked: address, answers: false, code });
    if (saving.current) {
      return;
    }
    if (opens) {
      const opened = await store({ every_network: true }, "switch");
      if (saveWaiting() || opened?.state.kind !== "serving") {
        return;
      }
    }
    const mine = ++attempt.current;
    const answers = await actions.answers(latestPick.current);
    if (mine !== attempt.current) {
      return;
    }
    if (!answers) {
      setStep({ kind: "silent" });
      launch(actions.cancelPairing());
      return;
    }
    // The code says nothing about the address, so another pick keeps it.
    code ??= await actions.startPairing();
    if (mine === attempt.current) {
      setStep((current) =>
        current.kind !== "asking"
          ? current
          : {
              ...current,
              answers,
              code,
              picked: code === null ? null : current.picked,
            },
      );
    }
  };

  const save = async (change: Change, by: Refusal["by"]): Promise<void> => {
    if (saving.current) {
      waiting.current = { change: { ...waiting.current?.change, ...change }, by };
      return;
    }
    const answer = await store(change, by);
    if (saveWaiting() || answer === null) {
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
        if (next !== null) take(next);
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
                  launch(save({ enabled }, "switch"));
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
                launch(save({}, "switch"));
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
          ) : step.kind === "silent" ? (
            <Notice
              title="Quota does not answer at this address"
              onRetry={() => {
                launch(ask());
              }}
            >
              This computer may have left that network. Try again to see its addresses
              now.
            </Notice>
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
                  launch(pick(address));
                }}
              />
              {step.picked === null || step.code === null || !step.answers ? null : (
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
