import { type KeyboardEvent as ReactKeyboardEvent, useCallback, useRef, useState } from "react";

export type Orientation = "horizontal" | "vertical";

/** A move inside a group: one step back or ahead, or to an end. */
export type RovingMove = "prev" | "next" | "first" | "last";

/** The move a key asks for in a group of this orientation, or null when it is not one (KBD-01). */
export function rovingMove(key: string, orientation: Orientation): RovingMove | null {
  if (key === "Home") return "first";
  if (key === "End") return "last";
  if (key === (orientation === "horizontal" ? "ArrowLeft" : "ArrowUp")) return "prev";
  if (key === (orientation === "horizontal" ? "ArrowRight" : "ArrowDown")) return "next";
  return null;
}

/** Index reached from `from` by `move` among `count` items, skipping disabled ones. Without
 *  `loop` the ends stop the move; with nothing to reach, `from` stays. */
export function rovingIndex(
  from: number,
  move: RovingMove,
  count: number,
  { loop = true, disabled = () => false }: { loop?: boolean; disabled?: (index: number) => boolean } = {},
): number {
  if (count <= 0) return from;
  if (move === "first" || move === "last") {
    const step = move === "first" ? 1 : -1;
    for (let i = move === "first" ? 0 : count - 1; i >= 0 && i < count; i += step) if (!disabled(i)) return i;
    return from;
  }
  const step = move === "next" ? 1 : -1;
  // From outside the group (nothing selected), the first step lands on an end.
  let i = from < 0 || from >= count ? (step > 0 ? -1 : count) : from;
  for (let tries = 0; tries < count; tries++) {
    i += step;
    if (i < 0 || i >= count) {
      if (!loop) return from;
      i = (i + count) % count;
    }
    if (!disabled(i)) return i;
  }
  return from;
}

/** What `onSelect` answers: `false`, or a promise of it, when the selection was refused, as when
 *  the user cancels leaving unsaved text (KBD-03). */
export type SelectResult = void | boolean | Promise<void | boolean>;

export interface RovingOptions<V extends string> {
  /** The values of the items, in the order on screen. */
  items: readonly V[];
  /** The selected item, if any; it holds the group's tab stop. */
  selected: V | null;
  orientation?: Orientation;
  loop?: boolean;
  disabled?: (value: V) => boolean;
  /** Selection follows focus (tabs, radios). Without it the keys only move the focus (menus). */
  followFocus?: boolean;
  onSelect?: (value: V) => SelectResult;
}

export interface ItemProps {
  tabIndex: 0 | -1;
  ref: (el: HTMLElement | null) => void;
  onKeyDown: (e: ReactKeyboardEvent<HTMLElement>) => void;
  onFocus: () => void;
}

export interface Roving<V extends string> {
  /** Props of the item `value`: one tab stop for the whole group (KBD-01). */
  item: (value: V) => ItemProps;
  /** Moves the focus to `value`. */
  focus: (value: V) => void;
  /** The item a move from the selected one reaches, or null when the move goes nowhere. */
  target: (move: RovingMove) => V | null;
  /** Selects `value`, focusing it unless `focus: false`. A refused selection puts the focus back
   *  on `restore`, or on the selected item (KBD-03). Resolves whether it went through. */
  select: (value: V, opts?: { focus?: boolean; restore?: Element | null }) => Promise<boolean>;
  /** Forgets where the focus last was, so the tab stop goes back to the selected item. */
  forget: () => void;
}

/** Roving tab index for a tab list, radio group or menu (WAI-ARIA APG): a single `tabIndex=0`,
 *  arrows by orientation, Home and End (KBD-01, KBD-05). */
export function useRovingFocus<V extends string>(options: RovingOptions<V>): Roving<V> {
  const { items, selected, orientation = "horizontal", loop = true, disabled, followFocus = true } = options;
  const latest = useRef(options);
  latest.current = options;
  const nodes = useRef(new Map<V, HTMLElement>());
  const refs = useRef(new Map<V, (el: HTMLElement | null) => void>());
  const [active, setActive] = useState<V | null>(null);

  const off = (v: V) => disabled?.(v) ?? false;
  const usable = (v: V | null): v is V => v !== null && items.includes(v) && !off(v);
  const firstUsable = items.find((v) => !off(v)) ?? null;
  // Tabs and radios keep the stop on the selection, so a refused move does not carry it away;
  // a menu keeps it where the focus went.
  const stop = followFocus
    ? usable(selected) ? selected : usable(active) ? active : firstUsable
    : usable(active) ? active : usable(selected) ? selected : firstUsable;

  const focus = useCallback((value: V) => nodes.current.get(value)?.focus(), []);

  const select = useCallback(async (value: V, opts: { focus?: boolean; restore?: Element | null } = {}) => {
    if (opts.focus !== false) nodes.current.get(value)?.focus();
    const onSelect = latest.current.onSelect;
    if (!onSelect) return true;
    const result = await onSelect(value);
    if (result !== false) return true;
    const now = latest.current.selected;
    const back = opts.restore ?? (now !== null ? nodes.current.get(now) : null);
    if (back instanceof HTMLElement && back.isConnected) back.focus();
    return false;
  }, []);

  const step = (from: number, move: RovingMove) =>
    rovingIndex(from, move, items.length, { loop, disabled: (n) => off(items[n] as V) });

  const target = (move: RovingMove): V | null => {
    const from = selected === null ? -1 : items.indexOf(selected);
    const i = step(from, move);
    return i === from ? null : (items[i] ?? null);
  };

  const item = (value: V): ItemProps => {
    let ref = refs.current.get(value);
    if (!ref) {
      ref = (el) => {
        if (el) nodes.current.set(value, el);
        else nodes.current.delete(value);
      };
      refs.current.set(value, ref);
    }
    return {
      tabIndex: value === stop ? 0 : -1,
      ref,
      onFocus: () => setActive(value),
      onKeyDown: (e) => {
        if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
        const move = rovingMove(e.key, orientation);
        if (!move) return;
        e.preventDefault();
        const from = items.indexOf(value);
        const i = step(from, move);
        const next = items[i];
        if (next === undefined || i === from) return;
        if (followFocus) void select(next);
        else focus(next);
      },
    };
  };

  const forget = useCallback(() => setActive(null), []);

  return { item, focus, target, select, forget };
}
