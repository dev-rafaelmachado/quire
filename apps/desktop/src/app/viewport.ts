// The window's height in CSS pixels, for the parts that give way when the window is short (B7,
// T31). `window.innerHeight` already accounts for the app zoom, like `innerWidth` for the limits
// L1 and L2: it is read as it is, never divided by the zoom again (ZOM-06).
import { useSyncExternalStore } from "react";

function subscribe(onChange: () => void): () => void {
  window.addEventListener("resize", onChange);
  return () => window.removeEventListener("resize", onChange);
}

/** Below this height (CSS px, 960x700 is about 467 at 150%), the spec view gives the document
 *  more of the window: the metadata line starts closed and Ler / Editar / Dividir sit next to the
 *  tabs, so the text keeps at least about 60% of the window (T16 review). */
export const SHORT_HEIGHT = 600;

/** `window.innerHeight`: CSS pixels, already adjusted to the zoom (ZOM-06). */
export function useWindowHeight(): number {
  return useSyncExternalStore(subscribe, () => window.innerHeight);
}
