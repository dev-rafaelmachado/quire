// Structure lint in the UI (LNT-04, LNT-05): counts per copy for the badges, the problems of
// the open copy for the panel, both refreshed by `lint://changed` after each reconciliation.
// The first screen never waits for them: they arrive when the scan thread has linted.
import { useEffect } from "react";
import { create } from "zustand";
import { asCmdError, type CmdError, commands, events, type LintCount, type LintReport } from "../../lib/ipc";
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
  load: (instanceId: number) => Promise<void>;
  open: boolean;
  setOpen: (open: boolean) => void;
}

let seq = 0;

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
  load: async (instanceId) => {
    const id = ++seq;
    if (get().instanceId !== instanceId) set({ instanceId, report: null, error: null });
    try {
      const report = await commands.lintSpec(instanceId);
      if (id === seq && report) set({ report, error: null });
    } catch (e) {
      if (id === seq) set({ error: asCmdError(e) });
    }
  },
  open: false,
  setOpen: (open) => set({ open }),
}));

/** Keeps counts and the open copy's problems current (LNT-05). */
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
  useEffect(() => {
    if (instanceId !== undefined) void useProblems.getState().load(instanceId);
  }, [instanceId]);
}
