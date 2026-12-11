// The way back to "Precisa de mim" (A2b): the fixed entry at the top of the sidebar, Alt+Home
// and the palette all go through `goHome`. The queue is a position of the back and forward
// history (QUEUE_LOCATION), so whatever was on screen is remembered first and Alt+← returns
// to it; already on the queue, nothing is pushed.
import { useColumns } from "../../app/columns";
import { useWindowHeight } from "../../app/viewport";
import { remember } from "../navigation/store";
import { ariaKeys, keysText } from "../shortcuts/catalog";
import { useResume } from "../resume/store";
import { useSearch } from "../search/store";
import { guard } from "../unsaved/store";
import { useWorkspace } from "../workspace/store";

/** The shortcut, as written in the interface and for `aria-keyshortcuts`. Alt+Home, like a
 *  browser's home page, next to Alt+← and Alt+→ of the history; no AltGr or system binding. */
export const HOME_SHORTCUT = { keys: keysText("home"), aria: ariaKeys("home") } as const;

/** How much the home screen puts above the queue, so its first card shows without scrolling in
 *  a short window (T31: 960x700 at 130% and 150% left the queue under the fold):
 *  - `full`: "Continuar" and 4 recents, then "Ver mais";
 *  - `short`: "Continuar" and 2 recents, then "Ver mais";
 *  - `compact`: "Continuar" alone, the recents behind "Ver mais" next to its title, a gone
 *    copy folded into its one-line card, and tighter spacing above the queue.
 *  Every recent kept (8 by default, RES-01) stays a click away in all three. */
export type HomeFit = "full" | "short" | "compact";

/** Below this window height (CSS px), the home screen is `short`. */
export const HOME_SHORT = 680;
/** Below this window height (CSS px), the home screen is `compact`. */
export const HOME_COMPACT = 560;

/** The fit for a window `height` in CSS pixels: `innerHeight`, already zoomed (ZOM-06). */
export function homeFit(height: number): HomeFit {
  return height < HOME_COMPACT ? "compact" : height < HOME_SHORT ? "short" : "full";
}

/** Reactive `homeFit` of the window. */
export function useHomeFit(): HomeFit {
  return homeFit(useWindowHeight());
}

/** Whether the center column shows the queue now. */
export function queueShowing(s: { selectedSpecId: number | null; prefsOpen: boolean; searchOpen: boolean; blank: boolean }): boolean {
  return s.selectedSpecId === null && !s.prefsOpen && !s.searchOpen && !s.blank;
}

/** Reactive `queueShowing` for the sidebar entry. */
export function useQueueShowing(): boolean {
  const selectedSpecId = useWorkspace((s) => s.selectedSpecId);
  const prefsOpen = useWorkspace((s) => s.prefsOpen);
  const searchOpen = useSearch((s) => s.open);
  const blank = useResume((s) => s.blank);
  return queueShowing({ selectedSpecId, prefsOpen, searchOpen, blank });
}

/** Shows the queue, through the unsaved-changes guard; the drawer of a narrow window closes. */
export function goHome(): void {
  guard(() => {
    const ws = useWorkspace.getState();
    // Already on the queue: no second copy of it in the history.
    const onQueue = queueShowing({ selectedSpecId: ws.selectedSpecId, prefsOpen: ws.prefsOpen, searchOpen: useSearch.getState().open, blank: useResume.getState().blank });
    if (!onQueue) remember();
    useSearch.getState().setOpen(false);
    useResume.setState({ blank: false });
    ws.setPrefsOpen(false);
    ws.select(null);
    if (useColumns.getState().open !== null) useColumns.getState().setOpen(null);
  });
}

/** Whether a key press is the home shortcut. */
export function isHomeKey(e: Pick<KeyboardEvent, "key" | "altKey" | "ctrlKey" | "metaKey" | "shiftKey">): boolean {
  return e.key === "Home" && e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey;
}

/** Alt+Home from anywhere in the window. */
export function installHomeKey(target: Window): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (e.defaultPrevented || !isHomeKey(e)) return;
    e.preventDefault();
    goHome();
  };
  target.addEventListener("keydown", onKey);
  return () => target.removeEventListener("keydown", onKey);
}
