/**
 * Tokens used, on the overview and on the phone page.
 *
 * Each source stands alone, with what it covers, who counted, and its days.
 * Two sources are never added up: one account's total already holds what a
 * computer's logs show of it. Nothing here is an allowance.
 */
import type { JSX, ReactNode } from "react";

import type { TokenReading } from "../../generated/bindings";
import {
  daysLine,
  describeSource,
  exactTokens,
  formatTokens,
  periodLabel,
  problemLine,
  scopeLabel,
  TOKEN_PARTS,
} from "../../shared/format/tokens";
import { ProviderMark } from "../../shared/ui/ProviderMark";

/** One source, with its account's name as this page may show it. */
export interface NamedReading {
  readonly reading: TokenReading;
  readonly label: string | null;
}

export function TokensUsed({
  sources,
  computer,
  now,
  onSettings,
  cursorPage,
}: {
  readonly sources: readonly NamedReading[];
  /** What this page calls the computer Quota runs on. */
  readonly computer: string;
  readonly now: number;
  /** Opens the token settings, where this page may. */
  readonly onSettings?: () => void;
  /** Cursor's own page, which has the counts Quota cannot read. */
  readonly cursorPage: ReactNode;
}): JSX.Element | null {
  if (sources.length === 0 && cursorPage === null && onSettings === undefined) {
    return null;
  }
  return (
    <section className="tokens-used" aria-labelledby="tokens-used">
      <div className="tokens-head">
        <h2 id="tokens-used">Tokens used</h2>
        {onSettings === undefined ? null : (
          <button type="button" onClick={onSettings}>
            Choose what is counted
          </button>
        )}
      </div>
      {sources.length === 0 ? null : (
        <div className="cards">
          {sources.map(({ reading, label }) => (
            <TokenCard
              key={reading.id}
              reading={reading}
              label={label}
              computer={computer}
              now={now}
            />
          ))}
        </div>
      )}
      {cursorPage === null ? null : <div className="tokens-link">{cursorPage}</div>}
    </section>
  );
}

function TokenCard({
  reading,
  label,
  computer,
  now,
}: NamedReading & {
  readonly computer: string;
  readonly now: number;
}): JSX.Element {
  const { name, mark, from } = describeSource(reading.source);
  const parts = TOKEN_PARTS.filter(
    ([part]) =>
      part === "total" || reading.periods.some(({ counts }) => counts[part] !== null),
  );
  const days = daysLine(reading, now);
  const problem = problemLine(reading, now);
  return (
    <article
      className="provider-card token-card"
      aria-label={`${name}${label === null ? "" : ` ${label}`} tokens`}
    >
      <div className="provider-head">
        <div className="identity">
          <ProviderMark providerId={mark} />
          <span className="provider-copy">
            <span className="provider-name">{name}</span>
            {label === null ? null : <span className="provider-meta">{label}</span>}
          </span>
        </div>
        <span className="token-scope">
          <span>{scopeLabel(reading.scope, computer)}</span>
          <span>{from}</span>
        </span>
      </div>
      <table>
        <thead>
          <tr>
            <td />
            {reading.periods.map(({ kind }) => (
              <th key={kind} scope="col">
                {periodLabel(kind, reading, now)}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {parts.map(([part, title]) => (
            <tr key={part} className={part}>
              <th scope="row">{title}</th>
              {reading.periods.map(({ kind, counts }) => (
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
      {days === null && problem === null ? null : (
        <p className="token-days">
          {problem === null ? null : <span className="problem">{problem}</span>}
          {days === null ? null : <span>{days}</span>}
        </p>
      )}
      {reading.models.length === 0 ? null : (
        <details>
          <summary>
            {reading.models.length === 1
              ? "1 model"
              : `${String(reading.models.length)} models`}
            {" in 30 days"}
          </summary>
          <dl>
            {reading.models.map(({ model, counts }) => (
              <div key={model}>
                <dt>{model}</dt>
                <dd title={exactTokens(counts.total)}>{formatTokens(counts.total)}</dd>
              </div>
            ))}
          </dl>
        </details>
      )}
    </article>
  );
}
