// Adaptive layout (B7, LAY-01..LAY-07). Two limits in CSS pixels of `window.innerWidth`, which
// already accounts for the zoom (nothing is divided by the zoom factor again):
// - below L1 the right column is a panel over the content, opened on demand;
// - below L2 the sidebar is a drawer, opened on demand.
// Only an explicit click on collapse is kept (`navigation.json`, LAY-05); a narrow window shows
// the panels without touching the preference, and an open panel lives in memory only.
import { create } from "zustand";
import { ariaKeys, keysText } from "../features/shortcuts/catalog";
import { commands, type Navigation } from "../lib/ipc";

/** Right column becomes an overlay panel below this width (design.md, B7). */
export const L1 = 1100;
/** Sidebar becomes a drawer below this width (design.md, B7). */
export const L2 = 800;

export type Column = "side" | "right";

/** Shortcuts: `Ctrl+B` for the sidebar and `Ctrl+Shift+B` for the right column. Not
 *  `Ctrl+Alt+B`: on Windows AltGr arrives as Ctrl+Alt, so a layout that types a character with
 *  AltGr+B (Hungarian `{`, for one) would toggle the panel while typing; Linux desktops also
 *  take Ctrl+Alt+letter for their own bindings. Ctrl+B is free in CodeMirror off macOS, and
 *  the handler prevents WebKitGTK's "toggle bold" in editable content. */
export const SHORTCUTS: Readonly<Record<Column, { keys: string; aria: string }>> = {
  side: { keys: keysText("sidebar"), aria: ariaKeys("sidebar") },
  right: { keys: keysText("rightColumn"), aria: ariaKeys("rightColumn") },
};

/** Which column a key event toggles, if any. */
export function shortcutColumn(e: Pick<KeyboardEvent, "ctrlKey" | "metaKey" | "altKey" | "shiftKey" | "key">): Column | null {
  if (!(e.ctrlKey || e.metaKey) || e.altKey || e.key.toLowerCase() !== "b") return null;
  return e.shiftKey ? "right" : "side";
}

/** How a column is shown at `width`. */
export type ColumnMode = "docked" | "collapsed" | "overlay" | "closed";

export function columnMode(column: Column, width: number, collapsed: boolean, open: Column | null): ColumnMode {
  const narrow = width < (column === "side" ? L2 : L1);
  if (narrow) return open === column ? "overlay" : "closed";
  return collapsed ? "collapsed" : "docked";
}

export interface Collapsed {
  side: boolean;
  right: boolean;
}

interface ColumnsState {
  /** The reader's explicit choice, kept in `navigation.json` (LAY-05). */
  collapsed: Collapsed;
  /** The column shown as an overlay in a narrow window; memory only. */
  open: Column | null;
  /** Collapse or expand a column by an explicit click or shortcut; the choice is saved. */
  setCollapsed: (column: Column, value: boolean) => void;
  setOpen: (column: Column | null) => void;
  /** Reads the saved choice once; a choice made before the read wins. */
  load: () => Promise<void>;
}

let touched = false;
let loading: Promise<void> | null = null;
let writes: Promise<unknown> = Promise.resolve();

function toLayout(c: Collapsed): Navigation["layout"] {
  return { sidebarCollapsed: c.side, rightCollapsed: c.right };
}

/** Writes the choice; the patch leaves the rest of the navigation as it is. Writes run one after the
 *  other; a failure is shown in the status bar by the backend (USR-08). */
function save(c: Collapsed): void {
  writes = writes.then(async () => {
    try {
      await commands.updateNavigation({ layout: toLayout(c) });
    } catch {
      // Reported in the status bar by the `user-state://status` event; the choice stays in memory.
    }
  });
}

export const useColumns = create<ColumnsState>((set, get) => ({
  collapsed: { side: false, right: false },
  open: null,
  setCollapsed: (column, value) => {
    touched = true;
    const next = { ...get().collapsed, [column]: value };
    set({ collapsed: next });
    save(next);
  },
  setOpen: (open) => set({ open }),
  load: () => {
    loading ??= (async () => {
      try {
        const nav = await commands.getNavigation();
        const layout = nav?.layout;
        if (!touched && layout) set({ collapsed: { side: layout.sidebarCollapsed, right: layout.rightCollapsed } });
      } catch {
        // No saved state (or none readable): both columns shown.
      }
    })();
    return loading;
  },
}));

/** Whether the right column is open as a panel over the content. The panel brings its own close
 *  button, so what is inside shows none (LZO-04). */
export function useOverContent(): boolean {
  return useColumns((s) => s.open === "right");
}

/** Shows the right column, for a click that asks for its content (LZO-02): the panel over the
 *  content below L1, the docked column otherwise. Expanding a collapsed column is kept, like the
 *  toggle button does. */
export function showRight(): void {
  const { collapsed, open, setCollapsed, setOpen } = useColumns.getState();
  const mode = columnMode("right", window.innerWidth, collapsed.right, open);
  if (mode === "closed") setOpen("right");
  else if (mode === "collapsed") setCollapsed("right", false);
}

/** Waits for pending writes (tests). */
export function settled(): Promise<unknown> {
  return writes;
}

/** Back to a first start (tests). */
export function resetColumns(): void {
  touched = false;
  loading = null;
  writes = Promise.resolve();
  useColumns.setState({ collapsed: { side: false, right: false }, open: null });
}
