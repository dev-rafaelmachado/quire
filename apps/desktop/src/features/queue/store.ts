// The "Precisa de mim" queue (A2b): the last answer of the core for the current filter, and
// what the screen keeps between visits (filters, focused row, scroll), so that coming back with
// Alt+← finds it as it was left (QUE-02).
import { create } from "zustand";
import {
  asCmdError,
  type CmdError,
  commands,
  type CopyRef,
  type PairResolutionView,
  type PairTarget,
  type QueueFilter,
  type QueueView,
  type ReasonResolution,
  type ReasonTarget,
} from "../../lib/ipc";
import { useCompare } from "../history/compare";
import { useNavigation } from "../navigation/store";
import { useSpecView } from "../spec-view/store";
import { type DivergenceRow, groupId, type GroupRow, NO_FILTER, originTarget, sameFilter, type WaitingRow } from "./model";

/** Why acting on a row opened nothing: the reason is gone or in several places (R4), one of the
 *  copies to compare is gone, or they are the same now; or the action failed. */
export type QueueNotice = { kind: "gone" | "ambiguous" | "copyGone" | "converged" } | { kind: "failed"; error: CmdError };

interface QueueState {
  filter: QueueFilter;
  /** The last answer for `filter`; `null` until the core has a queue (loading, QUE-04). */
  view: QueueView | null;
  /** An answer arrived (the core may still have answered "not computed yet"). */
  answered: boolean;
  error: CmdError | null;
  /** The row with the focus, and the scroll of the list, restored on return (QUE-02). */
  focused: string | null;
  scrollTop: number;
  /** Row being opened: its reason is being re-resolved (R4). */
  opening: string | null;
  notice: QueueNotice | null;
  /** Groups whose divergence lists its versions to pick from (three or more). */
  expanded: Readonly<Record<string, true>>;
  waitingOpen: boolean;
  setFilter: (filter: QueueFilter) => void;
  clearFilters: () => void;
  load: () => Promise<void>;
  setFocused: (id: string | null) => void;
  setScrollTop: (top: number) => void;
  toggleExpanded: (groupId: string) => void;
  setWaitingOpen: (open: boolean) => void;
  dismiss: () => void;
  /** Acts on a row: re-resolves its reason in the same copy and opens it (QUE-02, R4), as it
   *  finds again a task waiting for something else there, by its id, while it still waits; a
   *  divergence of two versions compares them, of three or more lists them to pick two. Resolves
   *  `true` when nothing opened and the queue was reloaded with a notice: the caller puts the
   *  focus back in the queue. */
  open: (row: GroupRow | WaitingRow) => Promise<boolean>;
  /** Compares copies `a` and `b` of a divergence once the core says both are still there and
   *  still differ (R4); same answer as `open`. */
  comparePair: (row: DivergenceRow, a: CopyRef, b: CopyRef) => Promise<boolean>;
  /** Opens one copy of a spec as it is (a version of a divergence). */
  openCopy: (copy: CopyRef) => void;
}

/** Where the queue's answers come from; the `?demo=queue` hook swaps it for synthetic data. */
export interface QueueSource {
  queue: (filter: QueueFilter) => Promise<QueueView | null>;
  resolve: (target: ReasonTarget) => Promise<ReasonResolution>;
  compare: (target: PairTarget) => Promise<PairResolutionView>;
}

const ipcSource: QueueSource = {
  queue: (filter) => commands.triageQueue(filter),
  resolve: (target) => commands.triageResolve(target),
  compare: (target) => commands.triageCompare(target),
};
let source: QueueSource = ipcSource;

export function setQueueSource(next: QueueSource | null): void {
  source = next ?? ipcSource;
}

// Requests in order: only the answer of the last one is kept (QUE-05).
let seq = 0;

function goToCopy(copy: CopyRef, file: string | null, line: number | null): void {
  // SEEN-01: what is opened from the queue keeps the pair of the last visit.
  useSpecView.getState().openNextFrom("queue");
  useNavigation.getState().goTo({ specId: copy.specId, instanceId: copy.instanceId, file, line, anchor: null });
}

