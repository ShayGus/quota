/**
 * The mini widget.
 *
 * These tests hold the approved canvas to what the widget draws: one ring per
 * period with the shortest outside, so a lone ring is the outer one; the
 * number under the rings named after its ring; money as money, never a
 * share; a compact list with one row per account; and a corner button that
 * switches back to the full window. Pointing at a tile
 * only shows its peek line, a still click opens its details drawer, and a
 * press that moves 4 px drags the window instead.
 */
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { CompactList } from "../src/features/widget/CompactList";
import { widgetAccounts } from "../src/features/widget/model";
import { RingStrip } from "../src/features/widget/RingStrip";
import { Widget } from "../src/features/widget/Widget";
import type { AccountSnapshot, Measurement } from "../src/generated/bindings";
import { initialRendererState, type RendererState } from "../src/shared/state/types";
import {
  account,
  NOW,
  percent,
  preferences,
  snapshot,
  unavailable,
  window as quotaWindow,
} from "./fixtures";

const findListeners = vi.hoisted(() => new Set<() => void>());

const ipc = vi.hoisted(() => ({
  fitWidget: vi.fn((contentHeight: number, direction: string) =>
    Promise.resolve({
      height: contentHeight,
      direction,
      room_above: 800,
      room_below: 800,
    }),
  ),
  dragWidget: vi.fn(() => Promise.resolve()),
  setContentWidth: vi.fn(),
  showWidgetHalo: vi.fn(() => Promise.resolve()),
  listenForFind: vi.fn((flash: () => void) => {
    findListeners.add(flash);
    return Promise.resolve(() => {
      findListeners.delete(flash);
    });
  }),
}));
vi.mock("../src/shared/ipc/widget", () => ipc);

/** A money reading, in cents. */
function money(remaining: number, limit: number | null = null): Measurement {
  return {
    kind: "money",
    value: {
      currency: "USD",
      scale: 2,
      used_minor_units: limit === null ? null : limit - remaining,
      remaining_minor_units: remaining,
      limit_minor_units: limit,
    },
  };
}

const kimi = account(
  "kimi",
  "kimi",
  1,
  [
    quotaWindow("k5", "session", percent(8)),
    quotaWindow("kw", "weekly", percent(52)),
    quotaWindow("km", "monthly", percent(77)),
  ],
  { rank: 8 },
);
const claude = account(
  "claude",
  "claude",
  2,
  [
    quotaWindow("c5", "session", percent(41)),
    quotaWindow("cw", "weekly", percent(66)),
    quotaWindow("cf", "weekly", percent(30), { resource: "fable", label: "Fable" }),
  ],
  { rank: 30 },
);
const cursor = account(
  "cursor",
  "cursor",
  3,
  [
    quotaWindow("ca", "monthly", percent(70), {
      resource: "cursor-models",
      label: "Cursor models",
    }),
    quotaWindow("co", "monthly", percent(48), {
      resource: "other-models",
      label: "Other models",
    }),
    quotaWindow("cx", "monthly", money(1500, 2000), {
      label: "On-demand",
      role: "extra_spend_cap",
    }),
  ],
  { rank: 48 },
);
const openrouter = account(
  "openrouter",
  "openrouter",
  4,
  [
    quotaWindow("oc", "custom", money(1754, 2500), {
      label: "Credits",
      role: "credit_balance",
      boundaryAt: null,
    }),
  ],
  { unrankedReason: "no_included_allowance" },
);

/** The reconnect the widget is given: the host takes it unless a test says no. */
const reconnectAccount = vi.fn<(accountId: string) => Promise<string | null>>(() =>
  Promise.resolve(null),
);

/** An account whose connection ended, so it must be reconnected. */
const lapsedGrok = account(
  "lapsed",
  "grok",
  7,
  [quotaWindow("g", "weekly", percent(83))],
  {
    rank: 83,
    connectionState: "reauthentication_required",
  },
);

