import { create } from "zustand";
import { asCmdError, type CmdError, commands, type GateOutcome, type GatesView, type LessonsView } from "../../lib/ipc";

export type LevelFilter = "all" | "fase" | "final" | "e2e";
export type StatusFilter = "all" | GateOutcome;

type Files = { gates: boolean; lessons: boolean };

interface LogsState {
  instanceId: number | null;
  /** Which of the two files the copy has (the tabs it shows). */
  files: Files;
  gates: GatesView | null;
  lessons: LessonsView | null;
  level: LevelFilter;
  status: StatusFilter;
  /** Index (in `gates.runs`) of expanded failed runs. */
  open: ReadonlySet<number>;
  /** The first answer for `instanceId` is on its way (TSK-06). */
  loading: boolean;
  /** Each file fails on its own: unreadable gates leave the lessons readable (UX-09). */
  gatesError: CmdError | null;
  lessonsError: CmdError | null;
  load: (instanceId: number, files: Files) => Promise<void>;
  /** Reads the copy again from scratch, after a failure ("Tentar de novo"). */
  retry: () => Promise<void>;
  /** Re-reads after a change on disk, keeping filters and expanded runs. */
  reload: () => Promise<void>;
  setLevel: (level: LevelFilter) => void;
  setStatus: (status: StatusFilter) => void;
  toggleRun: (index: number) => void;
}

let seq = 0;
let held = false;

/** Dev demos only: what the store shows stays until "Tentar de novo". A first load, an answer
 *  still on its way or a reload after a change on disk would otherwise replace the demo. */
export function holdLogs(): void {
  held = true;
}

function read(instanceId: number, files: Files) {
  return Promise.allSettled([
    files.gates ? commands.getGates(instanceId) : Promise.resolve(null),
    files.lessons ? commands.getLessons(instanceId) : Promise.resolve(null),
  ]);
}

export const useLogs = create<LogsState>((set, get) => {
  const fetch = async (instanceId: number, files: Files) => {
    // Every read takes a token: an answer that comes back after a newer one (another copy, or
    // "Tentar de novo") is dropped, so it never replaces the current one (UX-09).
    const id = ++seq;
    set({ instanceId, files, gates: null, lessons: null, open: new Set(), loading: true, gatesError: null, lessonsError: null });
    const [g, l] = await read(instanceId, files);
    if (id !== seq || held) return;
    const gates = g.status === "fulfilled" ? g.value : null;
    const lessons = l.status === "fulfilled" ? l.value : null;
    // Failed runs start expanded, like wireframe 3 (LOG-02).
    const open = new Set((gates?.runs ?? []).flatMap((r, i) => (r.outcome === "failed" ? [i] : [])).slice(0, 1));
    set({
      gates,
      lessons,
      open,
      loading: false,
      gatesError: g.status === "rejected" ? asCmdError(g.reason) : null,
      lessonsError: l.status === "rejected" ? asCmdError(l.reason) : null,
    });
  };
  return {
    instanceId: null,
    files: { gates: false, lessons: false },
    gates: null,
    lessons: null,
    level: "all",
    status: "all",
    open: new Set(),
    loading: false,
    gatesError: null,
    lessonsError: null,
    load: async (instanceId, files) => {
      if (held) return;
      const s = get();
      const same = s.instanceId === instanceId && s.files.gates === files.gates && s.files.lessons === files.lessons;
      if (same && (s.loading || ((s.gates || s.lessons) && !s.gatesError && !s.lessonsError))) return;
      await fetch(instanceId, files);
    },
    retry: async () => {
      held = false;
      const { instanceId, files } = get();
      if (instanceId !== null) await fetch(instanceId, files);
    },
    reload: async () => {
      const { instanceId, files, loading } = get();
      if (held || instanceId === null || loading) return;
      const id = seq;
      const [g, l] = await read(instanceId, files);
      if (held || id !== seq || get().instanceId !== instanceId) return;
      // A file read again replaces what is shown; one that fails now keeps what was shown, and
      // says why only when there is nothing to show.
      const next: Partial<LogsState> = {};
      if (g.status === "fulfilled") Object.assign(next, { gates: g.value, gatesError: null });
      else if (!get().gates) next.gatesError = asCmdError(g.reason);
      if (l.status === "fulfilled") Object.assign(next, { lessons: l.value, lessonsError: null });
      else if (!get().lessons) next.lessonsError = asCmdError(l.reason);
      set(next);
    },
    setLevel: (level) => set({ level }),
    setStatus: (status) => set({ status }),
    toggleRun: (index) =>
      set(({ open }) => {
        const next = new Set(open);
        if (next.has(index)) next.delete(index);
        else next.add(index);
        return { open: next };
      }),
  };
});
