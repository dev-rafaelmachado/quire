// The way back to "Precisa de mim" (A2b): the fixed entry at the top of the sidebar, Alt+Home
// and the palette all go through `goHome`. The queue is a position of the back and forward
// history (QUEUE_LOCATION), so whatever was on screen is remembered first and Alt+← returns
// to it; already on the queue, nothing is pushed.
import { useColumns } from "../../app/columns";
import { remember } from "../navigation/store";
import { useResume } from "../resume/store";
import { useSearch } from "../search/store";
import { guard } from "../unsaved/store";
import { useWorkspace } from "../workspace/store";

/** The shortcut, as written in the interface and for `aria-keyshortcuts`. Alt+Home, like a
 *  browser's home page, next to Alt+← and Alt+→ of the history; no AltGr or system binding. */
export const HOME_SHORTCUT = { keys: "Alt+Home", aria: "Alt+Home" } as const;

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