function accountsOf(...accounts: AccountSnapshot[]) {
  return widgetAccounts(accounts, preferences(), NOW);
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("the widget's model", () => {
  it("draws one ring per period, the shortest outside", () => {
    const [shown] = accountsOf(kimi);
    expect(shown?.rings.map((ring) => ring.period)).toEqual([
      "session",
      "weekly",
      "monthly",
    ]);
  });

  it("draws a lone ring as the outer ring", () => {
    const [shown] = accountsOf(cursor);
    expect(shown?.rings).toEqual([
      { period: "monthly", fraction: 0.48, letter: "M", value: "48%", low: false },
    ]);
  });

  it("lets two limits of one period share a ring that shows the tighter", () => {
    const [shown] = accountsOf(claude);
    expect(shown?.rings.map((ring) => [ring.period, ring.fraction])).toEqual([
      ["session", 0.41],
      ["weekly", 0.3],
    ]);
    expect(shown?.rows.map((row) => row.tag)).toEqual(["H", "W", "Fable"]);
  });

  it("names the number after the ring it belongs to, and flags it low", () => {
    const [first, second] = accountsOf(kimi, claude);
    expect(first?.headline).toEqual({ tag: "H", value: "8%", low: true });
    expect(second?.headline).toEqual({ tag: "Fable", value: "30%", low: false });
  });

  it("shows money as money and never as a share", () => {
    const [shown] = accountsOf(openrouter);
    expect(shown?.rings).toEqual([]);
    expect(shown?.headline.value).toBe("$17.54");
    expect(shown?.rows).toMatchObject([{ tag: "C", kind: "amount", value: "$17.54" }]);
    const [withCap] = accountsOf(cursor);
    expect(withCap?.rows[2]).toMatchObject({
      tag: "Extra",
      kind: "amount",
      value: "$15.00",
    });
  });

  it.each<[string, Measurement]>([
    ["not reported", { kind: "unavailable", value: "not_reported" }],
    ["not supported", { kind: "unavailable", value: "unsupported" }],
    ["not applicable", { kind: "unavailable", value: "not_applicable" }],
    ["not included in the plan", { kind: "not_entitled" }],
  ])("leaves out a limit that is %s", (_reason, measurement) => {
    const partial = account(
      "partial",
      "claude",
      9,
      [quotaWindow("h", "session", measurement), quotaWindow("w", "weekly", percent(60))],
      { rank: 60 },
    );
    const [shown] = accountsOf(partial);
    expect(shown?.rows.map((row) => row.tag)).toEqual(["W"]);
    expect(shown?.rings.map((ring) => ring.period)).toEqual(["weekly"]);
    expect(shown?.description).not.toContain("5-hour");
  });

  it("keeps the dash on a reading Quota couldn't understand", () => {
    const garbled = account(
      "garbled",
      "claude",
      9,
      [
        quotaWindow("h", "session", { kind: "unavailable", value: "invalid_response" }),
        quotaWindow("w", "weekly", percent(60)),
      ],
      { rank: 60 },
    );
    const [shown] = accountsOf(garbled);
    expect(shown?.rows.map((row) => [row.tag, row.value])).toEqual([
      ["H", "—"],
      ["W", "60%"],
    ]);
  });

  it("keeps an account whose every limit is left out", () => {
    const silent = account(
      "silent",
      "codex",
      9,
      [quotaWindow("h", "session", { kind: "unavailable", value: "not_reported" })],
      { rank: null },
    );
    const [shown] = accountsOf(silent);
    expect(shown?.id).toBe("silent");
    expect(shown?.rows).toEqual([]);
    expect(shown?.rings).toEqual([]);
    expect(shown?.headline.value).toBe("—");
  });

  it("puts an account with only money after the ranked ones", () => {
    expect(accountsOf(openrouter, kimi, claude).map((shown) => shown.id)).toEqual([
      "kimi",
      "claude",
      "openrouter",
    ]);
  });

  it("leaves out accounts whose monitoring is off", () => {
    const off = account("off", "codex", 5, [quotaWindow("x", "session", percent(50))], {
      monitoringEnabled: false,
    });
    expect(accountsOf(kimi, off).map((shown) => shown.id)).toEqual(["kimi"]);
  });

  it("tells two accounts of one provider apart by name", () => {
    const work = account("work", "claude", 6, claude.windows, {
      rank: 30,
      nickname: "Work",
    });
    expect(accountsOf(claude, work).map((shown) => shown.name)).toEqual([
      "Claude · claude",
      "Claude · Work",
    ]);
  });

  it("says what is wrong instead of a number it cannot trust", () => {
    const lapsed = account(
      "lapsed",
      "grok",
      7,
      [quotaWindow("g", "weekly", percent(83))],
      {
        rank: 83,
        connectionState: "reauthentication_required",
      },
    );
    const [shown] = accountsOf(lapsed);
    expect(shown?.headline).toEqual({ tag: "", value: "Reconnect", low: true });
  });

  it("marks last-known values as stale", () => {
    const stale = account(
      "stale",
      "codex",
      8,
      [
        {
          ...quotaWindow("s", "session", percent(60)),
          valid_until: "2026-10-01T11:00:00.000Z",
        },
      ],
      { rank: 60 },
    );
    const [shown] = accountsOf(stale);
    expect(shown?.rows).toMatchObject([{ reset: "last known", stale: true }]);
  });

  it("chips a problem status and peeks it with its last-known note", () => {
    const connecting = account(
      "ollama",
      "ollama_cloud",
      9,
      [
        {
          ...quotaWindow("o5", "session", percent(100)),
          valid_until: "2026-10-01T11:00:00.000Z",
        },
      ],
      { connectionState: "connecting", rank: 10 },
    );
    const [shown] = accountsOf(connecting);
    expect(shown?.chip).toEqual({ text: "Connecting", tone: "pending" });
    // The last reading stays on the tile, muted; the status is in the chip and the peek.
    expect(shown?.headline.value).toBe("100%");
    expect(shown?.ringValues).toBe(true);
    expect(shown?.lastKnown).toBe(true);
    expect(shown?.peek).toBe("Connecting · last known values");
  });

  it("keeps an offline account's last readings, muted, as the full window does", () => {
    const offline = {
      ...account("away", "codex", 11, [quotaWindow("a", "session", percent(42))], {
        rank: 42,
      }),
      fetch_state: "offline" as const,
    };
    const [shown] = accountsOf(offline);
    expect(shown?.chip?.text).toBe("Offline");
    expect(shown?.ringValues).toBe(true);
    expect(shown?.lastKnown).toBe(true);
    expect(shown?.rings[0]?.value).toBe("42%");
  });

  it("shows the status instead of numbers when there is no reading, or a reconnect", () => {
    const empty = {
      ...account("none", "codex", 12, [quotaWindow("n", "session", unavailable())], {
        rank: 50,
      }),
      fetch_state: "offline" as const,
    };
    const reconnect = account(
      "old",
      "kimi",
      13,
      [quotaWindow("k", "session", percent(30))],
      {
        connectionState: "reauthentication_required",
        unrankedReason: "reconnect_required",
      },
    );
    for (const [shown, status] of [
      [accountsOf(empty)[0], "Offline"],
      [accountsOf(reconnect)[0], "Reconnect"],
    ] as const) {
      expect(shown?.headline.value).toBe(status);
      expect(shown?.ringValues).toBe(false);
      expect(shown?.lastKnown).toBe(false);
    }
  });

  it("names the account to reconnect only for one that must be reconnected", () => {
    const connecting = {
      ...lapsedGrok,
      account_id: "connecting",
      connection_state: "connecting" as const,
    };
    const shown = accountsOf(lapsedGrok, kimi, connecting);
    const [lapsed, healthy, checking] = ["lapsed", "kimi", "connecting"].map((id) =>
      shown.find((entry) => entry.id === id),
    );
    expect(lapsed?.reconnect).toBe("lapsed");
    expect(healthy?.reconnect).toBeNull();
    expect(checking?.chip?.text).toBe("Connecting");
    expect(checking?.reconnect).toBeNull();
  });

  it("chips a warning status with its warning tone", () => {
    const limited = {
      ...account("limited", "cursor", 10, [quotaWindow("l", "session", percent(40))], {
        rank: 40,
      }),
      fetch_state: "backoff" as const,
    };
    const [shown] = accountsOf(limited);
    expect(shown?.chip).toEqual({ text: "Rate limited", tone: "warn" });
  });

  it("peeks the tightest limit, an amount, or no reading", () => {
    const [first, second] = accountsOf(claude, openrouter);
    expect(second?.peek).toBe("$17.54");
    expect(first?.peek).toBe("Fable weekly resets in 2h 0m");
    const silent = account(
      "silent",
      "codex",
      11,
      [quotaWindow("v", "session", { kind: "unavailable", value: "not_reported" })],
      { rank: null },
    );
    const [quiet] = accountsOf(silent);
    expect(quiet?.peek).toBe("no reading reported");
  });
});

describe("the compact list", () => {
  function list(
    accounts: readonly AccountSnapshot[],
    onExpand: () => void = vi.fn(),
    onReconnect: (id: string) => Promise<string | null> = () => Promise.resolve(null),
  ) {
    return render(
      <CompactList
        accounts={accountsOf(...accounts)}
        onExpand={onExpand}
        onReconnect={onReconnect}
      />,
    );
  }

  const CREDITS = {
    kind: "quantity",
    value: {
      unit: { kind: "credits" },
      precision: 9,
      used: null,
      remaining: 62500,
      limit: null,
    },
  } as const satisfies Measurement;

  /** Each limit's label in a row, marked where it starts a line of its own. */
  function labels(container: HTMLElement): (string | null)[] {
    return [...container.querySelectorAll(".widget-limit")].map((limit) => {
      const label = limit.querySelector(".widget-limit-tag")?.textContent ?? null;
      return limit.classList.contains("starts-line") ? `/ ${String(label)}` : label;
    });
  }

  // Source: the plan for the two-limit list. The account's own limits come
  // first, a model group stays together, and one that doesn't fit starts a line.
  it("keeps a model group together, after the account's own limits", async () => {
    const group = (label: string) => ({ resource: `group ${label}`, label });
    // Ordered by period, as the model has them: the groups are interleaved.
    const antigravity = account(
      "antigravity",
      "antigravity",
      9,
      [
        quotaWindow("gh", "session", percent(97), group("Gemini Models")),
        quotaWindow("ch", "session", percent(100), group("Claude and GPT models")),
        quotaWindow("gw", "weekly", percent(92), group("Gemini Models")),
        quotaWindow("cw", "weekly", percent(99), group("Claude and GPT models")),
      ],
      { rank: 92 },
    );
    const { container } = list([antigravity]);
    expect(labels(container)).toEqual(["H Gemini", "W Gemini", "H Claude", "W Claude"]);
    fireEvent.click(screen.getByRole("button", { name: /^Google Antigravity/ }));
    const details = await screen.findByRole("region", { name: "Google Antigravity" });
    expect(
      [...details.querySelectorAll(".widget-detail-value")].map((v) => v.textContent),
    ).toEqual(["97% left", "92% left", "100% left", "99% left"]);
  });

  it("starts a line for a group that doesn't fit whole on the one before", () => {
    const group = { resource: "group g", label: "Gemini Models" };
    const mixed = account(
      "mixed",
      "antigravity",
      9,
      [
        quotaWindow("gh", "session", percent(97), group),
        quotaWindow("gw", "weekly", percent(92), group),
        quotaWindow("m", "monthly", percent(50)),
      ],
      { rank: 50 },
    );
    expect(labels(list([mixed]).container)).toEqual(["M", "/ H Gemini", "W Gemini"]);
  });

  it("has one row per account, with each limit's label and number", () => {
    const { container } = list([kimi, claude]);
    const rows = [...container.querySelectorAll(".widget-row")];
    expect(rows).toHaveLength(2);
    const [first] = rows;
    expect(first?.querySelector(".widget-row-label")?.textContent).toBe("Kimi");
    expect(first?.querySelector(".widget-row-name .provider-icon")).not.toBeNull();
    expect(
      [...(first?.querySelectorAll(".widget-limit-tag") ?? [])].map(
        (tag) => tag.textContent,
      ),
    ).toEqual(["H", "W", "M"]);
  });

  it("shows no plan or tier, and no row for a limit that isn't reported", () => {
    const partial = account(
      "partial",
      "claude",
      9,
      [
        quotaWindow("h", "session", { kind: "unavailable", value: "not_reported" }),
        quotaWindow("w", "weekly", percent(60)),
      ],
      { rank: 60 },
    );
    const { container } = list([partial]);
    expect(container.querySelector(".widget-row-limits")?.textContent).toBe("W60%");
  });

  it("says what a count counts in the details, not in the row", () => {
    const codex = account(
      "codex",
      "codex",
      9,
      [
        quotaWindow("c", "custom", CREDITS, {
          label: "Credits",
          role: "credit_balance",
          boundaryAt: null,
        }),
      ],
      { unrankedReason: "no_included_allowance" },
    );
    const { container } = list([codex]);
    expect(container.querySelector(".widget-limit .widget-value")?.textContent).toBe(
      "62,500",
    );
    const [shown] = accountsOf(codex);
    expect(shown?.rows[0]?.detail).toBe("62,500 credits");
  });

  // Source: the plan for the two-limit list. A balance never reads as more than
  // it is, and one under 1 would read as nothing without its decimals.
  it.each([
    [48317.52846, "48,317", "48,317.52846 credits"],
    [1.999, "1", "1.999 credits"],
    [0.52846, "0.52846", "0.52846 credits"],
  ])("lists %d credits as %s, and the details keep them exact", (left, brief, detail) => {
    const codex = account(
      "codex",
      "codex",
      9,
      [
        quotaWindow(
          "c",
          "custom",
          { kind: "quantity", value: { ...CREDITS.value, remaining: left } },
          { label: "Credits", role: "credit_balance", boundaryAt: null },
        ),
      ],
      { unrankedReason: "no_included_allowance" },
    );
    const { container } = list([codex]);
    expect(container.querySelector(".widget-value")?.textContent).toBe(brief);
    expect(accountsOf(codex)[0]?.rows[0]?.detail).toBe(detail);
  });

  it("opens a row's details in full words on a click, and closes on Esc", async () => {
    list([kimi, claude]);
    const row = screen.getByRole("button", { name: /^Claude/ });
    expect(row.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(row);
    const details = await screen.findByRole("region", { name: "Claude" });
    expect(details.textContent).toContain("41% left");
    expect(details.textContent).toContain("Resets in");
    expect(details.textContent).toContain("Open full window");
    expect(row.getAttribute("aria-expanded")).toBe("true");
    fireEvent.keyDown(document, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByRole("region", { name: "Claude" })).toBeNull();
    });
    expect(document.activeElement).toBe(row);
  });

  it("closes the details on a second click, and ignores a double-click", async () => {
    list([kimi]);
    const row = screen.getByRole("button", { name: /^Kimi/ });
    fireEvent.click(row, { detail: 1 });
    await screen.findByRole("region", { name: "Kimi" });
    fireEvent.click(row, { detail: 2 });
    expect(screen.getByRole("region", { name: "Kimi" })).toBeTruthy();
    fireEvent.click(row, { detail: 1 });
    expect(screen.queryByRole("region", { name: "Kimi" })).toBeNull();
  });

  it("opens the full window from the details", async () => {
    const onExpand = vi.fn();
    list([kimi], onExpand);
    fireEvent.click(screen.getByRole("button", { name: /^Kimi/ }));
    const details = await screen.findByRole("region", { name: "Kimi" });
    fireEvent.click(within(details).getByRole("button", { name: "Open full window" }));
    expect(onExpand).toHaveBeenCalledOnce();
  });

  it("opens upward when the host has no room below", async () => {
    ipc.fitWidget.mockResolvedValueOnce({
      height: 80,
      direction: "down",
      room_above: 600,
      room_below: 20,
    });
    list([kimi]);
    fireEvent.click(screen.getByRole("button", { name: /^Kimi/ }));
    await screen.findByRole("region", { name: "Kimi" });
    expect(document.documentElement.classList.contains("widget-grows-up")).toBe(true);
    fireEvent.keyDown(document, { key: "Escape" });
  });

  it("reconnects an account from its details", async () => {
    const onReconnect = vi.fn(() => Promise.resolve(null));
    list([lapsedGrok], vi.fn(), onReconnect);
    const row = screen.getByRole("button", {
      name: "Grok needs reconnecting, open to reconnect",
    });
    expect(row.textContent).toContain("Reconnect");
    fireEvent.click(row);
    const details = await screen.findByRole("region", { name: "Grok" });
    fireEvent.click(within(details).getByRole("button", { name: "Reconnect Grok" }));
    expect(onReconnect).toHaveBeenCalledWith("lapsed");
  });

  it("moves between rows with the arrow keys", () => {
    list([kimi, claude]);
    const first = screen.getByRole("button", { name: /^Kimi/ });
    const second = screen.getByRole("button", { name: /^Claude/ });
    first.focus();
    fireEvent.keyDown(first, { key: "ArrowDown" });
    expect(document.activeElement).toBe(second);
    fireEvent.keyDown(second, { key: "Home" });
    expect(document.activeElement).toBe(first);
  });
});

