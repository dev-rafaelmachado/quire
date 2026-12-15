// The app's own tooltip, in place of the native `title` where a click opens something on top.
// WebKitGTK schedules the native tooltip on hover and shows it after the click even when the
// `title` is gone by then, so a "Mostrar painel" tooltip stayed over the panel's ✕ (Iris, T29).
// Like the native one it shows on hover only (keyboard users have the aria-label and
// aria-keyshortcuts), and it never outlives an interaction: pointerdown, click, Esc, scroll, blur and an open panel
// all close it, and a pending one is cancelled the same way.
// Only a hand on the mouse shows one (T29r5). After a key or a focus moved by code, WebKit
// refreshes the hover in place once the layout changes (a panel closed by Esc, the focus back on
// its toggle): a pointerover on whatever lies under the resting pointer and a move at the same
// point. So after a key or a focus move nothing shows until the pointer really moves, and a move
// onto another element closes the tooltip even if its pointerleave never came.
import { useEffect, useLayoutEffect, useRef, useState, type FocusEvent, type PointerEvent } from "react";
import { createPortal } from "react-dom";
import { create } from "zustand";
import { KeyText } from "./KeyText";

interface Tip {
  text: string;
  rect: { top: number; bottom: number; left: number; width: number };
}

export const useTooltip = create<{ tip: Tip | null }>(() => ({ tip: null }));

/** Hover time before a tooltip shows (about the native one's). */
export const TIP_DELAY = 600;
/** Moving from one tooltip to the next within this time shows the next at once. */
const WARM = 300;

let timer: ReturnType<typeof setTimeout> | undefined;
let lastHidden = 0;
/** The element under the pointer whose tooltip is pending, shown, or held back by `still`. */
let anchor: { el: HTMLElement; text: string; held: boolean } | null = null;
/** Set by a key or a focus move, cleared by a pointer move to a new point: meanwhile no tooltip. */
let still = false;
/** Where the pointer last was, to tell a real move from a hover the browser refreshes in place. */
let lastPoint: string | null = null;

/** Closes the tooltip and cancels one that is about to show. */
export function hideTooltip(): void {
  clearTimeout(timer);
  timer = undefined;
  anchor = null;
  if (useTooltip.getState().tip !== null) {
    lastHidden = Date.now();
    useTooltip.setState({ tip: null });
  }
}

function schedule(el: HTMLElement, text: string, delay: number): void {
  clearTimeout(timer);
  const mine = { el, text, held: false };
  anchor = mine;
  timer = setTimeout(() => {
    timer = undefined;
    // An element under an open panel (inert), in a closed one (hidden) or gone shows nothing.
    if (!el.isConnected || el.closest("[inert], [hidden]")) return;
    // No hand on the mouse since a key or a focus move: wait for a real move (see `onMove`).
    if (still) {
      mine.held = true;
      return;
    }
    const r = el.getBoundingClientRect();
    useTooltip.setState({ tip: { text, rect: { top: r.top, bottom: r.bottom, left: r.left, width: r.width } } });
  }, delay);
}

type Handlers<E extends HTMLElement> = {
  onPointerEnter?: ((e: PointerEvent<E>) => void) | undefined;
  onPointerLeave?: ((e: PointerEvent<E>) => void) | undefined;
  onPointerDown?: ((e: PointerEvent<E>) => void) | undefined;
  onBlur?: ((e: FocusEvent<E>) => void) | undefined;
};

/** Event props that give an element the app tooltip, chained before the element's own. */
export function tooltipProps<E extends HTMLElement>(text: string | undefined, own: Handlers<E> = {}): Handlers<E> {
  if (!text) return own;
  return {
    onPointerEnter: (e) => {
      if (e.pointerType !== "touch") schedule(e.currentTarget, text, Date.now() - lastHidden < WARM ? 0 : TIP_DELAY);
      own.onPointerEnter?.(e);
    },
    onPointerLeave: (e) => {
      hideTooltip();
      own.onPointerLeave?.(e);
    },
    onPointerDown: (e) => {
      hideTooltip();
      own.onPointerDown?.(e);
    },
    onBlur: (e) => {
      hideTooltip();
      own.onBlur?.(e);
    },
  };
}

/** A pointer move: off the anchor it closes the tooltip (its pointerleave may never come); to a
 *  new point it ends `still` and lets a held tooltip show. */
function onMove(e: globalThis.PointerEvent): void {
  const point = `${e.screenX},${e.screenY}`;
  const moved = lastPoint !== null && point !== lastPoint;
  lastPoint = point;
  if (anchor && !(e.target instanceof Node && anchor.el.contains(e.target))) {
    hideTooltip();
    return;
  }
  if (!moved) return;
  still = false;
  if (anchor?.held) schedule(anchor.el, anchor.text, TIP_DELAY);
}

const MARGIN = 6;

/** Draws the one tooltip; mounted once, by the shell. Not announced: the element's own name
 *  (aria-label, aria-keyshortcuts or its text) already says what the tooltip says. */
export function TooltipLayer() {
  const tip = useTooltip((s) => s.tip);
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!tip || !el) {
      setPos(null);
      return;
    }
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    const left = Math.max(MARGIN, Math.min(tip.rect.left + tip.rect.width / 2 - w / 2, window.innerWidth - w - MARGIN));
    const below = tip.rect.bottom + MARGIN;
    setPos({ left, top: below + h > window.innerHeight - MARGIN ? tip.rect.top - h - MARGIN : below });
  }, [tip]);

  useEffect(() => {
    // Any key (Esc, a shortcut, an arrow that opens a menu), press, scroll, resize, focus move or
    // the window losing focus ends the tooltip, as with the native one; a key or a focus move
    // also holds the next one until the pointer moves.
    const onKey = () => {
      hideTooltip();
      still = true;
    };
    const onPress = (e: globalThis.PointerEvent) => {
      hideTooltip();
      lastPoint = `${e.screenX},${e.screenY}`;
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("focusin", onKey, true);
    window.addEventListener("pointerdown", onPress, true);
    window.addEventListener("pointermove", onMove, true);
    window.addEventListener("click", hideTooltip, true);
    window.addEventListener("scroll", hideTooltip, true);
    window.addEventListener("resize", hideTooltip);
    window.addEventListener("blur", hideTooltip);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("focusin", onKey, true);
      window.removeEventListener("pointerdown", onPress, true);
      window.removeEventListener("pointermove", onMove, true);
      window.removeEventListener("click", hideTooltip, true);
      window.removeEventListener("scroll", hideTooltip, true);
      window.removeEventListener("resize", hideTooltip);
      window.removeEventListener("blur", hideTooltip);
      hideTooltip();
      still = false;
      lastPoint = null;
    };
  }, []);

  if (!tip) return null;
  return createPortal(
    <div
      ref={ref}
      data-tooltip
      aria-hidden="true"
      className="pointer-events-none fixed z-[60] max-w-[360px] rounded-[var(--radius-md)] border border-line bg-panel px-2 py-1 text-xs break-words text-text shadow-lg"
      style={pos ? { left: pos.left, top: pos.top } : { left: 0, top: 0, visibility: "hidden" }}
    >
      <KeyText text={tip.text} />
    </div>,
    document.body,
  );
}
