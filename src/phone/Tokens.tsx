/**
 * Tokens used: a line for each source, and every source in full on a tap.
 *
 * Each source keeps what it covers, who counted, and its days. Two sources are
 * never added up, because one account's total already holds what a computer's
 * logs show of it.
 */
import type { JSX } from "react";

import type { TokenPeriodKind, TokenReading } from "../generated/bindings";
import {
  daysLine,
  describeSource,
  exactTokens,
  formatTokens,
  periodLabel,
  problemLine,
  scopeLabel,
  TOKEN_PARTS,
} from "../shared/format/tokens";
import { Icon } from "../shared/ui/Icon";

const COMPUTER = "Your computer";

/** The periods the page itself has room for. The details have every one. */
const COLUMNS: readonly (readonly [TokenPeriodKind, string])[] = [
  ["day", "Day"],
  ["week", "7 days"],
  ["month", "30 days"],
];

/** The word beside a source whose last read had a problem. */
const PROBLEM_WORDS: Record<NonNullable<TokenReading["problem"]>, string> = {
  refused: "Refused",
  unavailable: "No answer",
  partial: "Incomplete",
};

interface TokenProps {
  readonly sources: readonly TokenReading[];
  /** Cursor's own page, which has the counts Quota cannot read. */
  readonly cursorPage: string | null;
}

/** The section on the page: a table, or one row while there is no room. */
export function TokensSection({
  sources,
  cursorPage,
  folded,
  onOpen,
}: TokenProps & {
  readonly folded: boolean;
  readonly onOpen: () => void;
}): JSX.Element | null {
  if (sources.length === 0 && cursorPage === null) return null;
  return (
    <section className="tokens" aria-label="Tokens used">
      <div data-part="tokens" data-off={folded ? "" : undefined}>
        <div className="sheet-like" data-part="table">
          <table>
            <thead>
              <tr>
                <th scope="col">
                  <button type="button" onClick={onOpen}>
                    Tokens used
                  </button>
                </th>
                {sources.length === 0
                  ? null
                  : COLUMNS.map(([kind, label]) => (
                      <th key={kind} scope="col">
                        {label}
                      </th>
                    ))}
              </tr>
            </thead>
            <tbody>
              {sources.map((reading) => (
                <SourceRow
                  key={reading.id}
                  reading={reading}
                  twin={isTwin(reading, sources)}
                />
              ))}
              {cursorPage === null ? null : (
                <tr>
                  <th scope="row">
                    <b>Cursor</b>
                  </th>
                  <td colSpan={COLUMNS.length}>
                    <a href={cursorPage} target="_blank" rel="noopener noreferrer">
                      Usage page
                    </a>
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>
      <div data-part="fold" data-off={folded ? undefined : ""}>
        <button type="button" className="sheet-like fold" onClick={onOpen}>
          <span className="pair-of">
            <b>Tokens used</b>
            <span>
              {sources.length === 0
                ? "Cursor"
                : `${String(sources.length)} ${sources.length === 1 ? "source" : "sources"}`}
            </span>
          </span>
          <em>Show</em>
        </button>
      </div>
    </section>
  );
}

/** Whether another source has the same name, so each needs its account's. */
function isTwin(reading: TokenReading, sources: readonly TokenReading[]): boolean {
  const { name } = describeSource(reading.source);
  return sources.filter(({ source }) => describeSource(source).name === name).length > 1;
}

function SourceRow({
  reading,
  twin,
}: {
  readonly reading: TokenReading;
  readonly twin: boolean;
}): JSX.Element {
  return (
    <tr>
      <th scope="row">
        <b>{describeSource(reading.source).name}</b>
        {twin && reading.name !== null ? <small>{reading.name}</small> : null}
        <small>{scopeLabel(reading.scope, COMPUTER)}</small>
        {reading.problem === null ? null : (
          <small className="warn">{PROBLEM_WORDS[reading.problem]}</small>
        )}
      </th>
      {COLUMNS.map(([kind]) => {
        const count =
          reading.periods.find((period) => period.kind === kind)?.counts.total ?? null;
        return (
          <td
            key={kind}
            title={exactTokens(count)}
            className={count === null ? "unknown" : undefined}
          >
            {formatTokens(count)}
          </td>
        );
      })}
    </tr>
  );
}

/** Every source with all its parts and periods. */
export function TokensInFull({
  sources,
  cursorPage,
  now,
}: TokenProps & { readonly now: number }): JSX.Element {
  return (
    <>
      {sources.map((reading) => (
        <Source key={reading.id} reading={reading} now={now} />
      ))}
      {cursorPage === null ? null : (
        <p className="cursor-page">
          <a href={cursorPage} target="_blank" rel="noopener noreferrer">
            See Cursor&apos;s tokens on its usage page
            <Icon name="external" />
          </a>
        </p>
      )}
    </>
  );
}

function Source({
  reading,
  now,
}: {
  readonly reading: TokenReading;
  readonly now: number;
}): JSX.Element {
  const { name, from } = describeSource(reading.source);
  const { periods } = reading;
  const rows = TOKEN_PARTS.filter(
    ([part]) => part === "total" || periods.some(({ counts }) => counts[part] !== null),
  );
  const days = daysLine(reading, now);
  const problem = problemLine(reading, now);
  const covers = `${scopeLabel(reading.scope, COMPUTER)}, ${from.replace(/^F/, "f")}`;
  return (
    <article
      className="source"
      aria-label={`${name}${reading.name === null ? "" : ` ${reading.name}`} tokens`}
    >
      <h3>
        {name}
        {reading.name === null ? null : <small>{reading.name}</small>}
        <small>{covers}</small>
      </h3>
      <table>
        <thead>
          <tr>
            <td />
            {periods.map(({ kind }) => (
              <th key={kind} scope="col">
                {periodLabel(kind, reading, now)}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map(([part, title]) => (
            <tr key={part} className={part}>
              <th scope="row">{title}</th>
              {periods.map(({ kind, counts }) => (
                <td
                  key={kind}
                  title={exactTokens(counts[part])}
                  className={counts[part] === null ? "unknown" : undefined}
                >
                  {formatTokens(counts[part])}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      {problem === null ? null : <p className="warn">{problem}</p>}
      {days === null ? null : <p>{days}</p>}
    </article>
  );
}
