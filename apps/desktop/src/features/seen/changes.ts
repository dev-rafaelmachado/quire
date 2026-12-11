// "O que mudou desde o visto" (A3c): which copies have a Markdown file whose disk version is not
// the one the reader last saw (CHG-01), and "Ver o que mudou" for one file (CHG-02..CHG-05). The
// list is a hint: it arrives after the first screen and is refreshed by the scan events and by
// every mark that moves. The texts of a diff stay in the backend until the view asks for them.
import { useEffect } from "react";
import { create } from "zustand";
import { asCmdError, type CmdError, type CopyChanged, commands, events, type FileChanged, type SeenDiff } from "../../lib/ipc";

/** A file of the copy being read that changed since it was seen and has been seen since: its
 *  mark moved, but it is still "alterada" for this visit and "Ver o que mudou" keeps its pair. */
export interface RecentChange {
  instanceId: number;
  file: FileChanged;
}

/** "Ver o que mudou" of one file. */
export interface DiffView {
  instanceId: number;
  name: string;
  loading: boolean;
  result: SeenDiff | null;
  error: CmdError | null;
}

interface ChangedState {
  /** Copies with changed files, by instance id. */
  byInstance: Readonly<Record<number, CopyChanged>>;
  /** Files read during this visit that were "alterada" when it began, by name. */
  recent: Readonly<Record<string, RecentChange>>;
  /** The open copy, whose files move from `byInstance` to `recent` when they are seen. */
  reading: number | null;
  load: () => Promise<void>;
  /** Another copy or spec is open: what was "alterada" in the previous one is not kept. */
  setReading: (instanceId: number | null) => void;
  /** A bulk action moved the marks: nothing is kept for this visit. */
  forgetRecent: () => void;
  view: DiffView | null;
  show: (instanceId: number, name: string) => Promise<void>;
  retry: () => Promise<void>;
  close: () => void;
}

let loadSeq = 0;
let viewSeq = 0;

export const useChanged = create<ChangedState>((set, get) => ({
  byInstance: {},
  recent: {},
  reading: null,
  load: async () => {
    const id = ++loadSeq;
    try {
      const list = await commands.changedSummary();
      if (id !== loadSeq) return;
      const byInstance: Record<number, CopyChanged> = {};
      for (const c of Array.isArray(list) ? list : []) byInstance[c.instanceId] = c;
      const { reading, recent } = get();
      const before = reading !== null ? get().byInstance[reading] : undefined;
      const now = reading !== null ? byInstance[reading] : undefined;
      const kept: Record<string, RecentChange> = { ...recent };
      for (const f of before?.files ?? []) {
        if (reading !== null && !now?.files.some((n) => n.name === f.name)) kept[f.name] = { instanceId: reading, file: f };
      }
      for (const f of now?.files ?? []) delete kept[f.name];
      set({ byInstance, recent: kept });
    } catch {
      // A hint: the reading goes on without it, and the next event asks again.
    }
  },
  setReading: (instanceId) => {
    if (get().reading === instanceId) return;
    set({ reading: instanceId, recent: {} });
  },
  forgetRecent: () => set({ recent: {} }),
  view: null,
  show: async (instanceId, name) => {
    const id = ++viewSeq;
    set({ view: { instanceId, name, loading: true, result: null, error: null } });
    try {
      const result = await commands.seenDiff(instanceId, name);
      if (id === viewSeq) set({ view: { instanceId, name, loading: false, result, error: null } });
    } catch (e) {
      if (id === viewSeq) set({ view: { instanceId, name, loading: false, result: null, error: asCmdError(e) } });
    }
  },
  retry: async () => {
    const v = get().view;
    if (v) await get().show(v.instanceId, v.name);
  },
  close: () => {
    viewSeq++;
    set({ view: null });
  },
}));

/** What is "alterada" in a copy: from the summary, or seen during this visit. */
export function changedFiles(state: Pick<ChangedState, "byInstance" | "recent">, instanceId: number | undefined): Record<string, FileChanged> {
  const out: Record<string, FileChanged> = {};
  if (instanceId === undefined) return out;
  for (const r of Object.values(state.recent)) if (r.instanceId === instanceId) out[r.file.name] = r.file;
  for (const f of state.byInstance[instanceId]?.files ?? []) out[f.name] = f;
  return out;
}

/** The latest change among the copies of a spec, for its row in the list. */
export function changedOfSpec(byInstance: Readonly<Record<number, CopyChanged>>, instanceIds: readonly number[]): CopyChanged | null {
  let best: CopyChanged | null = null;
  for (const id of instanceIds) {
    const c = byInstance[id];
    if (c && (best === null || (c.changedAt ?? 0) > (best.changedAt ?? 0))) best = c;
  }
  return best;
}

/** Keeps the list current: on start, after each scan round and after each change on disk. */
export function useChangedUpdates(): void {
  useEffect(() => {
    void useChanged.getState().load();
    const offs: (() => void)[] = [];
    let cancelled = false;
    const reload = () => void useChanged.getState().load();
    for (const ev of [events.specsChanged, events.specChanged]) {
      // Tests mock only the events they need.
      // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition
      if (!ev) continue;
      void ev.listen(reload).then((off) => {
        if (cancelled) off();
        else offs.push(off);
      });
    }
    return () => {
      cancelled = true;
      for (const off of offs) off();
    };
  }, []);
}
