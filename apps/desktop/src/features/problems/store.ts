// Structure lint in the UI (LNT-04, LNT-05): counts per copy for the badges, the problems of
// the open copy for the panel, both refreshed by `lint://changed` after each reconciliation.
// The first screen never waits for them: they arrive when the scan thread has linted.
import { useEffect } from "react";
import { create } from "zustand";
import { asCmdError, type CmdError, commands, events, type LintCount, type LintReport } from "../../lib/ipc";
import { useEditor } from "../editor/store";
import type { ProblemLines } from "../editor/lintMarks";
import { displayed } from "../spec-view/labels";
import { useSpecView } from "../spec-view/store";

interface ProblemsState {
  /** Errors and warnings per instance id. */
  counts: Readonly<Record<number, LintCount>>;
  loadCounts: () => Promise<void>;
  /** The problems of `instanceId`. */
  instanceId: number | null;
  report: LintReport | null;
  error: CmdError | null;
  /** The lint of `instanceId` is running; `report` and `error` are from the one before. */
  loading: boolean;
  /** Where the problems of the file being edited are in the text on screen (LED-03). */
  lines: ProblemLines;
  setLines: (lines: ProblemLines) => void;
  load: (instanceId: number) => Promise<void>;
  open: boolean;
  setOpen: (open: boolean) => void;
}

let seq = 0;
const NO_LINES: ProblemLines = new Map();

export const useProblems = create<ProblemsState>((set, get) => ({
  counts: {},
  loadCounts: async () => {
    try {
      const list = await commands.lintSummary();
      const counts: Record<number, LintCount> = {};
      for (const c of Array.isArray(list) ? list : []) counts[c.instanceId] = c;
      set({ counts });
    } catch {
      // Counts are a hint; the panel still loads on demand.
    }
  },
  instanceId: null,
  report: null,
  error: null,
  loading: false,
  lines: NO_LINES,
  setLines: (lines) => set({ lines }),
  load: async (instanceId) => {
    // Only the last one asked for counts: an answer that comes late is dropped (LED-03).
    const id = ++seq;
    set(get().instanceId === instanceId ? { loading: true } : { instanceId, report: null, error: null, loading: true });
    try {
      const report = await commands.lintSpec(instanceId);
      if (id === seq) set(report ? { report, error: null, loading: false } : { loading: false });
    } catch (e) {
      if (id === seq) set({ error: asCmdError(e), loading: false });
    }
  },
  open: false,
  setOpen: (open) => set({ open }),
}));

/** Keeps counts and the open copy's problems current (LNT-05), also when the file being edited is
 *  saved or reloaded from disk, without waiting for the watcher (LED-02). Never while typing. */
export function useProblemUpdates(): void {
  const detail = useSpecView((s) => s.detail);
  const instanceId = detail ? displayed(detail)?.id : undefined;
  useEffect(() => {
    void useProblems.getState().loadCounts();
    let unlisten: (() => void) | null = null;
    let cancelled = false;
    void events.lintChanged
      .listen((e) => {
        void useProblems.getState().loadCounts();
        const current = useProblems.getState().instanceId;
        if (current !== null && e.payload.instanceIds.includes(current)) void useProblems.getState().load(current);
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);
  useEffect(
    () =>
      useEditor.subscribe(({ buffer }, { buffer: before }) => {
        if (!buffer || !before || buffer.instanceId !== before.instanceId || buffer.name !== before.name) return;
        if (buffer.base === before.base || before.base === null) return;
        if (useProblems.getState().instanceId === buffer.instanceId) void useProblems.getState().load(buffer.instanceId);
      }),
    [],
  );
  useEffect(() => {
    if (instanceId !== undefined) void useProblems.getState().load(instanceId);
  }, [instanceId]);
}
