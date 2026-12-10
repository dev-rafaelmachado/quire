import { useEffect } from "react";
import { useConflict } from "../conflict/store";
import { useEditor } from "../editor/store";
import { useSpecView } from "../spec-view/store";
import { useSeen } from "./store";

/** How long a version stays on screen, with every condition met, before it counts as seen. */
export const DWELL_MS = 1000;
const TICK_MS = 250;

/** The spec's Markdown files are the only ones marked (SEEN-06). */
export function eligible(name: string): boolean {
  return /\.(md|markdown)$/i.test(name) && !/[\\/]/.test(name);
}

/** Whether the file on screen is really being read now (A3b "visto"): the window is focused and
 *  visible, no dialog covers it, no conflict hides the version on disk and the reader has no
 *  unsaved buffer of it (SEEN-03). The file is the active tab's: a background tab is never here. */
export function readable(instanceId: number, name: string): boolean {
  if (typeof document === "undefined") return false;
  if (document.visibilityState !== "visible" || !document.hasFocus()) return false;
  if (document.querySelector('[aria-modal="true"], [role="alertdialog"]')) return false;
  const conflict = useConflict.getState();
  if (conflict.open || conflict.notice !== null || conflict.gone !== null) return false;
  const { buffer, dirty } = useEditor.getState();
  if (dirty && buffer && buffer.instanceId === instanceId && buffer.name === name) return false;
  return true;
}

/** Reports the version on screen as seen once it has stayed readable for `DWELL_MS`. A new
 *  version (live reload), another file or another copy starts over. */
export function useSeenMarker(instanceId: number | undefined, name: string | null, fingerprint: string | null): void {
  useEffect(() => {
    if (instanceId === undefined || name === null || !fingerprint || !eligible(name)) return;
    let since: number | null = null;
    let done = false;
    const tick = () => {
      if (done) return;
      if (!readable(instanceId, name)) {
        since = null;
        return;
      }
      const now = Date.now();
      since ??= now;
      if (now - since < DWELL_MS) return;
      done = true;
      window.clearInterval(timer);
      void useSeen.getState().markShown(instanceId, name, fingerprint, useSpecView.getState().origin);
    };
    const timer = window.setInterval(tick, TICK_MS);
    tick();
    return () => window.clearInterval(timer);
  }, [instanceId, name, fingerprint]);
}

/** `useSeenMarker` as an element, for the views where the file on disk is what is on screen. */
export function SeenMarker({ instanceId, name, fingerprint }: { instanceId: number | undefined; name: string | null; fingerprint: string | null }): null {
  useSeenMarker(instanceId, name, fingerprint);
  return null;
}
