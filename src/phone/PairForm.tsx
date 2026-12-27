/** The one form on the page: the code that pairs this phone. */
import { useId, useState, type JSX } from "react";

import { sendCode, type PairingAnswer } from "./transport";

const CODE_DIGITS = 8;

const PROBLEMS: Record<Exclude<PairingAnswer, "paired">, string> = {
  wrong_code:
    "That code did not work. Check it, or show a new one in Quota on your computer.",
  refused: "Quota does not accept a code from this address.",
  silent: "Your computer did not answer. Check that it is on and Quota is running.",
};

export function PairForm({
  onPaired,
}: {
  readonly onPaired: () => Promise<void>;
}): JSX.Element {
  const id = useId();
  const [typed, setTyped] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const code = typed.replace(/\D/g, "");

  const pair = async (): Promise<void> => {
    setSending(true);
    setProblem(null);
    const answer = await sendCode(code);
    if (answer === "paired") {
      await onPaired();
      return;
    }
    setProblem(PROBLEMS[answer]);
    setTyped("");
    setSending(false);
  };

  return (
    <form
      className="pair"
      onSubmit={(event) => {
        event.preventDefault();
        pair().catch((error: unknown) => {
          console.error("pairing failed", error);
          setProblem(PROBLEMS.silent);
          setSending(false);
        });
      }}
    >
      <h2>Pair this phone</h2>
      <p>
        In Quota on your computer, open Settings, Phone, and choose Pair a phone. Then
        type the code it shows.
      </p>
      <label className="field-label" htmlFor={id}>
        Code
      </label>
      <input
        id={id}
        type="text"
        inputMode="numeric"
        autoComplete="one-time-code"
        // Room for the space the computer shows between the halves.
        maxLength={CODE_DIGITS + 1}
        value={typed}
        aria-invalid={problem !== null}
        aria-describedby={problem === null ? undefined : `${id}-problem`}
        onChange={(event) => {
          setTyped(event.currentTarget.value);
        }}
      />
      {problem === null ? null : (
        <p className="pair-problem" id={`${id}-problem`} role="alert">
          {problem}
        </p>
      )}
      <button
        type="submit"
        className="button primary full"
        disabled={sending || code.length !== CODE_DIGITS}
      >
        Pair
      </button>
    </form>
  );
}
