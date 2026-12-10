// References of the open file and the "Referenciado em" panel (REF-03..REF-05, REF-08). The
// index resolves; this store only asks and follows. A broken reference never navigates; an issue
// key with several specs never opens one by itself (REF-03).
import { create } from "zustand";
import { asCmdError, type CmdError, commands, type EvidenceChain, type RefUse, type ResolvedRef, type SpecLink, type UsedKind } from "../../lib/ipc";
import { useNavigation } from "../navigation/store";
import { displayed } from "../spec-view/labels";
import { useSpecView } from "../spec-view/store";

/** What the right panel shows: the uses of a key, or the specs an issue key leads to. */
export type Panel =
  | { mode: "uses"; kind: UsedKind; key: string; instanceId: number }
  | { mode: "choose"; key: string; specs: SpecLink[] };

interface ReferencesState {
  /** References of `file` in `instanceId`, resolved by the index. */
  instanceId: number | null;
  file: string | null;
  refs: ResolvedRef[];
  load: (instanceId: number, file: string) => Promise<void>;
  clear: () => void;
  panel: Panel | null;
  uses: RefUse[] | null;
  /** From the criterion to its tasks, validation row and gates (REF-06). */
  chain: EvidenceChain | null;
  loading: boolean;
  error: CmdError | null;
  showUses: (kind: UsedKind, key: string) => Promise<void>;
  closePanel: () => void;
  /** Follows a resolved reference (REF-04). */
  follow: (ref: ResolvedRef) => void;
  /** Goes to the definition of a requirement id of the open spec (task chips, lessons). */
  followRequirement: (id: string) => Promise<void>;
}

let seq = 0;

function open(): { specId: number; instanceId: number } | null {
  const v = useSpecView.getState();
  const instance = v.detail ? displayed(v.detail) : undefined;
  return v.specId !== null && instance ? { specId: v.specId, instanceId: instance.id } : null;
}

export const useReferences = create<ReferencesState>((set, get) => ({
  instanceId: null,
  file: null,
  refs: [],
  load: async (instanceId, file) => {
    const id = ++seq;
    // Another file drops the references of the previous one at once: their lines belong to
    // that file, and a definition chip on a line of this one could land inside an `<hr>`
    // (React #137, the white window of the tasks tab in v0.3). A reload of the same file keeps
    // them until the new ones arrive, so the links do not blink.
    set((s) => (s.instanceId === instanceId && s.file === file ? {} : { instanceId, file, refs: [] }));
    try {
      const refs = await commands.referencesAt(instanceId, file);
      // A mocked IPC can answer nothing; the real command always returns a list.
      if (id === seq) set({ refs: Array.isArray(refs) ? refs : [] });
    } catch {
      if (id === seq) set({ refs: [] });
    }
  },
  clear: () => {
    seq++;
    set({ instanceId: null, file: null, refs: [] });
  },
  panel: null,
  uses: null,
  chain: null,
  loading: false,
  error: null,
  showUses: async (kind, key) => {
    const at = open();
    if (!at) return;
    set({ panel: { mode: "uses", kind, key, instanceId: at.instanceId }, uses: null, chain: null, loading: true, error: null });
    try {
      const [found, chain] = await Promise.all([
        commands.referencedBy({ instanceId: at.instanceId, kind, key }),
        kind === "requirement" ? commands.evidenceChain(at.instanceId, key).catch(() => null) : Promise.resolve(null),
      ]);
      const uses = Array.isArray(found) ? found : [];
      const p = get().panel;
      if (p?.mode === "uses" && p.key === key && p.kind === kind) set({ uses, chain: chain ?? null, loading: false });
    } catch (e) {
      set({ loading: false, error: asCmdError(e) });
    }
  },
  closePanel: () => set({ panel: null, uses: null, chain: null, loading: false, error: null }),
  followRequirement: async (id) => {
    const at = open();
    if (!at) return;
    try {
      const found = await commands.referencedBy({ instanceId: at.instanceId, kind: "requirement", key: id });
      const def = (Array.isArray(found) ? found : []).find((u) => u.definition && u.file === "spec.md");
      if (def) useNavigation.getState().goTo({ specId: at.specId, instanceId: at.instanceId, file: "spec.md", line: def.line, anchor: null });
      else await get().showUses("requirement", id);
    } catch (e) {
      set({ error: asCmdError(e) });
    }
  },
  follow: (ref) => {
    const at = open();
    const target = ref.target;
    if (!at) return;
    const nav = useNavigation.getState();
    switch (target.kind) {
      case "requirement":
        nav.goTo({ specId: at.specId, instanceId: at.instanceId, file: "spec.md", line: target.lines[0] ?? null, anchor: null });
        return;
      case "specs": {
        const only = target.specs.length === 1 ? target.specs[0] : undefined;
        if (only) nav.goTo({ specId: only.specId, instanceId: only.instanceId, file: null, line: null, anchor: null });
        else set({ panel: { mode: "choose", key: ref.key, specs: target.specs }, uses: null, error: null });
        return;
      }
      case "decision":
        void get().showUses("decision", ref.key);
        return;
      case "file":
        if (target.specFile !== null) {
          nav.goTo({ specId: at.specId, instanceId: at.instanceId, file: target.specFile, line: target.lines[0] ?? null, anchor: target.anchor });
        }
        return;
      default:
        // Text and broken references do not navigate (REF-08).
        return;
    }
  },
}));
