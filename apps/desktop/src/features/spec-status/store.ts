// The status strip at the top of the open spec (A4, BAR-01..BAR-04). Progress, the next task
// (R1) and the last gate (R2) come computed from the core in one call (P1): the UI has no rule
// of its own. The problem count is the lint report the problems store already keeps for the
// open copy, so the strip reads no extra file for it (TEC-10).
import { useEffect } from "react";
import { create } from "zustand";
import { asCmdError, type CmdError, commands, type SpecStatus } from "../../lib/ipc";
import { displayed } from "../spec-view/labels";
import { useSpecView } from "../spec-view/store";

interface SpecStatusState {
  /** The copy the status belongs to. */
  instanceId: number | null;
  /** `null` while the first answer for this copy is on its way. */
  status: SpecStatus | null;
  /** The whole call failed (the copy is gone, the index is busy...). */
  error: CmdError | null;
  load: (instanceId: number) => Promise<void>;
  /** The reader opened (`true`) or closed (`false`) the metadata line under the strip in this
   *  session; `null` until then, when the window's height decides (BAR-05, T16 review). */
  metaChoice: boolean | null;
  setMetaOpen: (open: boolean) => void;
}

let seq = 0;
let held = false;

/** Dev demos only: freezes what the store shows, so a live reload does not replace it. */
export function holdSpecStatus(): void {
  held = true;
}

export const useSpecStatus = create<SpecStatusState>((set, get) => ({
  instanceId: null,
  status: null,
  error: null,
  load: async (instanceId) => {
    if (held) return;
    // Every call takes a new token: an answer that comes back after a newer call (another copy,
    // or a later reload of this one) is dropped (BAR-02).
    const id = ++seq;
    // Another copy starts from the skeletons; a reload of the same copy keeps what is shown.
    if (get().instanceId !== instanceId) set({ instanceId, status: null, error: null });
    try {
      const status = await commands.getSpecStatus(instanceId);
      if (id === seq && get().instanceId === instanceId) set({ status, error: null });
    } catch (e) {
      if (id === seq && get().instanceId === instanceId) set({ error: asCmdError(e) });
    }
  },
  metaChoice: null,
  setMetaOpen: (open) => set({ metaChoice: open }),
}));

/** Keeps the strip on the copy on screen: a new copy, and each re-read of it (a change on disk,
 *  a save, a checkbox), reloads the status. The lint part follows `useProblemUpdates`. */
export function useSpecStatusUpdates(): void {
  const detail = useSpecView((s) => s.detail);
  const instanceId = detail ? displayed(detail)?.id : undefined;
  useEffect(() => {
    if (instanceId !== undefined) void useSpecStatus.getState().load(instanceId);
    // `detail` is a new object after every re-read of the copy.
  }, [instanceId, detail]);
}
