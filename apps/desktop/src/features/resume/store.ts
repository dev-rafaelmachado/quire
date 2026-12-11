// "Retomar de onde parei" (A2c): the recent specs of the home screen, by identity (R3), and what
// the app does when it opens (RES-02). A recent whose copy is gone is never followed on its own:
// the card says so and offers the other copies of the same spec, for the reader to choose (RES-04).
import { create } from "zustand";
import { asCmdError, type CmdError, commands, type CopyRef, type OnOpenView, type ResumeItem, type ResumeView } from "../../lib/ipc";
import { useNavigation } from "../navigation/store";
import { useWorkspace } from "../workspace/store";

interface ResumeState {
  /** The last answer; `null` until one arrived. */
  view: ResumeView | null;
  error: CmdError | null;
  /** "Ao abrir: Vazio" (RES-02): the center column stays blank until the reader goes home. */
  blank: boolean;
  /** At startup, until "Ao abrir" is known (or dropped): the center column stays empty rather
   *  than flash the home screen before "Vazio" or the last spec replaces it (RES-02). */
  starting: boolean;
  load: () => Promise<void>;
  /** Opens a copy of a recent: its own when available, or an alternative the reader chose. */
  open: (item: ResumeItem, copy: CopyRef) => void;
  /** "Remover dos recentes". */
  forget: (item: ResumeItem) => Promise<void>;
  goHome: () => void;
}

/** Where the recents come from; the `?demo=resume*` hooks swap it for synthetic data. */
export interface ResumeSource {
  get: () => Promise<ResumeView>;
  visit: (instanceId: number, file: string | null) => Promise<void>;
  forget: (project: string, spec: string) => Promise<void>;
}

const ipcSource: ResumeSource = {
  get: () => commands.getResume(),
  visit: async (instanceId, file) => {
    await commands.recordVisit(instanceId, file);
  },
  forget: async (project, spec) => {
    await commands.forgetRecent(project, spec);
  },
};
let source: ResumeSource = ipcSource;

export function setResumeSource(next: ResumeSource | null): void {
  source = next ?? ipcSource;
}

export function resumeSource(): ResumeSource {
  return source;
}

// Answers in order: only the last request is kept.
let seq = 0;

function goToCopy(copy: CopyRef, file: string | null): void {
  useNavigation.getState().goTo({ specId: copy.specId, instanceId: copy.instanceId, file, line: null, anchor: null });
}

export const useResume = create<ResumeState>((set, get) => ({
  view: null,
  error: null,
  blank: false,
  starting: true,
  load: async () => {
    const mine = ++seq;
    try {
      const view = await source.get();
      if (mine === seq) set({ view, error: null });
    } catch (e) {
      if (mine === seq) set({ error: asCmdError(e) });
    }
  },
  open: (item, copy) => {
    set({ blank: false });
    // The tab kept for this copy; another copy opens on the same tab when it has it.
    goToCopy(copy, item.file);
  },
  forget: async (item) => {
    try {
      await source.forget(item.project, item.spec);
    } catch (e) {
      set({ error: asCmdError(e) });
    }
    await get().load();
  },
  goHome: () => {
    set({ blank: false });
    useWorkspace.getState().select(null);
  },
}));

// ---------------------------------------------------------------------------------------------
// Startup (RES-02). The restore waits for the first list of projects; a navigation asked on the
// command line (`quire open`, `quire .`) or by `?open=` comes first and drops it.

type Restore = "pending" | "cancelled" | "done";
let restore: Restore = "pending";

/** How long the center column waits for "Ao abrir" before it shows the home screen anyway. */
export const RESTORE_WAIT = 3000;

/** A navigation from the command line arrived, a demo answered, or the answer took too long:
 *  it wins over "Ao abrir", and the center column shows what it asks for (the home screen when
 *  nothing). */
export function cancelRestore(): void {
  if (restore === "pending") restore = "cancelled";
  if (useResume.getState().starting) useResume.setState({ starting: false });
}

/** Where the startup restore is (tests). */
export function restoreState(): Restore {
  return restore;
}

/** Back to a fresh start (tests). */
export function resetResume(): void {
  restore = "pending";
  restoring = null;
  seq = 0;
  source = ipcSource;
  useResume.setState({ view: null, error: null, blank: false, starting: true });
}

let restoring: Promise<void> | null = null;

/** Applies "Ao abrir" once the projects are listed, once per app run. `onOpen` comes with the
 *  recents. */
export function restoreOnOpen(): Promise<void> {
  restoring ??= (async () => {
    if (restore !== "pending") return;
    let view: ResumeView | null;
    try {
      view = await source.get();
    } catch {
      view = null;
    }
    // No answer: the home screen, rather than an empty center column for good.
    if (!view) {
      if (restore === "pending") restore = "done";
      useResume.setState({ starting: false });
      return;
    }
    // The command line may have asked for something while the recents were read.
    if (restore !== "pending") return;
    restore = "done";
    useResume.setState({ view, error: null });
    if (useWorkspace.getState().selectedSpecId === null) applyOnOpen(view.onOpen, view.items[0]);
    // Same tick as the state above: the home screen shows only when "Ao abrir" asks for it.
    useResume.setState({ starting: false });
  })();
  return restoring;
}

function applyOnOpen(onOpen: OnOpenView, first: ResumeItem | undefined): void {
  if (onOpen === "empty") {
    useResume.setState({ blank: true });
    return;
  }
  // A gone copy is never followed on its own (RES-04): the home screen shows the card instead.
  if (onOpen === "last-spec" && first?.target.state === "available") useResume.getState().open(first, first.target.found.copy);
}
