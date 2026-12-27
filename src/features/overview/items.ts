/**
 * The overview's list: accounts, with each group's keys gathered.
 *
 * It is a file of its own because the phone page draws the same list and must
 * not load the desktop overview, which talks to the host.
 */
import type { GroupSnapshot } from "../../generated/bindings";
import { groupById } from "../../shared/format/group";
import type { PlacedAccount } from "../../shared/state/order";

/** One entry of the list: an account on its own, or a group and its keys. */
export type OverviewItem =
  | { readonly kind: "account"; readonly entry: PlacedAccount }
  | {
      readonly kind: "group";
      readonly group: GroupSnapshot;
      readonly members: readonly PlacedAccount[];
    };

/**
 * The list, with each group's keys gathered where its first key falls.
 *
 * The rows keep their order: a group takes the place of its first row and
 * lists its keys in row order. A key whose group the snapshot does not list
 * stays a row of its own, so no account is ever dropped.
 */
export function overviewItems(
  rows: readonly PlacedAccount[],
  groups: readonly GroupSnapshot[],
): readonly OverviewItem[] {
  const items: OverviewItem[] = [];
  const placed = new Set<string>();
  for (const entry of rows) {
    const id = entry.account.group?.id;
    const group = id === undefined ? undefined : groupById(groups, id);
    if (group === undefined) {
      items.push({ kind: "account", entry });
      continue;
    }
    if (placed.has(group.id)) {
      continue;
    }
    placed.add(group.id);
    items.push({
      kind: "group",
      group,
      members: rows.filter((row) => row.account.group?.id === group.id),
    });
  }
  return items;
}
