/** One account as a row of the page. A tap opens its details. */
import type { JSX } from "react";

import { ProviderMark } from "../shared/ui/ProviderMark";
import type { PhoneRow, RowLimit, ShortText } from "./rows";

export function AccountRow({
  row,
  style,
  off,
  onOpen,
}: {
  readonly row: PhoneRow;
  readonly style: "ring" | "bar";
  /** Whether the row is on another page. */
  readonly off: boolean;
  readonly onOpen: (id: string) => void;
}): JSX.Element {
  const { blocks, status, nickname } = row;
  const empty = blocks.length === 0;
  return (
    <button
      type="button"
      className={`row${empty ? " solo" : ""}${!empty && status !== null ? " dim" : ""}`}
      data-part="row"
      data-row={row.id}
      data-off={off ? "" : undefined}
      aria-label={`${row.words}. Details`}
      onClick={() => {
        onOpen(row.id);
      }}
    >
      <ProviderMark providerId={row.providerId} />
      <span className="name">
        <b data-part="whole">{row.name}</b>
        {nickname === null ? null : <small className="nickname">{nickname}</small>}
        {status === null || empty ? null : (
          <small className={status.tone}>{status.text}</small>
        )}
      </span>
      {empty ? (
        <span className={`instead ${status?.tone ?? ""}`}>
          {status === null
            ? "No limits reported"
            : status.text === "Reconnect"
              ? "Reconnect in Quota"
              : status.text}
        </span>
      ) : (
        <span className="blocks">
          {blocks.map(({ heading, limits }, index) => (
            <span className="block" key={`${String(index)} ${heading ?? ""}`}>
              {heading === null ? null : <span className="heading">{heading}</span>}
              {limits.map((limit) => (
                <Limit key={limit.id} limit={limit} ring={style === "ring"} />
              ))}
            </span>
          ))}
        </span>
      )}
    </button>
  );
}

function Limit({
  limit,
  ring,
}: {
  readonly limit: RowLimit;
  readonly ring: boolean;
}): JSX.Element {
  const { fraction, severity, tag, value, time, resets } = limit;
  const when =
    time === null ? null : (
      <span className="when">
        {resets ? <ResetIcon /> : null}
        <Short text={time} />
      </span>
    );
  if (ring) {
    return (
      <span className={`limit ringed ${severity}`} data-part="whole">
        <MiniRing fraction={fraction} />
        <span className="value">{value}</span>
        <span className="under" data-part="whole">
          <span>{tag}</span>
          {when}
        </span>
      </span>
    );
  }
  return (
    <span className={`limit barred ${severity}`} data-part="whole">
      <span className="tag">{tag}</span>
      <span className="value">{value}</span>
      <span className="end" data-part="whole">
        {when}
      </span>
      <span className="track">
        <span style={{ width: `${String((fraction ?? 0) * 100)}%` }} />
      </span>
    </span>
  );
}

/** Both lengths, of which the page's look shows one. */
function Short({ text }: { readonly text: ShortText }): JSX.Element {
  return (
    <>
      <span className="full">{text.full}</span>
      <span className="brief">{text.brief}</span>
    </>
  );
}

function MiniRing({ fraction }: { readonly fraction: number | null }): JSX.Element {
  return (
    <svg className="mini-ring" viewBox="0 0 28 28" fill="none" aria-hidden="true">
      <circle className="ring-track" cx="14" cy="14" r="11" />
      {fraction === null ? null : (
        <circle
          className="ring-arc"
          cx="14"
          cy="14"
          r="11"
          pathLength={100}
          strokeDasharray={`${String(fraction * 100)} 100`}
          transform="rotate(-90 14 14)"
        />
      )}
    </svg>
  );
}

/** Says that the time beside it is a reset. */
function ResetIcon(): JSX.Element {
  return (
    <svg className="reset" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M13.2 8.6A5.3 5.3 0 1 1 11.6 4.2M12 1.4v3.2H8.8" />
    </svg>
  );
}
