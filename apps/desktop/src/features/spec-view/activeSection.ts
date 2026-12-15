import { type RefObject, useEffect } from "react";
import { type Jump, useSpecView } from "./store";

/** A heading of the rendered file as measured in the scroll area. */
export interface HeadingBox {
  id: string;
  /** Top of the heading, in viewport pixels. */
  top: number;
  /** False inside a collapsed section (no layout box). */
  visible: boolean;
}

/**
 * The outline entry to highlight (VIW-05, DEB-14): the last visible outline heading whose top
 * has passed `line`; before the first one passes (top of the file), the first visible outline
 * heading. Headings outside the outline (the h1, h4+) and hidden ones never count.
 */
export function pickActive(boxes: readonly HeadingBox[], outline: readonly string[], line: number): string | null {
  const ids = new Set(outline);
  const shown = boxes.filter((b) => b.visible && ids.has(b.id));
  let current: string | null = null;
  for (const b of shown) {
    if (b.top <= line) current = b.id;
    else break;
  }
  return current ?? shown[0]?.id ?? outline[0] ?? null;
}

/** Whether the section of a jump is still the active one (AJU-02): while the column stands where
 *  the jump left it. A jump puts its line in the middle of the column, and the last sections can
 *  not reach the top, so there the position alone would name a section above the destination. */
export function holdsJump(jump: Jump, boxes: readonly HeadingBox[], scrollTop: number): boolean {
  return (jump.top === null || Math.abs(scrollTop - jump.top) < 1) && boxes.some((b) => b.id === jump.id && b.visible);
}

/** How far below the top of the scroll area a heading counts as passed. */
const OFFSET = 24;

/**
 * Keeps the active section in sync with the scroll position of `scroller`, measured right away
 * (first render, restored scroll positions) and on every scroll. The section of a jump stays
 * until the reader scrolls.
 */
export function useActiveSection(
  scroller: RefObject<HTMLElement | null>,
  outline: readonly { id: string }[],
  onChange: (id: string | null) => void,
  deps: readonly unknown[],
): void {
  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    let frame = 0;
    const update = () => {
      frame = 0;
      const line = el.getBoundingClientRect().top + OFFSET;
      const boxes = [...el.querySelectorAll<HTMLElement>(".md-heading[id]")].map((h) => ({
        id: h.id,
        top: h.getBoundingClientRect().top,
        visible: h.getClientRects().length > 0,
      }));
      const { jump } = useSpecView.getState();
      if (jump && holdsJump(jump, boxes, el.scrollTop)) {
        onChange(jump.id);
        return;
      }
      if (jump) useSpecView.setState({ jump: null });
      onChange(pickActive(boxes, outline.map((e) => e.id), line));
    };
    const onScroll = () => {
      if (!frame) frame = requestAnimationFrame(update);
    };
    el.addEventListener("scroll", onScroll, { passive: true });
    update();
    return () => {
      el.removeEventListener("scroll", onScroll);
      if (frame) cancelAnimationFrame(frame);
    };
    // The caller lists what changes the layout in `deps`.
  }, [scroller, outline, onChange, ...deps]);
}
