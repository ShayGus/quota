/**
 * The phone page: the overview's cards, read-only, at phone width.
 *
 * Nothing here changes anything on the computer. What needs doing there, such
 * as a reconnect, is said on the card and done in Quota.
 */
import { useState, type JSX } from "react";

import { GroupCard } from "../features/overview/GroupCard";
import type { OverviewItem } from "../features/overview/items";
import { ProviderCard } from "../features/overview/ProviderCard";
import { TokensUsed } from "../features/tokens/TokensUsed";
import type { PhonePage } from "../generated/bindings";
import { formatAge } from "../shared/format/duration";
import { Icon, Logo } from "../shared/ui/Icon";
import { useNow } from "../shared/ui/useNow";
import { PairForm } from "./PairForm";
import { usePhonePage } from "./usePhonePage";
import { phoneView } from "./view";

export function PhoneApp(): JSX.Element {
  const { answer, read } = usePhonePage();
  return (
    <>
      <header className="phone-header">
        <Logo />
        <h1>Quota</h1>
      </header>
      <main>
        {answer === null ? null : answer.kind === "page" ? (
          <AccountUse
            page={answer.page}
            keptSince={answer.away ? answer.receivedAt : null}
          />
        ) : answer.kind === "unpaired" ? (
          <PairForm onPaired={read} />
        ) : answer.kind === "refused" ? (
          <Message
            title="Quota does not show this page to you"
            text="Scan the QR code in Quota on the computer, under Settings, Phone. A Tailscale limit saved there can also refuse you."
          />
        ) : (
          <Message
            title="Your computer did not answer"
            text="Check that it is on, that Quota is running, and that this phone is on the same network or on Tailscale."
          />
        )}
      </main>
    </>
  );
}

function Message({
  title,
  text,
}: {
  readonly title: string;
  readonly text: string;
}): JSX.Element {
  return (
    <div className="empty">
      <h2>{title}</h2>
      <p>{text}</p>
    </div>
  );
}

/** Every account's allowance, then the tokens used, apart from it. */
function AccountUse({
  page,
  keptSince,
}: {
  readonly page: PhonePage;
  readonly keptSince: number | null;
}): JSX.Element {
  const now = useNow();
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(new Set());
  const { items, usagePages } = phoneView(page, keptSince !== null);
  const toggle = (accountId: string): void => {
    const next = new Set(expanded);
    if (!next.delete(accountId)) {
      next.add(accountId);
    }
    setExpanded(next);
  };
  const card = (item: OverviewItem): JSX.Element =>
    item.kind === "group" ? (
      <GroupCard
        key={item.group.id}
        group={item.group}
        name={item.group.name}
        keys={item.members.map(({ account }) => ({ account, label: account.nickname }))}
        style={page.indicator_style}
        now={now}
        usagePage={usagePages.get(item.group.id) ?? null}
      />
    ) : (
      <ProviderCard
        key={item.entry.account.account_id}
        account={item.entry.account}
        label={item.entry.account.nickname}
        style={page.indicator_style}
        now={now}
        expanded={expanded.has(item.entry.account.account_id)}
        onExpand={toggle}
        usagePage={usagePages.get(item.entry.account.account_id) ?? null}
      />
    );
  const cursor = page.accounts.find(({ provider_id }) => provider_id === "cursor");
  return (
    <>
      <section aria-labelledby="account-use">
        <h2 id="account-use">Account use</h2>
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
        {items.length === 0 ? (
          <p className="phone-note">
            Add an account in Quota on your computer to see it here.
          </p>
        ) : (
          <div className="cards">{items.map(card)}</div>
        )}
      </section>
      <TokensUsed
        sources={page.tokens.map((reading) => ({ reading, label: reading.name }))}
        computer="Your computer"
        now={now}
        cursorPage={
          cursor?.usage_page == null ? null : (
            <a href={cursor.usage_page} target="_blank" rel="noopener noreferrer">
              See Cursor&apos;s tokens on its usage page
              <Icon name="external" />
            </a>
          )
        }
      />
    </>
  );
}
