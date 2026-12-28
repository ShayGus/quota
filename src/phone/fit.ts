/**
 * How the page fits one screen.
 *
 * The rows are measured in each look, roomiest first, and the first look that
 * holds everything whole is used. When none does, the token counts fold into
 * one row; when that is not enough, accounts move to further pages. A row that
 * is taller than a screen of its own makes the page scroll.
 *
 * Nothing here knows what a row says: it measures what the browser laid out,
 * so any text size, font or phone gets the same treatment.
 */
import { useLayoutEffect, useState, type RefObject } from "react";

/** The looks, roomiest first. `list` has two limits a line, `single` one. */
type Look = "big" | "roomy" | "list" | "single";

/** What the page shows. */
export interface Plan {
  readonly look: Look;
  /** Whether times are cut to their first unit: `3d` for `3d 21h`. */
  readonly brief: boolean;
  readonly folded: boolean;
  /** The index of each page's first row. One page holds every row. */
  readonly starts: readonly number[];
}

type Style = Pick<Plan, "look" | "brief">;

const BIG: Style = { look: "big", brief: false };
const ROOMY: Style = { look: "roomy", brief: false };
/** What is tried after them. The last look wraps, so it always holds its text. */
const TIGHT: readonly Style[] = [
  { look: "list", brief: false },
  { look: "list", brief: true },
  { look: "roomy", brief: true },
  { look: "single", brief: false },
  { look: "single", brief: true },
];

const FIRST: Plan = { look: "list", brief: false, folded: false, starts: [0] };

/** The parts the measurement reads, by their `data-part`. */
type Part = "top" | "row" | "more" | "tokens" | "table" | "fold" | "whole";

/** Measures the page in `frame` after every change of it or of the screen. */
export function useFit(frame: RefObject<HTMLElement | null>): Plan {
  const [plan, setPlan] = useState<Plan>(FIRST);
  useLayoutEffect(() => {
    const element = frame.current;
    if (element === null) return;
    const fit = (): void => {
      const next = measured(element);
      setPlan((last) => (isSame(last, next) ? last : next));
    };
    fit();
    // The frame is as tall as the screen; its top grows with the text size.
    const observer = new ResizeObserver(fit);
    observer.observe(element);
    for (const top of parts(element, "top")) observer.observe(top);
    return () => {
      observer.disconnect();
    };
  });
  return plan;
}

function isSame(a: Plan, b: Plan): boolean {
  return (
    a.look === b.look &&
    a.brief === b.brief &&
    a.folded === b.folded &&
    a.starts.join() === b.starts.join()
  );
}

/** Tries each look on the page itself, then puts back what it found. */
function measured(frame: HTMLElement): Plan {
  const before = { look: frame.dataset["look"], times: frame.dataset["times"] };
  frame.dataset["measuring"] = "";
  try {
    return planFor(frame);
  } finally {
    delete frame.dataset["measuring"];
    frame.dataset["look"] = before.look;
    frame.dataset["times"] = before.times;
  }
}

function planFor(frame: HTMLElement): Plan {
  const measure = (style: Style): Sizes | null => {
    frame.dataset["look"] = style.look;
    frame.dataset["times"] = style.brief ? "brief" : "full";
    return parts(frame, "whole").some(isCut) ? null : sizes(frame);
  };
  const tight = TIGHT.map((style) => ({ style, size: measure(style) }));
  const roomy = { style: ROOMY, size: measure(ROOMY) };
  const big = { style: BIG, size: measure(BIG) };
  for (const folded of [false, true]) {
    // Beside a folded table the largest look would only leave gaps.
    for (const { style, size } of [...(folded ? [] : [big]), roomy, ...tight]) {
      if (size === null) continue;
      if (sum(size.rows) + (folded ? size.fold : size.tokens) <= size.room) {
        return { ...style, folded, starts: [0] };
      }
    }
  }
  const found = tight.find(({ size }) => size !== null && holdsEachRow(size));
  if (found?.size != null) {
    return { ...found.style, folded: true, starts: pageStarts(found.size) };
  }
  // A row too tall for any screen of its own: its page scrolls.
  const last: Style = { look: "single", brief: true };
  measure(last);
  return { ...last, folded: true, starts: pageStarts(sizes(frame)) };
}

interface Sizes {
  readonly rows: readonly number[];
  readonly more: number;
  /** Endless while the table is wider than the page, so it folds. */
  readonly tokens: number;
  readonly fold: number;
  /** What the screen leaves under the page's top. */
  readonly room: number;
}

function sizes(frame: HTMLElement): Sizes {
  const heights = (part: Part): readonly number[] =>
    parts(frame, part).map((element) => element.getBoundingClientRect().height);
  const style = getComputedStyle(frame);
  return {
    rows: heights("row"),
    more: Math.max(0, ...heights("more")),
    tokens: parts(frame, "table").some(isCut) ? Infinity : sum(heights("tokens")),
    fold: sum(heights("fold")),
    room:
      frame.getBoundingClientRect().height -
      parseFloat(style.paddingTop) -
      parseFloat(style.paddingBottom) -
      sum(heights("top")),
  };
}

/** Whether every row has room on a page with the rows that lead on. */
function holdsEachRow({ rows, more, fold, room }: Sizes): boolean {
  return Math.max(0, ...rows) + more + fold <= room;
}

/** As many rows a page as fit, and never fewer than one. */
function pageStarts({ rows, more, fold, room }: Sizes): readonly number[] {
  const starts = [0];
  let used = 0;
  rows.forEach((height, index) => {
    if (used > 0 && used + height + more + fold > room) {
      starts.push(index);
      used = 0;
    }
    used += height;
  });
  return starts;
}

function parts(frame: HTMLElement, part: Part): readonly HTMLElement[] {
  return [...frame.querySelectorAll<HTMLElement>(`[data-part="${part}"]`)];
}

/** Whether an element's text is wider than the room it has. */
function isCut(element: HTMLElement): boolean {
  return element.scrollWidth > element.clientWidth + 1;
}

function sum(values: readonly number[]): number {
  return values.reduce((total, value) => total + value, 0);
}
