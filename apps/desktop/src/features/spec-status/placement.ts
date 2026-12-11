import { type CSSProperties, type RefObject, useLayoutEffect, useState } from "react";

/** Gap between the button and its menu, as `top-[calc(100%+4px)]`. */
const GAP = 4;
/** Room kept free at the window's edges. */
const EDGE = 4;

/** Where a menu of the strip opens when the strip sits in the scrolling "Estado e ações" panel
 *  of a short window (`[data-controls-scroll]`, T23). There an absolute menu would be cut by the
 *  panel and only reachable by scrolling it, so it is placed in the window instead (fixed): under
 *  its button, or over it when the window has no room below, right-aligned with it, and never
 *  taller than the window. It follows the button when the panel scrolls or the window resizes.
 *  Anywhere else it returns `undefined` and the menu keeps its own absolute place. */
export function useMenuPlacement(open: boolean, anchor: RefObject<HTMLElement | null>, menu: RefObject<HTMLElement | null>): CSSProperties | undefined {
  const [style, setStyle] = useState<CSSProperties | undefined>(undefined);
  useLayoutEffect(() => {
    const button = anchor.current;
    const panel = button?.closest<HTMLElement>("[data-controls-scroll]");
    if (!open || !button || !panel) {
      setStyle(undefined);
      return;
    }
    const place = () => {
      const r = button.getBoundingClientRect();
      const height = menu.current?.offsetHeight ?? 0;
      const below = window.innerHeight - r.bottom - GAP - EDGE;
      const above = r.top - GAP - EDGE;
      const top = height <= below || below >= above ? r.bottom + GAP : Math.max(EDGE, r.top - GAP - height);
      setStyle({
        position: "fixed",
        top,
        right: Math.max(EDGE, window.innerWidth - r.right),
        maxHeight: Math.max(0, window.innerHeight - top - EDGE),
        overflowY: "auto",
      });
    };
    place();
    panel.addEventListener("scroll", place, { passive: true });
    window.addEventListener("resize", place);
    return () => {
      panel.removeEventListener("scroll", place);
      window.removeEventListener("resize", place);
    };
  }, [open, anchor, menu]);
  return style;
}
