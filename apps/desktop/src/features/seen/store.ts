import { create } from "zustand";
import { asCmdError, type Bulk, type CmdError, commands, type OpenOrigin, type PairInfo } from "../../lib/ipc";
import { useChanged } from "./changes";

/** What the bar under the strip says after an action of the "Visto" menu. */
export type SeenMessage =
  /** The action was done; `bulk.token` undoes it (SEEN-07). `subject` names what the queue
   *  marked (T32), for "Marcada como vista: …". */
  | { kind: "done"; bulk: Bulk; subject?: string }
  | { kind: "undone"; subject?: string }
  /** Another action came after it: that undo is gone. */
  | { kind: "undoGone" }
  /** "Lembrar o que vi" is off: nothing was marked. */
  | { kind: "off" }
  /** The write failed and every mark stayed as it was (SEEN-08). */
  | { kind: "failed"; error: CmdError };

/** The pair V1→V2 of a file on screen, as reported by the last mark (SEEN-01, SEEN-02). The
 *  texts stay in the backend (`commands.seenDiff`) until "Ver o que mudou" asks for them. */
export interface ShownPair {
  instanceId: number;
  name: string;
  info: PairInfo;
}

interface SeenStoreState {
  pair: ShownPair | null;
  /** The reader closed the "nova versão" notice of this pair. */
  newerDismissed: boolean;
  message: SeenMessage | null;
  busy: boolean;
  /** The file `name` of the instance finished being shown with the version `fingerprint`. A
   *  failed write is shown in the status bar by the backend (USR-08); the reading goes on. */
  markShown: (instanceId: number, name: string, fingerprint: string, origin: OpenOrigin) => Promise<void>;
  /** "Marcar como não visto": this copy of the spec. */
  unmarkSpec: (instanceId: number) => Promise<void>;
  /** "Marcar tudo como visto": every spec of the project, in this copy. */
  markProject: (instanceId: number) => Promise<void>;
  /** "Marcar como visto" from the queue (T32): the files `names` of this copy, with the same mark
   *  and undo as "Marcar tudo como visto". `subject` is what the bar names. */
  markFiles: (instanceId: number, names: readonly string[], subject: string) => Promise<void>;
  undo: () => Promise<void>;
  dismiss: () => void;
  dismissNewer: () => void;
  /** Another spec opened: its pairs are not this one's. */
  reset: () => void;
}

/** The marks moved: the "alterada" list asks again. A bulk action also ends what this visit kept. */
function refreshChanged(bulk: boolean): void {
  if (bulk) useChanged.getState().forgetRecent();
  void useChanged.getState().load();
}

export const useSeen = create<SeenStoreState>((set, get) => {
  const bulk = async (run: () => Promise<Bulk | null>, subject?: string) => {
    if (get().busy) return;
    set({ busy: true });
    try {
      const done = await run();
      set({ message: done ? { kind: "done", bulk: done, ...(subject === undefined ? {} : { subject }) } : { kind: "off" } });
      if (done) refreshChanged(true);
    } catch (e) {
      set({ message: { kind: "failed", error: asCmdError(e) } });
    } finally {
      set({ busy: false });
    }
  };
  return {
    pair: null,
    newerDismissed: false,
    message: null,
    busy: false,
    markShown: async (instanceId, name, fingerprint, origin) => {
      try {
        const out = await commands.markSeen(instanceId, name, fingerprint, origin);
        const pair = out.pair ? { instanceId, name, info: out.pair } : null;
        const prev = get().pair;
        const same = prev !== null && pair !== null && prev.instanceId === instanceId && prev.name === name && prev.info.baseHash === pair.info.baseHash;
        if (pair) set({ pair, newerDismissed: same ? get().newerDismissed : false });
        else if (prev && prev.instanceId === instanceId && prev.name === name) set({ pair: null });
        // The mark moved: the file is no longer "alterada" in the list (CHG-01).
        if (out.shown?.kind === "marked") refreshChanged(false);
      } catch {
        // SEEN-08: the backend already put the failure in the status bar; nothing else stops.
      }
    },
    unmarkSpec: (instanceId) => bulk(() => commands.markSpecUnseen(instanceId)),
    markProject: (instanceId) => bulk(() => commands.markProjectSeen(instanceId)),
    markFiles: (instanceId, names, subject) => bulk(() => commands.markFilesSeen(instanceId, [...names]), subject),
    undo: async () => {
      const m = get().message;
      if (m?.kind !== "done" || get().busy) return;
      set({ busy: true });
      try {
        const undone = await commands.undoSeen(m.bulk.token);
        set({ message: undone ? { kind: "undone", ...(m.subject === undefined ? {} : { subject: m.subject }) } : { kind: "undoGone" } });
        if (undone) refreshChanged(true);
      } catch (e) {
        set({ message: { kind: "failed", error: asCmdError(e) } });
      } finally {
        set({ busy: false });
      }
    },
    dismiss: () => set({ message: null }),
    dismissNewer: () => set({ newerDismissed: true }),
    reset: () => set({ pair: null, newerDismissed: false, message: null }),
  };
});