describe("how the widget stands out", () => {
  const healthy = account("ok", "claude", 2, [quotaWindow("w", "weekly", percent(60))], {
    rank: 60,
  });
  const running = account("ok", "claude", 2, [quotaWindow("w", "weekly", percent(10))], {
    rank: 10,
  });

  beforeEach(() => {
    findListeners.clear();
    globalThis.ResizeObserver = class {
      observe(): void {}
      unobserve(): void {}
      disconnect(): void {}
    };
  });

  function stateOf(accounts: AccountSnapshot[], style: "ring" | "bar"): RendererState {
    return {
      ...initialRendererState,
      snapshot: snapshot("instance", 1, accounts),
      preferences: preferences({ indicator_style: style, view: "widget" }),
    };
  }

  function show(accounts: AccountSnapshot[], style: "ring" | "bar" = "bar") {
    return render(
      <Widget
        state={stateOf(accounts, style)}
        onExpand={vi.fn()}
        onReconnect={() => Promise.resolve(null)}
      />,
    );
  }

  it("is see-through until the pointer settles on it, in both looks", () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    for (const style of ["bar", "ring"] as const) {
      const { container, unmount } = show([healthy], style);
      const widget = container.querySelector(".widget");
      if (widget === null) throw new Error("the widget is not drawn");
      expect(widget.classList.contains("solid")).toBe(false);
      fireEvent.pointerEnter(widget);
      expect(widget.classList.contains("solid")).toBe(false);
      act(() => {
        vi.advanceTimersByTime(100);
      });
      expect(widget.classList.contains("solid")).toBe(true);
      fireEvent.pointerLeave(widget);
      expect(widget.classList.contains("solid")).toBe(true);
      act(() => {
        vi.advanceTimersByTime(300);
      });
      expect(widget.classList.contains("solid")).toBe(false);
      unmount();
    }
    vi.useRealTimers();
  });

  it("colours the rim while a limit is low, without a flash when it opens", () => {
    const { container } = show([running]);
    const widget = container.querySelector(".widget");
    expect(widget?.classList.contains("low")).toBe(true);
    expect(widget?.classList.contains("flashing")).toBe(false);
    expect(ipc.showWidgetHalo).not.toHaveBeenCalled();
  });

  it("flashes when a limit runs low, and only then", () => {
    vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout"], now: NOW });
    const { container, rerender } = show([healthy]);
    const widget = container.querySelector(".widget");
    expect(widget?.classList.contains("low")).toBe(false);
    const again = (accounts: AccountSnapshot[]): void => {
      rerender(
        <Widget
          state={stateOf(accounts, "bar")}
          onExpand={vi.fn()}
          onReconnect={() => Promise.resolve(null)}
        />,
      );
    };
    again([running]);
    expect(widget?.classList.contains("low")).toBe(true);
    expect(widget?.classList.contains("flashing")).toBe(true);
    expect(ipc.showWidgetHalo).toHaveBeenCalledOnce();
    act(() => {
      vi.advanceTimersByTime(2800);
    });
    expect(widget?.classList.contains("flashing")).toBe(false);
    again([running]);
    expect(ipc.showWidgetHalo).toHaveBeenCalledOnce();
    vi.useRealTimers();
  });

  it("flashes when the host asks to find it", async () => {
    const { container } = show([healthy]);
    const widget = container.querySelector(".widget");
    await waitFor(() => {
      expect(findListeners.size).toBe(1);
    });
    act(() => {
      findListeners.forEach((flash) => {
        flash();
      });
    });
    expect(widget?.classList.contains("flashing")).toBe(true);
  });

  it("offers no bug report of its own: the tray has it", () => {
    show([healthy]);
    expect(screen.queryByRole("button", { name: "Report a bug" })).toBeNull();
  });

  it("tells the host how wide its content is", () => {
    show([healthy]);
    expect(ipc.setContentWidth).toHaveBeenCalled();
  });

  it("makes the click a press after a drag didn't get", async () => {
    const onExpand = vi.fn();
    render(
      <Widget
        state={stateOf([healthy], "bar")}
        onExpand={onExpand}
        onReconnect={() => Promise.resolve(null)}
      />,
    );
    const button = screen.getByRole("button", { name: "Open the full window" });
    const elementFromPoint = vi.fn(() => button);
    document.elementFromPoint = elementFromPoint;
    const press = (x: number): void => {
      fireEvent.pointerDown(button, { pointerId: 3, button: 0, clientX: x, clientY: 5 });
    };
    press(5);
    fireEvent.pointerMove(window, { pointerId: 3, buttons: 1, clientX: 40, clientY: 5 });
    expect(ipc.dragWidget).toHaveBeenCalledOnce();
    fireEvent.pointerMove(window, { pointerId: 3, buttons: 0, clientX: 40, clientY: 5 });
    press(40);
    fireEvent.pointerUp(button, { pointerId: 3, clientX: 40, clientY: 5 });
    expect(onExpand).not.toHaveBeenCalled();
    await waitFor(() => {
      expect(onExpand).toHaveBeenCalledOnce();
    });
  });
});

