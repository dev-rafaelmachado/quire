// Test helper (imported only by tests): reads an element's app tooltip the way a reader gets it.
import { act, fireEvent } from "@testing-library/react";
import { expect, vi } from "vitest";
import { TIP_DELAY, useTooltip } from "./Tooltip";

/** Hovers `el` past the delay and returns its app tooltip, then leaves it. The element has no
 *  native `title`: that one outlived the click in WebKitGTK (T29). */
export function tipOf(el: Element): string | null {
  expect(el.hasAttribute("title")).toBe(false);
  vi.useFakeTimers();
  try {
    fireEvent.pointerEnter(el);
    act(() => vi.advanceTimersByTime(TIP_DELAY + 10));
    const text = useTooltip.getState().tip?.text ?? null;
    fireEvent.pointerLeave(el);
    act(() => vi.advanceTimersByTime(1000));
    return text;
  } finally {
    vi.useRealTimers();
  }
}
