import { create } from "zustand";
import { asCmdError, type CmdError, commands, type GateRun, type Task, type TasksView } from "../../lib/ipc";
import { defaultExpanded, phaseKeyOf } from "./model";

export type TaskFilter = "all" | "pending";

let onToggled: (() => void) | null = null;
/** Who follows a checkbox write (the spec view and the list, PRG-01). */
export function setToggledHandler(fn: (() => void) | null): void {
  onToggled = fn;
}

/** The gate runs of a copy for the task rows, or why they could not be read: the tasks still
 *  show (UX-09, a partial failure hides nothing that worked). */
async function readGates(instanceId: number): Promise<{ gates: GateRun[]; gatesError: CmdError | null }> {
  try {
    const g = await commands.getGates(instanceId);
    return { gates: g?.runs ?? [], gatesError: null };
  } catch (e) {
    return { gates: [], gatesError: asCmdError(e) };
  }
}

interface TasksState {
  instanceId: number | null;
  view: TasksView | null;
  gates: GateRun[];
  /** `gates.jsonl` exists but could not be read; the tasks show without their gate marks. */
  gatesError: CmdError | null;
  /** The answer for `instanceId` is on its way (TSK-06). */
  loading: boolean;
  selected: string | null;
  expanded: ReadonlySet<string>;
  filter: TaskFilter;
  error: CmdError | null;
  /** A request to bring a task into view and focus its row ("Ir para a próxima", TSK-04): the
   *  list handles each `seq` once, as soon as the row is on screen. */
  reveal: { id: string; seq: number } | null;
  /** Task being written right now (one at a time). */
  toggling: string | null;
  /** The tasks.md changed under the click: reloaded, nothing written (CHK-03). */
  changedNotice: boolean;
  /** Why the last checkbox write did not happen. */
  toggleError: CmdError | null;
  /** Checks or unchecks a task, only when the project opted in (CHK-02, CHK-03). */
  toggle: (task: Task) => Promise<void>;
  dismissChanged: () => void;
  load: (instanceId: number) => Promise<void>;
  /** Reads the same copy again from scratch, after a failure ("Tentar de novo"). */
  retry: () => Promise<void>;
  /** Re-reads after a change on disk, keeping selection and expanded phases. */
  reload: () => Promise<void>;
  select: (id: string) => void;
  /** No task selected: the right column shows the summary of the tasks (TSK-01). */
  clearSelection: () => void;
  /** Selects a task, opens its phase and asks the list to scroll to it (TSK-04). */
  revealTask: (id: string) => void;
  /** The list scrolled to the task of `seq`; the request is done. */
  revealed: (seq: number) => void;
  togglePhase: (key: string) => void;
  setFilter: (filter: TaskFilter) => void;
}

let loadSeq = 0;
let revealSeq = 0;

export const useTasks = create<TasksState>((set, get) => ({
  instanceId: null,
  view: null,
  gates: [],
  gatesError: null,
  loading: false,
  selected: null,
  expanded: new Set(),
  filter: "all",
  error: null,
  reveal: null,
  toggling: null,
  changedNotice: false,
  toggleError: null,
  toggle: async (task) => {
    const { instanceId, view, toggling } = get();
    if (instanceId === null || !view?.checkbox || view.locked || !view.fingerprint || toggling) return;
    set({ toggling: task.id, toggleError: null, changedNotice: false });
    try {
      const next = await commands.toggleTask(instanceId, task.id, task.line, task.done, view.fingerprint);
      if (get().instanceId === instanceId) set({ view: next, toggling: null });
      onToggled?.();
    } catch (e) {
      const error = asCmdError(e);
      set({ toggling: null });
      if (error.code === "toggle_moved" || error.code === "write_conflict") {
        // The file is not what the view showed: reload it and say so; nothing was written.
        await get().reload();
        set({ changedNotice: true });
      } else {
        set({ toggleError: error });
      }
    }
  },
  dismissChanged: () => set({ changedNotice: false, toggleError: null }),
  load: async (instanceId) => {
    // Every call takes a token: an answer that comes back after a newer call (another copy, or
    // "Tentar de novo") is dropped, so it never replaces the current one (UX-09).
    const id = ++loadSeq;
    set({ instanceId, view: null, gates: [], gatesError: null, error: null, loading: true });
    try {
      const [view, gates] = await Promise.all([commands.getTasks(instanceId), readGates(instanceId)]);
      if (id !== loadSeq) return;
      // A reveal asked for before the tasks arrived (the status strip opens the tab and then
      // the task) keeps its task selected and its phase open.
      const pending = get().reveal?.id;
      const has = (taskId: string) => view.phases.some((p) => p.tasks.some((t) => t.id === taskId));
      const selected = pending !== undefined && has(pending) ? pending : view.next;
      const expanded = defaultExpanded(view.phases);
      const revealing = pending !== undefined && selected === pending;
      const key = revealing ? phaseKeyOf(view.phases, pending) : null;
      if (key !== null) expanded.add(key);
      const done = revealing && view.phases.some((p) => p.tasks.some((t) => t.id === pending && t.done));
      const filter = done && get().filter === "pending" ? "all" : get().filter;
      set({ view, ...gates, selected, expanded, filter, loading: false });
    } catch (e) {
      if (id === loadSeq) set({ error: asCmdError(e), loading: false });
    }
  },
  retry: async () => {
    const { instanceId } = get();
    if (instanceId !== null) await get().load(instanceId);
  },
  reload: async () => {
    const { instanceId, selected } = get();
    if (instanceId === null || !get().view) return;
    const id = loadSeq;
    try {
      const [view, gates] = await Promise.all([commands.getTasks(instanceId), readGates(instanceId)]);
      if (id !== loadSeq || get().instanceId !== instanceId) return;
      const has = (taskId: string) => view.phases.some((p) => p.tasks.some((t) => t.id === taskId));
      set({ view, ...gates, selected: selected !== null && has(selected) ? selected : view.next });
    } catch {
      // Keep what is on screen; the next change or list reload settles it.
    }
  },
  select: (selected) => set({ selected }),
  clearSelection: () => set({ selected: null }),
  revealTask: (id) =>
    set(({ view, expanded, filter }) => {
      const key = view ? phaseKeyOf(view.phases, id) : null;
      const task = view?.phases.flatMap((p) => p.tasks).find((x) => x.id === id);
      const open = key !== null && !expanded.has(key) ? new Set([...expanded, key]) : expanded;
      // A done task is hidden by the "Pendentes" filter: show all so its row exists.
      const shown = task?.done && filter === "pending" ? "all" : filter;
      return { selected: id, expanded: open, filter: shown, reveal: { id, seq: ++revealSeq } };
    }),
  revealed: (seq) => {
    if (get().reveal?.seq === seq) set({ reveal: null });
  },
  togglePhase: (key) =>
    set(({ expanded }) => {
      const next = new Set(expanded);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return { expanded: next };
    }),
  setFilter: (filter) => set({ filter }),
}));