describe("the ring strip", () => {
  it("balances its rows: nine tiles make three rows of three", () => {
    const nine = Array.from({ length: 9 }, (_, index) =>
      account(
        `a${String(index)}`,
        "codex",
        index,
        [quotaWindow(`w${String(index)}`, "session", percent(50))],
        {
          rank: 50,
        },
      ),
    );
    const { container } = render(
      <RingStrip accounts={accountsOf(...nine)} onReconnect={reconnectAccount} />,
    );
    const tiles = container.querySelector<HTMLElement>(".widget-tiles");
    expect(tiles?.style.width).toBe("292px");
  });

  it("writes every ring's value under its tile, after its period's letter", () => {
    const { container } = render(
      <RingStrip accounts={accountsOf(kimi, claude)} onReconnect={reconnectAccount} />,
    );
    const readings = [...container.querySelectorAll(".widget-readings")].map(
      (element) => element.textContent,
    );
    expect(readings).toEqual(["H8%W52%M77%", "H41%W30%"]);
    expect(
      container.querySelector(".widget-reading .widget-value.low")?.textContent,
    ).toBe("8%");
  });

  it("says what is wrong instead of the values when an account needs attention", () => {
    const lapsed = account(
      "lapsed",
      "grok",
      7,
      [quotaWindow("g", "weekly", percent(83))],
      {
        rank: 83,
        connectionState: "reauthentication_required",
      },
    );
    const { container } = render(
      <RingStrip accounts={accountsOf(lapsed)} onReconnect={reconnectAccount} />,
    );
    expect(container.querySelector(".widget-readings")).toBeNull();
    expect(container.querySelector(".widget-headline")?.textContent).toBe("Reconnect");
  });

  it("names every ring colour in its key", () => {
    render(<RingStrip accounts={accountsOf(kimi)} onReconnect={reconnectAccount} />);
    for (const name of ["5-hour", "Weekly", "Monthly"]) {
      expect(screen.getByText(name)).toBeTruthy();
    }
  });

  it("shows the peek and no drawer when a tile is pointed at", () => {
    render(
      <RingStrip accounts={accountsOf(kimi, claude)} onReconnect={reconnectAccount} />,
    );
    fireEvent.pointerEnter(screen.getByRole("button", { name: /^Claude/ }));
    const foot = document.querySelector(".widget-foot");
    expect(foot?.classList.contains("peeking")).toBe(true);
    expect(foot?.querySelector(".widget-peek")?.textContent).toContain(
      "Claude · Fable weekly resets in 2h 0m",
    );
    expect(screen.queryByRole("region", { name: "Claude" })).toBeNull();
    expect(ipc.fitWidget).not.toHaveBeenCalled();
    expect(
      screen.getByRole("button", { name: /^Claude/ }).getAttribute("aria-expanded"),
    ).toBe("false");
  });

  it("returns the key after the pointer leaves the tiles", async () => {
    render(
      <RingStrip accounts={accountsOf(kimi, claude)} onReconnect={reconnectAccount} />,
    );
    const tile = screen.getByRole("button", { name: /^Claude/ });
    fireEvent.pointerEnter(tile);
    fireEvent.pointerLeave(tile);
    await waitFor(() => {
      expect(document.querySelector(".widget-foot.peeking")).toBeNull();
    });
  });
});

