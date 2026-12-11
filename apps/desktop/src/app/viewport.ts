// The window's height in CSS pixels, for the parts that give way when the window is short (B7,
// T31). `window.innerHeight` already accounts for the app zoom, like `innerWidth` for the limits
// L1 and L2: it is read as it is, never divided by the zoom again (ZOM-06).
import { useSyncExternalStore } from "react";

function subscribe(onChange: () => void): () => void {
  window.addEventListener("resize", onChange);
  return () => window.removeEventListener("resize", onChange);
}

/** `window.innerHeight`: CSS pixels, already adjusted to the zoom (ZOM-06). */
export function useWindowHeight(): number {
  return useSyncExternalStore(subscribe, () => window.innerHeight);
}
