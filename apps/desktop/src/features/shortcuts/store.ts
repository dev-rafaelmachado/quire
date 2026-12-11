// The shortcut sheet (B4c, KTS-03): opened by `?` outside a text field or from the palette, and
// closed by Esc, its button or a click outside, the focus going back to what had it.
import { create } from "zustand";
import { editable } from "../../ui/shortcuts";

/** Where the focus goes when what opened the sheet is gone: the top bar's search field. */
const FALLBACK = "[data-find-field]";

/** The panels of a narrow window are modal dialogs too, but the sheet opens over them. */
const PANELS = new Set(["shell-side", "shell-right"]);

interface SheetState {
  open: boolean;
}

export const useSheet = create<SheetState>(() => ({ open: false }));

let opener: HTMLElement | null = null;

/** Opens the sheet; `from` gets the focus back on close (the palette passes what had the focus
 *  before it opened, since its own field is gone by then). */
export function openSheet(from: Element | null = document.activeElement): void {
  if (useSheet.getState().open) return;
  opener = from instanceof HTMLElement && from !== document.body ? from : null;
  useSheet.setState({ open: true });
}

/** Closes the sheet and gives the focus back, or to the search field when the opener left. */
export function closeSheet(): void {
  if (!useSheet.getState().open) return;
  const back = opener;
  opener = null;
  useSheet.setState({ open: false });
  const usable = back !== null && back.isConnected && !back.closest("[inert], [hidden]");
  (usable ? back : document.querySelector<HTMLElement>(FALLBACK))?.focus({ preventScroll: true });
}

type KeyLike = Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "metaKey">;

/** Whether a key press is `?`: whatever Shift it took, and through AltGr (Ctrl+Alt on Windows)
 *  on layouts that type it so; never with Ctrl or Alt alone, nor Meta. */
export function isSheetKey(e: KeyLike): boolean {
  return e.key === "?" && !e.metaKey && e.ctrlKey === e.altKey;
}

/** Whether a modal dialog other than a narrow window's panel is open (the palette, unsaved
 *  changes, a conflict): `?` is then theirs, or just a character. */
function otherModal(): boolean {
  return [...document.querySelectorAll('[aria-modal="true"]')].some((el) => !PANELS.has(el.id));
}

/** `?` anywhere in the window, except in a text field or the editor (KTS-04), on a key another
 *  handler already took, or under another modal dialog. */
export function installSheetKey(target: Window): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (e.defaultPrevented || !isSheetKey(e) || editable(e.target)) return;
    if (useSheet.getState().open || otherModal()) return;
    e.preventDefault();
    openSheet();
  };
  target.addEventListener("keydown", onKey);
  return () => target.removeEventListener("keydown", onKey);
}