describe("the widget window", () => {
  let elementFromPoint = vi.fn<(x: number, y: number) => Element | null>(() => null);
  beforeEach(() => {
    elementFromPoint = vi.fn(() => null);
    document.elementFromPoint = elementFromPoint;
  });

  function widgetState(accounts: readonly AccountSnapshot[]): RendererState {
    return {
      snapshot: snapshot("instance", 1, [...accounts]),
      preferences: preferences({ view: "widget" }),
    } as unknown as RendererState;
  }

  function renderWidget(
    onExpand: () => void,
    accounts: readonly AccountSnapshot[] = [kimi, claude],
  ) {
    globalThis.ResizeObserver = class {
      observe(): void {}
      unobserve(): void {}
      disconnect(): void {}
    };
    return render(
      <Widget
        state={widgetState(accounts)}
        onExpand={onExpand}
        onReconnect={reconnectAccount}
      />,
    );
  }

  function press(target: Element | Window, x: number, y: number, pointerId = 7): void {
    fireEvent.pointerDown(target, { button: 0, pointerId, clientX: x, clientY: y });
  }

  function move(target: Element | Window, x: number, y: number, pointerId = 7): void {
    fireEvent.pointerMove(target, { pointerId, clientX: x, clientY: y, buttons: 1 });
  }

  function sleep(ms: number): Promise<unknown> {
    const { promise, resolve } = Promise.withResolvers<unknown>();
    window.setTimeout(resolve, ms);
    return promise;
  }

  it("keeps its own size fitted to its accounts", () => {
    renderWidget(vi.fn());
    expect(ipc.fitWidget).toHaveBeenCalled();
  });

  it("switches back to the full window from its corner button", () => {
    const onExpand = vi.fn();
    renderWidget(onExpand);
    fireEvent.click(screen.getByRole("button", { name: "Open the full window" }));
    expect(onExpand).toHaveBeenCalledOnce();
  });

  it("opens the drawer when an account is clicked, not the full window", async () => {
    const onExpand = vi.fn();
    renderWidget(onExpand);
    fireEvent.click(screen.getByRole("button", { name: /^Claude/ }));
    const drawer = await screen.findByRole("region", { name: "Claude" });
    expect(within(drawer).getByText("Fable weekly")).toBeTruthy();
    expect(onExpand).not.toHaveBeenCalled();
  });

  it("opens the drawer on a still click, without dragging", async () => {
    renderWidget(vi.fn());
    const tile = screen.getByRole("button", { name: /^Claude/ });
    press(tile, 50, 50);
    move(tile, 53, 52);
    fireEvent.pointerUp(tile, { pointerId: 7 });
    fireEvent.click(tile, { detail: 1 });
    expect(await screen.findByRole("region", { name: "Claude" })).toBeTruthy();
    expect(tile.getAttribute("aria-expanded")).toBe("true");
    expect(ipc.dragWidget).not.toHaveBeenCalled();
    expect(ipc.fitWidget).toHaveBeenLastCalledWith(224, "down");
  });

  it("drags on a 4 px move and swallows the click after it", async () => {
    renderWidget(vi.fn());
    const tile = screen.getByRole("button", { name: /^Claude/ });
    press(tile, 50, 50);
    move(tile, 54, 50);
    expect(ipc.dragWidget).toHaveBeenCalledOnce();
    move(tile, 60, 50);
    expect(ipc.dragWidget).toHaveBeenCalledOnce();
    fireEvent.click(tile, { detail: 1 });
    expect(screen.queryByRole("region", { name: "Claude" })).toBeNull();
    press(tile, 60, 50, 8);
    fireEvent.pointerUp(tile, { pointerId: 8 });
    fireEvent.click(tile, { detail: 1 });
    expect(await screen.findByRole("region", { name: "Claude" })).toBeTruthy();
  });

  it.each(["footer", "outside the widget"])(
    "clears the peek and highlight after dragging into %s",
    (destination) => {
      const view = renderWidget(vi.fn());
      const tile = screen.getByRole("button", { name: /^Kimi/ });
      const footer = view.container.querySelector(".widget-foot") as HTMLElement;
      fireEvent.pointerEnter(tile);
      expect(tile.classList.contains("hover")).toBe(true);
      press(tile, 50, 79);
      move(footer, 50, 83);
      fireEvent.pointerLeave(tile);
      expect(tile.classList.contains("hover")).toBe(true);
      elementFromPoint.mockReturnValueOnce(destination === "footer" ? footer : null);
      fireEvent.pointerUp(window, { pointerId: 7, clientX: 50, clientY: 83 });
      expect(elementFromPoint).toHaveBeenCalledWith(50, 83);
      expect(ipc.dragWidget).toHaveBeenCalledOnce();
      expect(tile.classList.contains("hover")).toBe(false);
      expect(footer.classList.contains("peeking")).toBe(false);
    },
  );

  it("shows the tile under the release after its pointer enter was ignored while pressed", () => {
    const view = renderWidget(vi.fn());
    const first = screen.getByRole("button", { name: /^Kimi/ });
    const second = screen.getByRole("button", { name: /^Claude/ });
    fireEvent.pointerEnter(first);
    press(first, 50, 50);
    move(second, 150, 50);
    fireEvent.pointerLeave(first);
    fireEvent.pointerEnter(second);
    expect(first.classList.contains("hover")).toBe(true);
    expect(second.classList.contains("hover")).toBe(false);
    elementFromPoint.mockReturnValueOnce(second.querySelector("span"));
    fireEvent.pointerUp(window, { pointerId: 7, clientX: 150, clientY: 50 });
    expect(first.classList.contains("hover")).toBe(false);
    expect(second.classList.contains("hover")).toBe(true);
    expect(view.container.querySelector(".widget-peek")?.textContent).toContain("Claude");
    expect(ipc.dragWidget).toHaveBeenCalledOnce();
  });

  it.each(["pointercancel", "blur"])(
    "clears pointer hover when a press ends on %s",
    (ending) => {
      renderWidget(vi.fn());
      const tile = screen.getByRole("button", { name: /^Kimi/ });
      fireEvent.pointerEnter(tile);
      press(tile, 50, 50);
      fireEvent(window, new window.PointerEvent(ending, { pointerId: 7 }));
      expect(tile.classList.contains("hover")).toBe(false);
      expect(document.querySelector(".widget-foot.peeking")).toBeNull();
    },
  );

  it("keeps a keyboard-focused tile's peek when a press outside the strip ends", () => {
    renderWidget(vi.fn());
    const tile = screen.getByRole("button", { name: /^Kimi/ });
    fireEvent.keyDown(tile, { key: "Tab" });
    act(() => {
      tile.focus();
    });
    press(window, 50, 200);
    fireEvent.pointerUp(window, { pointerId: 7, clientX: 50, clientY: 200 });
    expect(document.activeElement).toBe(tile);
    expect(document.querySelector(".widget-peek")?.textContent).toContain("Kimi");
    expect(tile.classList.contains("hover")).toBe(true);
  });

  it("drags from the drawer, the key line and the corner button", async () => {
    const onExpand = vi.fn();
    const view = renderWidget(onExpand);
    fireEvent.click(screen.getByRole("button", { name: /^Claude/ }));
    const drawer = await screen.findByRole("region", { name: "Claude" });
    const head = within(drawer).getByText("Claude");
    press(head, 50, 200);
    move(head, 54, 200);
    expect(ipc.dragWidget).toHaveBeenCalledOnce();
    fireEvent.pointerUp(head, { pointerId: 7 });
    fireEvent.click(screen.getByRole("button", { name: "Open the full window" }), {
      detail: 1,
    });
    expect(onExpand).not.toHaveBeenCalled();
    const foot = view.container.querySelector(".widget-foot");
    expect(foot).toBeTruthy();
    press(foot as Element, 50, 110);
    move(foot as Element, 50, 114);
    expect(ipc.dragWidget).toHaveBeenCalledTimes(2);
    fireEvent.pointerUp(foot as Element, { pointerId: 7 });
  });

  it("defers a resize while pressed and sends it when the press ends", async () => {
    const view = renderWidget(vi.fn());
    fireEvent.click(screen.getByRole("button", { name: /^Claude/ }));
    await screen.findByRole("region", { name: "Claude" });
    expect(ipc.fitWidget).toHaveBeenCalledTimes(2);
    const tile = screen.getByRole("button", { name: /^Claude/ });
    press(tile, 50, 50);
    const grown = {
      ...claude,
      windows: [...claude.windows, quotaWindow("cd", "daily", percent(90))],
    };
    view.rerender(
      <Widget
        state={widgetState([kimi, grown])}
        onExpand={vi.fn()}
        onReconnect={reconnectAccount}
      />,
    );
    await sleep(50);
    expect(ipc.fitWidget).toHaveBeenCalledTimes(2);
    fireEvent.pointerUp(tile, { pointerId: 7 });
    await waitFor(() => {
      expect(ipc.fitWidget).toHaveBeenCalledTimes(3);
    });
    expect(ipc.fitWidget).toHaveBeenLastCalledWith(244, "down");
  });

  it.each(["pointerup", "pointercancel", "blur"])(
    "ends a drag on %s at the window boundary",
    async (release) => {
      if (release === "blur") {
        vi.spyOn(document, "hasFocus").mockReturnValue(false);
      }
      const view = renderWidget(vi.fn());
      const tile = screen.getByRole("button", { name: /^Claude/ });
      fireEvent.click(tile);
      await screen.findByRole("region", { name: "Claude" });
      press(tile, 50, 50);
      move(window, 50, 54);
      move(window, 50, 58);
      expect(ipc.dragWidget).toHaveBeenCalledOnce();
      view.rerender(
        <Widget
          state={widgetState([
            kimi,
            {
              ...claude,
              windows: [...claude.windows, quotaWindow("cd", "daily", percent(90))],
            },
          ])}
          onExpand={vi.fn()}
          onReconnect={reconnectAccount}
        />,
      );
      await sleep(50);
      expect(ipc.fitWidget).toHaveBeenCalledTimes(2);
      fireEvent(window, new window.PointerEvent(release, { pointerId: 7 }));
      await waitFor(() => {
        expect(ipc.fitWidget).toHaveBeenLastCalledWith(244, "down");
      });
      move(tile, 50, 64);
      expect(ipc.dragWidget).toHaveBeenCalledOnce();
      if (release === "blur") {
        await waitFor(() => {
          expect(screen.queryByRole("region", { name: "Claude" })).toBeNull();
        });
      }
    },
  );

  it("drags when a press near the widget edge moves into empty window space", () => {
    const view = renderWidget(vi.fn());
    const widget = view.container.querySelector(".widget") as HTMLElement;
    press(widget, 50, 115);
    move(window, 50, 118);
    expect(ipc.dragWidget).not.toHaveBeenCalled();
    move(window, 50, 119);
    move(window, 50, 135);
    expect(ipc.dragWidget).toHaveBeenCalledOnce();
    fireEvent.pointerUp(window, { pointerId: 7 });
    move(window, 50, 140);
    expect(ipc.dragWidget).toHaveBeenCalledOnce();
  });

  it("drags from a primary press in the empty area below the widget", () => {
    const onExpand = vi.fn();
    renderWidget(onExpand);
    fireEvent.pointerDown(window, { button: 2, pointerId: 7, clientX: 50, clientY: 200 });
    move(window, 50, 204);
    expect(ipc.dragWidget).not.toHaveBeenCalled();
    press(window, 50, 200);
    move(window, 53, 200);
    expect(ipc.dragWidget).not.toHaveBeenCalled();
    move(window, 54, 200);
    move(window, 60, 200);
    expect(ipc.dragWidget).toHaveBeenCalledOnce();
    fireEvent.pointerUp(window, { pointerId: 7 });
    fireEvent.click(screen.getByRole("button", { name: "Open the full window" }), {
      detail: 1,
    });
    expect(onExpand).not.toHaveBeenCalled();
    const button = screen.getByRole("button", { name: "Open the full window" });
    press(button, 280, 20);
    fireEvent.pointerUp(button, { pointerId: 7 });
    fireEvent.click(button, { detail: 1 });
    expect(onExpand).toHaveBeenCalledOnce();
  });

  it("stops tracking when the pressed widget unmounts", () => {
    const view = renderWidget(vi.fn());
    press(screen.getByRole("button", { name: /^Claude/ }), 50, 50);
    view.unmount();
    press(window, 50, 50);
    move(window, 50, 54);
    expect(ipc.dragWidget).not.toHaveBeenCalled();
  });

  it.each([116, 144])(
    "caps the drawer and rows for a host height of %i",
    async (height) => {
      renderWidget(vi.fn());
      ipc.fitWidget.mockResolvedValueOnce({
        height,
        direction: "down",
        room_above: 8,
        room_below: height - 116,
      });
      fireEvent.click(screen.getByRole("button", { name: /^Claude/ }));
      const drawer = await screen.findByRole("region", { name: "Claude" });
      await waitFor(() => {
        expect(drawer.style.height).toBe(`${Math.max(0, height - 120)}px`);
      });
      const rows = drawer.querySelector<HTMLElement>(".widget-drawer-rows.scroll");
      expect(rows?.style.maxHeight).toBe("0px");
    },
  );

  it("grows first and shrinks after, once per change", async () => {
    renderWidget(vi.fn(), [kimi, claude, openrouter]);
    fireEvent.click(screen.getByRole("button", { name: /^Claude/ }), { detail: 1 });
    await screen.findByRole("region", { name: "Claude" });
    fireEvent.click(screen.getByRole("button", { name: /^OpenRouter/ }), {
      detail: 1,
    });
    await screen.findByRole("region", { name: "OpenRouter" });
    await waitFor(() => {
      expect(ipc.fitWidget).toHaveBeenCalledTimes(3);
    });
    fireEvent.click(screen.getByRole("button", { name: /^OpenRouter/ }), {
      detail: 1,
    });
    await waitFor(() => {
      expect(screen.queryByRole("region", { name: "OpenRouter" })).toBeNull();
    });
    expect(ipc.fitWidget.mock.calls.map((call) => [call[0], call[1]])).toEqual([
      [0, "down"],
      [224, "down"],
      [184, "down"],
      [116, "down"],
    ]);
  });

  it("opens upward when the host has no room below", async () => {
    renderWidget(vi.fn());
    ipc.fitWidget.mockResolvedValueOnce({
      height: 224,
      direction: "up",
      room_above: 800,
      room_below: 10,
    });
    fireEvent.click(screen.getByRole("button", { name: /^Claude/ }), { detail: 1 });
    await screen.findByRole("region", { name: "Claude" });
    expect(document.querySelector(".widget-strip.up")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Close the details" }));
    await waitFor(() => {
      expect(screen.queryByRole("region", { name: "Claude" })).toBeNull();
    });
    expect(ipc.fitWidget).toHaveBeenLastCalledWith(116, "up");
  });

  it("keeps the drawer on its account across a re-rank and closes it when it leaves", async () => {
    const onExpand = vi.fn();
    const view = renderWidget(onExpand);
    fireEvent.click(screen.getByRole("button", { name: /^Claude/ }));
    await screen.findByRole("region", { name: "Claude" });
    view.rerender(
      <Widget
        state={widgetState([claude, kimi])}
        onExpand={onExpand}
        onReconnect={reconnectAccount}
      />,
    );
    expect(screen.getByRole("region", { name: "Claude" })).toBeTruthy();
    view.rerender(
      <Widget
        state={widgetState([kimi])}
        onExpand={onExpand}
        onReconnect={reconnectAccount}
      />,
    );
    await waitFor(() => {
      expect(screen.queryByRole("region", { name: "Claude" })).toBeNull();
    });
  });

  it("closes on Esc and puts focus back on the tile", async () => {
    renderWidget(vi.fn());
    const tile = screen.getByRole("button", { name: /^Claude/ });
    fireEvent.click(tile, { detail: 1 });
    await screen.findByRole("region", { name: "Claude" });
    fireEvent.keyDown(document, { key: "Escape" });
    await waitFor(() => {
      expect(screen.queryByRole("region", { name: "Claude" })).toBeNull();
    });
    expect(document.activeElement).toBe(tile);
  });

  it("ignores the second click of a double-click", async () => {
    renderWidget(vi.fn());
    const tile = screen.getByRole("button", { name: /^Claude/ });
    fireEvent.click(tile, { detail: 1 });
    await screen.findByRole("region", { name: "Claude" });
    fireEvent.click(tile, { detail: 2 });
    expect(screen.getByRole("region", { name: "Claude" })).toBeTruthy();
  });

  it("closes the drawer from its close button", async () => {
    renderWidget(vi.fn());
    fireEvent.click(screen.getByRole("button", { name: /^Claude/ }), { detail: 1 });
    await screen.findByRole("region", { name: "Claude" });
    fireEvent.click(screen.getByRole("button", { name: "Close the details" }));
    await waitFor(() => {
      expect(screen.queryByRole("region", { name: "Claude" })).toBeNull();
    });
  });

  it("closes when another application takes focus during a press", async () => {
    vi.spyOn(document, "hasFocus").mockReturnValue(false);
    renderWidget(vi.fn());
    const tile = screen.getByRole("button", { name: /^Claude/ });
    fireEvent.click(tile, { detail: 1 });
    await screen.findByRole("region", { name: "Claude" });
    press(tile, 50, 50);
    fireEvent.blur(window);
    await waitFor(() => {
      expect(screen.queryByRole("region", { name: "Claude" })).toBeNull();
    });
    move(window, 54, 50);
    expect(ipc.dragWidget).not.toHaveBeenCalled();
  });

  it("moves focus with the keyboard and opens from it", async () => {
    renderWidget(vi.fn());
    const kimiTile = screen.getByRole("button", { name: /^Kimi/ });
    const claudeTile = screen.getByRole("button", { name: /^Claude/ });
    fireEvent.keyDown(kimiTile, { key: "Tab" });
    fireEvent.focus(kimiTile);
    expect(document.querySelector(".widget-foot.peeking")).toBeTruthy();
    fireEvent.keyDown(kimiTile, { key: "ArrowRight" });
    expect(document.activeElement).toBe(claudeTile);
    fireEvent.keyDown(claudeTile, { key: "Home" });
    expect(document.activeElement).toBe(kimiTile);
    fireEvent.keyDown(kimiTile, { key: "End" });
    expect(document.activeElement).toBe(claudeTile);
    fireEvent.click(claudeTile);
    expect(await screen.findByRole("region", { name: "Claude" })).toBeTruthy();
  });

  describe("reconnecting from the drawer", () => {
    /** Opens the lapsed account's drawer, beside a healthy one. */
    async function openLapsed() {
      const view = renderWidget(vi.fn(), [kimi, lapsedGrok]);
      const tile = screen.getByRole("button", {
        name: "Grok needs reconnecting, open to reconnect",
      });
      fireEvent.click(tile);
      const drawer = await screen.findByRole("region", { name: "Grok" });
      return { view, tile, drawer };
    }

    function rerenderWith(
      view: ReturnType<typeof renderWidget>,
      lapsed: AccountSnapshot,
    ): void {
      view.rerender(
        <Widget
          state={widgetState([kimi, lapsed])}
          onExpand={vi.fn()}
          onReconnect={reconnectAccount}
        />,
      );
    }

    it("offers a Reconnect only to an account that must be reconnected", async () => {
      await openLapsed();
      const drawer = screen.getByRole("region", { name: "Grok" });
      expect(within(drawer).getByText("Reconnect to resume checks.")).toBeTruthy();
      expect(within(drawer).getByRole("button", { name: "Reconnect Grok" })).toBeTruthy();
      // The tile itself still only opens the drawer.
      expect(reconnectAccount).not.toHaveBeenCalled();
      fireEvent.click(screen.getByRole("button", { name: /^Kimi/ }));
      const healthy = await screen.findByRole("region", { name: "Kimi" });
      expect(within(healthy).queryByRole("button", { name: /^Reconnect/ })).toBeNull();
    });

    it("grows the drawer to hold the reconnect line", async () => {
      await openLapsed();
      // The drawer's rows, its header and divider, and the 34 px line.
      expect(ipc.fitWidget).toHaveBeenLastCalledWith(218, "down");
    });

    it("reconnects as the full window does, busy until the account is checked", async () => {
      const { view, drawer } = await openLapsed();
      const { promise, resolve } = Promise.withResolvers<string | null>();
      reconnectAccount.mockReturnValueOnce(promise);
      fireEvent.click(within(drawer).getByRole("button", { name: "Reconnect Grok" }));
      expect(reconnectAccount).toHaveBeenCalledExactlyOnceWith("lapsed");
      const busy = within(drawer).getByRole("button", { name: "Reconnecting Grok" });
      expect(busy.getAttribute("aria-disabled")).toBe("true");
      expect(busy.textContent).toBe("Reconnecting…");
      // A press while busy asks nothing more of the host.
      fireEvent.click(busy);
      expect(reconnectAccount).toHaveBeenCalledOnce();
      // The host publishes Connecting while it checks the account again.
      rerenderWith(view, { ...lapsedGrok, connection_state: "connecting" });
      await act(async () => {
        resolve(null);
        await promise;
      });
      expect(within(drawer).getByText("Connecting")).toBeTruthy();
      expect(
        within(drawer)
          .getByRole("button", { name: "Reconnecting Grok" })
          .getAttribute("aria-disabled"),
      ).toBe("true");
      // Connected again, the drawer drops the line and shows the readings.
      rerenderWith(view, { ...lapsedGrok, connection_state: "connected" });
      await waitFor(() => {
        expect(within(drawer).queryByRole("button", { name: /^Reconnect/ })).toBeNull();
      });
    });

    it("says in the drawer why a reconnect the host refused did not start", async () => {
      const { drawer } = await openLapsed();
      reconnectAccount.mockResolvedValueOnce("Quota cannot reach its local storage.");
      fireEvent.click(within(drawer).getByRole("button", { name: "Reconnect Grok" }));
      expect((await within(drawer).findByRole("alert")).textContent).toBe(
        "Quota cannot reach its local storage.",
      );
      const again = within(drawer).getByRole("button", { name: "Reconnect Grok" });
      expect(again.getAttribute("aria-disabled")).toBe("false");
      // Trying again clears the old refusal.
      fireEvent.click(again);
      await waitFor(() => {
        expect(within(drawer).queryByRole("alert")).toBeNull();
      });
      expect(reconnectAccount).toHaveBeenCalledTimes(2);
    });

    it("reaches the button with Tab and still closes on Esc", async () => {
      const user = userEvent.setup();
      const { tile, drawer } = await openLapsed();
      within(drawer).getByRole("button", { name: "Close the details" }).focus();
      await user.tab();
      expect(document.activeElement).toBe(
        within(drawer).getByRole("button", { name: "Reconnect Grok" }),
      );
      await user.keyboard("{Escape}");
      await waitFor(() => {
        expect(screen.queryByRole("region", { name: "Grok" })).toBeNull();
      });
      expect(document.activeElement).toBe(tile);
    });
  });
});
