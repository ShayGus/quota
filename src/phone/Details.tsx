/** One account in full: every limit, its reset, and what its state means. */
import type { JSX } from "react";

import type { AccountSnapshot, QuotaWindow } from "../generated/bindings";
import { groupStatus, keyReading, type GroupKey } from "../features/overview/GroupCard";
import type { OverviewItem } from "../features/overview/items";
import { cardNote, checkedLine, StatusBadge } from "../features/overview/ProviderCard";
import {
  cardWindows,
  extraLabel,
  resetLine,
  viewCaption,
  viewKnown,
  viewSeverity,
  viewValue,
  windowLabel,
  windowView,
} from "../features/overview/reading";
import { statusOf } from "../features/overview/status";
import { isPrepaidBalance, runwayLine } from "../shared/format/balance";
import { groupSpendLine } from "../shared/format/group";
import { providerLabel } from "../shared/format/provider";
import { ProviderMark } from "../shared/ui/ProviderMark";
import { groupKeys, isKeyReported, isReported, totalOf } from "./rows";
import { Sheet } from "./Sheet";
import { UsageLink } from "./UsageLink";

export function Details({
  item,
  now,
  usagePage,
  onClose,
}: {
  readonly item: OverviewItem;
  readonly now: number;
  readonly usagePage: string | null;
  readonly onClose: () => void;
}): JSX.Element {
  const keys = item.kind === "group" ? groupKeys(item) : [];
  const account = item.kind === "group" ? totalOf(keys) : item.entry.account;
  const provider = providerLabel(
    item.kind === "group" ? item.group.provider_id : item.entry.account.provider_id,
  );
  const own = item.kind === "group" ? item.group.name : item.entry.account.nickname;
  const status =
    account === undefined
      ? null
      : item.kind === "group"
        ? groupStatus(account, keys, now)
        : statusOf(account, now);
  const shown = keys.filter(({ account: key }) => key.group?.key_shown !== false);
  const reported = shown.filter((key) => isKeyReported(key, now));
  const spend =
    item.kind === "group" && item.group.spend_shown ? groupSpendLine(item.group) : null;
  return (
    <Sheet
      title={`${provider} ${own}`}
      head={
        <>
          <ProviderMark
            providerId={
              item.kind === "group"
                ? item.group.provider_id
                : item.entry.account.provider_id
            }
          />
          <span className="who" aria-hidden="true">
            <b>{provider}</b>
            <small>
              {own}
              {item.kind === "group"
                ? keyCount(item.group.account_ids.length, keys.length - shown.length)
                : null}
            </small>
          </span>
          {status === null ? null : <StatusBadge status={status} />}
        </>
      }
      foot={
        <>
          <span>
            {account === undefined ? "Not checked yet" : checkedLine(account, now)}
          </span>
          {usagePage === null ? null : (
            <UsageLink href={usagePage} subject={`${provider} ${own}`} />
          )}
        </>
      }
      onClose={onClose}
    >
      {account === undefined ? null : (
        <Readings account={account} now={now} quiet={item.kind === "group"} />
      )}
      {spend === null ? null : <p>{spend}</p>}
      {reported.length === 0 ? null : (
        <>
          <h3>{reported.length === 1 ? "Key" : "Keys"}, spend limit</h3>
          <dl>
            {reported.map((key) => (
              <KeyLine key={key.account.account_id} item={key} now={now} />
            ))}
          </dl>
        </>
      )}
    </Sheet>
  );
}

function keyCount(count: number, hidden: number): string {
  return ` · ${String(count)} ${count === 1 ? "key" : "keys"}${
    hidden === 0 ? "" : ` · ${String(hidden)} hidden`
  }`;
}

/** The account's limits, or why there are none to show. */
function Readings({
  account,
  now,
  quiet,
}: {
  readonly account: AccountSnapshot;
  readonly now: number;
  /** Whether an account without limits needs no words, as a group's. */
  readonly quiet: boolean;
}): JSX.Element | null {
  if (!account.monitoring_enabled) {
    return <p>This account is still saved. Its quota monitoring is turned off.</p>;
  }
  if (
    account.connection_state === "reauthentication_required" ||
    account.connection_state === "disconnected"
  ) {
    return (
      <p>
        No current reading is available. Reconnect in Quota on your computer to resume
        checks.
      </p>
    );
  }
  const windows = cardWindows(account);
  const main = windows.main.filter((window) => isReported(account, window, now));
  const extra = windows.extra.filter((window) => isReported(account, window, now));
  const note = cardNote(account, main);
  return (
    <>
      {main.length + extra.length > 0 ? (
        <dl>
          {main.map((window) => (
            <LimitLine
              key={window.id}
              account={account}
              window={window}
              label={windowLabel(window)}
              now={now}
            />
          ))}
          {extra.map((window) => (
            <LimitLine
              key={window.id}
              account={account}
              window={window}
              label={extraLabel(window)}
              now={now}
            />
          ))}
        </dl>
      ) : quiet ? null : (
        <p>This account reports no allowance windows yet.</p>
      )}
      {note === null ? null : <p className={note.tone}>{note.text}</p>}
    </>
  );
}

function LimitLine({
  account,
  window,
  label,
  now,
}: {
  readonly account: AccountSnapshot;
  readonly window: QuotaWindow;
  readonly label: string;
  readonly now: number;
}): JSX.Element {
  const view = windowView(account, window, now);
  const value = viewValue(view, window);
  const { kind } = window.measurement;
  // A count may be what was used, so only a share or money is called left.
  const left = viewKnown(view) && (value.endsWith("%") || kind === "money");
  const caption = viewCaption(view, window);
  const reset = resetLine(view, window, now, account.balance);
  const runway =
    view === "current" && isPrepaidBalance(window) && account.balance !== null
      ? runwayLine(account.balance)
      : null;
  return (
    <div>
      <dt>{label}</dt>
      <dd className={viewSeverity(view, window)}>
        {value}
        {left ? " left" : null}
        {caption === "" || caption === value.toLowerCase() ? null : (
          <small> {caption}</small>
        )}
      </dd>
      <dd className="line">
        {reset.lead}
        {reset.time === null ? null : ` ${reset.time}`}
      </dd>
      {runway === null ? null : <dd className="line">{runway}</dd>}
    </div>
  );
}

function KeyLine({
  item: { account, label },
  now,
}: {
  readonly item: GroupKey;
  readonly now: number;
}): JSX.Element {
  const reading = keyReading(account, now);
  return (
    <div>
      <dt>{label}</dt>
      <dd className={reading.severity}>
        {reading.value}
        {reading.fraction === null ? null : " left"}
        {reading.caption === "" ? null : <small> {reading.caption}</small>}
      </dd>
      <dd className={`line${reading.problem ? " warn" : ""}`}>{reading.line}</dd>
    </div>
  );
}