/** Opens copy `a` and, once its spec is on screen, compares it with `b`. */
function compareWhenShown(a: CopyRef, b: CopyRef): void {
  goToCopy(a, null, null);
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.doc === null || s.detail.spec.id !== a.specId) return;
    const left = s.detail.spec.instances.find((i) => i.id === a.instanceId);
    const right = s.detail.spec.instances.find((i) => i.id === b.instanceId);
    unsubscribe();
    if (!left || !right) return;
    // After the tab settles: a tab or copy change closes the comparison.
    setTimeout(() => void useCompare.getState().show(a.specId, left, right), 300);
  });
}

export const useQueue = create<QueueState>((set, get) => ({
  filter: NO_FILTER,
  view: null,
  answered: false,
  error: null,
  focused: null,
  scrollTop: 0,
  opening: null,
  notice: null,
  expanded: {},
  waitingOpen: false,
  setFilter: (filter) => {
    if (sameFilter(filter, get().filter)) return;
    set({ filter, scrollTop: 0 });
    void get().load();
  },
  clearFilters: () => get().setFilter(NO_FILTER),
  load: async () => {
    const mine = ++seq;
    const filter = get().filter;
    try {
      const view = await source.queue(filter);
      // An older request, or one for another filter, is dropped (QUE-05).
      if (mine !== seq || !sameFilter(get().filter, filter)) return;
      if (view && !sameFilter(view.filter, filter)) return;
      set({ view, answered: true, error: null });
    } catch (e) {
      if (mine !== seq) return;
      set({ error: asCmdError(e), answered: true });
    }
  },
  setFocused: (focused) => set({ focused }),
  setScrollTop: (scrollTop) => set({ scrollTop }),
  toggleExpanded: (id) =>
    set(({ expanded }) => {
      const next = { ...expanded };
      if (next[id]) delete next[id];
      else next[id] = true;
      return { expanded: next };
    }),
  setWaitingOpen: (waitingOpen) => set({ waitingOpen }),
  dismiss: () => set({ notice: null }),
  open: async (row) => {
    set({ focused: row.id, notice: null });
    if (row.type === "diverged") {
      const pair = row.divergence.pair;
      if (pair) return get().comparePair(row, pair[0], pair[1]);
      get().toggleExpanded(groupId(row.group));
      return false;
    }
    // A waiting task is found again by its key as a reason is: never the line of the listing.
    const copy = row.type === "waiting" ? row.item.copy : row.copy;
    const key = row.type === "waiting" ? row.item.key : row.reasons[0]?.key;
    if (key === undefined) return false;
    const id = copy.identity;
    set({ opening: row.id });
    try {
      const r = await source.resolve({ project: id.project, spec: id.spec, copy: id.copy, key });
      set({ opening: null });
      const res = r.resolution;
      // R4: found or moved in the same copy opens it; anything else warns and refreshes.
      if ((res.kind === "found" || res.kind === "moved") && r.specId !== null && r.instanceId !== null) {
        const { file, line } = originTarget(res.kind === "found" ? res.origin : res.to);
        goToCopy({ ...copy, specId: r.specId, instanceId: r.instanceId }, file, line);
        return false;
      }
      set({ notice: { kind: res.kind === "ambiguous" ? "ambiguous" : "gone" } });
      await get().load();
      return true;
    } catch (e) {
      set({ opening: null, notice: { kind: "failed", error: asCmdError(e) } });
      return false;
    }
  },
  comparePair: async (row, a, b) => {
    if (get().opening !== null) return false;
    set({ focused: row.id, notice: null, opening: row.id });
    try {
      const r = await source.compare({ project: a.identity.project, spec: a.identity.spec, a: a.identity.copy, b: b.identity.copy });
      set({ opening: null });
      // R4: both copies still there and still different opens them, as the index has them now;
      // anything else warns and refreshes.
      if (r.resolution.kind === "diverged" && r.pair) {
        compareWhenShown(r.pair[0], r.pair[1]);
        return false;
      }
      set({ notice: { kind: r.resolution.kind === "converged" ? "converged" : "copyGone" } });
      await get().load();
      return true;
    } catch (e) {
      set({ opening: null, notice: { kind: "failed", error: asCmdError(e) } });
      return false;
    }
  },
  openCopy: (copy) => goToCopy(copy, null, null),
}));
