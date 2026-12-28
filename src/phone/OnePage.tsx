/**
 * Every account and token count on one screen, read-only.
 *
 * What does not fit is never dropped in silence: the token counts fold into a
 * row that opens them, and accounts move to a next page behind a row that says
 * how many there are and how low the lowest is. `fit` decides which.
 */
import { useRef, useState, type JSX, type ReactNode } from "react";

import type { PhonePage } from "../generated/bindings";
import { formatAge, instantOf } from "../shared/format/duration";
import { Icon, Logo } from "../shared/ui/Icon";
import { useNow } from "../shared/ui/useNow";
import { AccountRow } from "./AccountRow";
import { Details } from "./Details";
import { useFit } from "./fit";
import { lowestOf, phoneRows, type PhoneRow } from "./rows";
import { Sheet } from "./Sheet";
import { TokensInFull, TokensSection } from "./Tokens";
import { phoneView } from "./view";

/** What a tap opened: an account's or a group's row, or the token counts. */
type Opened = { readonly row: string } | "tokens" | null;

export function OnePage({
  page,
  keptSince,
}: {
  readonly page: PhonePage;
  /** When the computer sent the page, once it stopped answering. */
  readonly keptSince: number | null;
}): JSX.Element {
  const now = useNow();
  const frame = useRef<HTMLDivElement | null>(null);
  const [wanted, setWanted] = useState(0);
  const [opened, setOpened] = useState<Opened>(null);
  const { items, usagePages } = phoneView(page, keptSince !== null);
  const rows = phoneRows(items, now);
  const { look, brief, folded, starts } = useFit(frame);

  // A larger screen, or fewer accounts, can leave fewer pages than before.
  const current = Math.min(wanted, starts.length - 1);
  const from = starts[current] ?? 0;
  const to = starts[current + 1] ?? rows.length;
  const cursor = page.accounts.find(({ provider_id }) => provider_id === "cursor");
  const tokens = { sources: page.tokens, cursorPage: cursor?.usage_page ?? null };
  const open =
    opened === null || opened === "tokens"
      ? undefined
      : rows.find(({ id }) => id === opened.row);
  const close = (): void => {
    setOpened(null);
  };
  const updated = page.accounts.reduce<number | null>((latest, account) => {
    const at = instantOf(account.last_success_at);
    return at === null || (latest !== null && latest >= at) ? latest : at;
  }, null);

  return (
    <>
      <div
        ref={frame}
        className="frame"
        data-look={look}
        data-times={brief ? "brief" : "full"}
      >
        <div data-part="top">
          <header className="phone-header">
            <Logo />
            <h1>Quota</h1>
            {updated === null || keptSince !== null ? null : (
              <span>Updated {formatAge(updated, now)}</span>
            )}
          </header>
          {keptSince === null ? null : (
            <div className="banner" role="status">
              <Icon name="clock" />
              <div>
                Your computer is not answering. This page is from{" "}
                {formatAge(keptSince, now)}.
              </div>
            </div>
          )}
          {page.monitoring_paused ? (
            <div className="banner neutral">
              <Icon name="pause" />
              <div>Monitoring is paused. Values are last known.</div>
            </div>
          ) : null}
        </div>
        <main>
          <section className="accounts" aria-label="Account use">
            {rows.length === 0 ? (
              <p className="phone-note">
                {page.accounts.length === 0
                  ? "Add an account in Quota on your computer to see it here."
                  : "No limits reported"}
              </p>
            ) : null}
            {rows.map((row, index) => (
              <AccountRow
                key={row.id}
                row={row}
                style={page.indicator_style}
                off={index < from || index >= to}
                onOpen={(id) => {
                  setOpened({ row: id });
                }}
              />
            ))}
            <MoreRows
              rows={rows}
              from={from}
              to={to}
              onPress={() => {
                setWanted((current + 1) % starts.length);
              }}
            />
          </section>
          <TokensSection
            {...tokens}
            folded={folded}
            onOpen={() => {
              setOpened("tokens");
            }}
          />
        </main>
      </div>
      {open === undefined ? null : (
        <Details
          item={open.item}
          now={now}
          usagePage={usagePages.get(open.id) ?? null}
          onClose={close}
        />
      )}
      {opened === "tokens" ? (
        <Sheet title="Tokens used" onClose={close}>
          <TokensInFull {...tokens} now={now} />
        </Sheet>
      ) : null}
    </>
  );
}

/**
 * The row that says what is on the other pages, and turns to the next one.
 *
 * While the page is measured, its two longest wordings stand in for it, so
 * the room kept for it is enough on every page.
 */
function MoreRows({
  rows,
  from,
  to,
  onPress,
}: {
  readonly rows: readonly PhoneRow[];
  readonly from: number;
  readonly to: number;
  readonly onPress: () => void;
}): JSX.Element {
  const total = rows.length;
  const rest = rows.filter((_row, index) => index < from || index >= to);
  const lowest = lowestOf(rest);
  const tone =
    lowest === null || lowest.percent > 20 ? "" : lowest.percent > 10 ? "warn" : "danger";
  const range =
    from + 1 === to
      ? `${String(to)} of ${String(total)} accounts`
      : `${String(from + 1)}–${String(to)} of ${String(total)} accounts`;
  return (
    <>
      <MoreText
        title={`${String(total)} more accounts`}
        note="lowest 99.9% left"
        action="Show"
      />
      <MoreText
        title={`${String(total)}–${String(total)} of ${String(total)} accounts`}
        action="Back to the first"
      />
      {rest.length === 0 ? null : (
        <button type="button" className="more" onClick={onPress}>
          {from === 0 ? (
            <MoreWords
              title={`${String(rest.length)} more ${rest.length === 1 ? "account" : "accounts"}`}
              note={
                lowest === null ? null : (
                  <span className={tone}>lowest {lowest.text} left</span>
                )
              }
              action="Show"
            />
          ) : (
            <MoreWords title={range} action={to < total ? "Next" : "Back to the first"} />
          )}
        </button>
      )}
    </>
  );
}

interface MoreProps {
  readonly title: string;
  readonly note?: ReactNode;
  readonly action: string;
}

/** A stand-in for the row, seen only by the measurement. */
function MoreText({ note, ...words }: MoreProps): JSX.Element {
  return (
    <div className="more stand-in" data-part="more" aria-hidden="true">
      <MoreWords {...words} note={note === undefined ? null : <span>{note}</span>} />
    </div>
  );
}

function MoreWords({ title, note = null, action }: MoreProps): JSX.Element {
  return (
    <>
      <span className="pair-of">
        <b>{title}</b>
        {note}
      </span>
      <em>{action}</em>
    </>
  );
}
