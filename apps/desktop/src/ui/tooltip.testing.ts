// Test helper (imported only by tests): reads an element's app tooltip the way a reader gets it.
import { act, fireEvent } from "@testing-library/react";
import { expect, vi } from "vitest";
import { TIP_DELAY, useTooltip } from "./Tooltip";

let point = 1000;

/** The pointer comes onto `el` and moves on it, as a hand does: an enter, then moves at new
 *  points (a hover the browser refreshes in place, with no move, shows nothing). */
export function hover(el: Element): void {
  fireEvent.pointerEnter(el);
  for (let i = 0; i < 2; i += 1) {
    point += 7;
    fireEvent.pointerMove(el, { screenX: point, screenY: point, clientX: point, clientY: point });
  }
}

/** Hovers `el` past the delay and returns its app tooltip, then leaves it. The element has no
 *  native `title`: that one outlived the click in WebKitGTK (T29). */
export function tipOf(el: Element): string | null {
  expect(el.hasAttribute("title")).toBe(false);
  vi.useFakeTimers();
  try {
    hover(el);
    act(() => vi.advanceTimersByTime(TIP_DELAY + 10));
    const text = useTooltip.getState().tip?.text ?? null;
    fireEvent.pointerLeave(el);
    act(() => vi.advanceTimersByTime(1000));
    return text;
  } finally {
    vi.useRealTimers();
  }
}
