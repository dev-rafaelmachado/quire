// Back and forward (REF-07, TD-28): positions of the center column kept in memory only, at most
// 100 each way. A navigation by reference pushes where the reader was; going back restores the
// spec, the copy, the file and the scroll position. Every move passes the unsaved-changes guard
// (SAV-06), and a position whose spec or copy is gone is skipped with a notice. The home screen
// with the queue ("Precisa de mim", A2b) is a position too: no spec, so going back from a spec
// opened from the queue returns to it (QUE-02).
import { create } from "zustand";
import { t } from "../../lib/i18n";
import { displayed } from "../spec-view/labels";
import { currentScrollTop, OTHERS, useSpecView } from "../spec-view/store";
import { guard } from "../unsaved/store";
import { useWorkspace } from "../workspace/store";

export interface Location {
  /** `null`: the home screen with the queue. */
  specId: number | null;
  instanceId: number | null;
  file: string | null;
  /** Line to highlight (a followed reference). */
  line: number | null;
  anchor: string | null;
  /** Scroll position (a remembered place). */
  scrollTop: number | null;
}

const LIMIT = 100;

interface NavigationState {
  back: Location[];
  forward: Location[];
  /** Goes to `to`, remembering where the reader is. */
  goTo: (to: Omit<Location, "scrollTop"> & { scrollTop?: number | null }) => void;
  goBack: () => void;
  goForward: () => void;
  clear: () => void;
}

/** The home screen with the queue; its filters, focus and scroll live in the queue store. */
export const QUEUE_LOCATION: Location = { specId: null, instanceId: null, file: null, line: null, anchor: null, scrollTop: null };

/** Where the center column is now: the queue with nothing open, `null` while a spec loads or
 *  with the preferences open. */
export function here(): Location | null {
  const v = useSpecView.getState();
  if (v.specId === null || !v.detail) {
    const ws = useWorkspace.getState();
    return ws.selectedSpecId === null && !ws.prefsOpen ? QUEUE_LOCATION : null;
  }
  const instance = displayed(v.detail);
  return { specId: v.specId, instanceId: instance?.id ?? null, file: v.file, line: null, anchor: null, scrollTop: currentScrollTop() };
}

function exists(l: Location): boolean {
  if (l.specId === null) return true;
  const spec = useWorkspace.getState().projects.flatMap((p) => p.specs).find((s) => s.id === l.specId);
  if (!spec) return false;
  return l.instanceId === null || spec.instances.some((i) => i.id === l.instanceId);
}

/** Shows `l`: the spec, its copy, the file and the position. */
async function show(l: Location): Promise<void> {
  const ws = useWorkspace.getState();
  ws.setPrefsOpen(false);
  const specId = l.specId;
  if (specId === null) {
    ws.select(null);
    return;
  }
  const view = useSpecView.getState();
  view.requestPosition({ line: l.line, anchor: l.anchor, scrollTop: l.scrollTop, of: l.file === null ? null : { instanceId: l.instanceId, file: l.file } });
  if (ws.selectedSpecId === specId && view.detail) {
    const current = view.detail.spec.instances[view.detail.instanceIndex]?.id;
    if (l.instanceId !== null && current !== l.instanceId) await view.switchInstance(l.instanceId);
    if (l.file !== null && l.file !== useSpecView.getState().file) await useSpecView.getState().showFile(l.file);
    else if (l.file === useSpecView.getState().file) {
      // Same file: the position request alone moves the view; bump it so the effect runs.
      useSpecView.setState((s) => ({ scrollRequest: s.scrollRequest + 1 }));
    }
  } else {
    useSpecView.setState(({ chosen }) => ({
      chosen: l.instanceId !== null ? { ...chosen, [specId]: l.instanceId } : chosen,
      requestedTab: l.file === OTHERS ? null : l.file,
    }));
    ws.select(specId);
  }
}

function capped(list: Location[], l: Location): Location[] {
  return [...list, l].slice(-LIMIT);
}

/** Pushes where the reader is before another navigation takes them away (search results, the
 *  palette, the command line); the caller already passed the guard. */
export function remember(): void {
  const from = here();
  if (from) useNavigation.setState((s) => ({ back: capped(s.back, from), forward: [] }));
}

export const useNavigation = create<NavigationState>((set, get) => ({
  back: [],
  forward: [],
  goTo: (to) => {
    guard(async () => {
      const from = here();
      if (from) set({ back: capped(get().back, from), forward: [] });
      await show({ ...to, scrollTop: to.scrollTop ?? null });
    });
  },
  goBack: () => {
    guard(async () => {
      let { back, forward } = get();
      const from = here();
      let skipped = false;
      while (back.length > 0) {
        const target = back[back.length - 1] as Location;
        back = back.slice(0, -1);
        if (!exists(target)) {
          skipped = true;
          continue;
        }
        if (from) forward = capped(forward, from);
        set({ back, forward });
        await show(target);
        if (skipped) useSpecView.getState().setNotice(t("navigation.skipped"));
        return;
      }
      set({ back });
      if (skipped) useSpecView.getState().setNotice(t("navigation.skipped"));
    });
  },
  goForward: () => {
    guard(async () => {
      let { back, forward } = get();
      const from = here();
      let skipped = false;
      while (forward.length > 0) {
        const target = forward[forward.length - 1] as Location;
        forward = forward.slice(0, -1);
        if (!exists(target)) {
          skipped = true;
          continue;
        }
        if (from) back = capped(back, from);
        set({ back, forward });
        await show(target);
        if (skipped) useSpecView.getState().setNotice(t("navigation.skipped"));
        return;
      }
      set({ forward });
      if (skipped) useSpecView.getState().setNotice(t("navigation.skipped"));
    });
  },
  clear: () => set({ back: [], forward: [] }),
}));

/** Alt+← and Alt+→, and the side buttons of the mouse (REF-07). */
export function installNavigationKeys(target: Window): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (!e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    if (e.key === "ArrowLeft") {
      e.preventDefault();
      useNavigation.getState().goBack();
    } else if (e.key === "ArrowRight") {
      e.preventDefault();
      useNavigation.getState().goForward();
    }
  };
  const onMouse = (e: MouseEvent) => {
    if (e.button === 3) {
      e.preventDefault();
      useNavigation.getState().goBack();
    } else if (e.button === 4) {
      e.preventDefault();
      useNavigation.getState().goForward();
    }
  };
  target.addEventListener("keydown", onKey);
  target.addEventListener("mouseup", onMouse);
  return () => {
    target.removeEventListener("keydown", onKey);
    target.removeEventListener("mouseup", onMouse);
  };
}
