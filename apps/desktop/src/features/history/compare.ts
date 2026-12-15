// Two copies of a spec compared from the disk (HIS-07, TD-32): the files of both folders,
// equal, different or only in one, and the line diff of each. No git: the files come from
// `get_spec` and `read_file`, the same reads as the Ler mode. Unsaved edits are not included.
import { create } from "zustand";
import type { DiffPoint } from "../../lib/diff/codemirror";
import { asCmdError, type CmdError, commands, type InstanceSummary, type RequirementDiff } from "../../lib/ipc";

export type FileState = "different" | "onlyLeft" | "onlyRight" | "binary" | "same";

export interface CompareFile {
  name: string;
  state: FileState;
  left: string | null;
  right: string | null;
  /** Lines only on one side, for the "±N" of the list. */
  changed: number;
}

/** A file on one side: absent (`undefined`), not text (`null`) or its text. */
export type Side = ReadonlyMap<string, string | null>;

const ORDER: Record<FileState, number> = { different: 0, onlyLeft: 1, onlyRight: 1, binary: 2, same: 3 };

/** Lines on one side and not the other, counted as a multiset (cheap "±N"). */
export function changedLines(a: string, b: string): number {
  const count = new Map<string, number>();
  for (const l of a.split("\n")) count.set(l, (count.get(l) ?? 0) + 1);
  let only = 0;
  for (const l of b.split("\n")) {
    const n = count.get(l) ?? 0;
    if (n > 0) count.set(l, n - 1);
    else only++;
  }
  for (const n of count.values()) only += n;
  return only;
}

/** The files of both sides, the different ones first. Line ends are folded, as in the history. */
export function classify(left: Side, right: Side): CompareFile[] {
  const names = [...new Set([...left.keys(), ...right.keys()])];
  const fold = (s: string) => s.replace(/\r\n/g, "\n");
  const files = names.map((name): CompareFile => {
    const l = left.get(name);
    const r = right.get(name);
    if (l === undefined) return { name, state: "onlyRight", left: null, right: r ?? null, changed: 0 };
    if (r === undefined) return { name, state: "onlyLeft", left: l, right: null, changed: 0 };
    if (l === null || r === null) return { name, state: "binary", left: null, right: null, changed: 0 };
    if (fold(l) === fold(r)) return { name, state: "same", left: l, right: r, changed: 0 };
    return { name, state: "different", left: l, right: r, changed: changedLines(fold(l), fold(r)) };
  });
  return files.sort((a, b) => ORDER[a.state] - ORDER[b.state] || a.name.localeCompare(b.name));
}

interface CompareState {
  open: boolean;
  left: InstanceSummary | null;
  right: InstanceSummary | null;
  files: CompareFile[] | null;
  selected: string | null;
  loading: boolean;
  error: CmdError | null;
  /** What changed by requirement (SKI-55); `null` while it is read or when that failed. */
  requirements: RequirementDiff | null;
  requirementsError: CmdError | null;
  /** The item of the summary open in the diff of `spec.md`, and its place there. */
  jump: { item: string; point: DiffPoint } | null;
  show: (specId: number, left: InstanceSummary, right: InstanceSummary) => Promise<void>;
  select: (name: string) => void;
  /** Opens the diff of `spec.md` at an item of the summary (DIF-03). */
  jumpTo: (item: string, point: DiffPoint) => void;
  close: () => void;
}

let seq = 0;

async function sideOf(specId: number, instance: InstanceSummary): Promise<Map<string, string | null>> {
  const detail = await commands.getSpec(specId, instance.id);
  const out = new Map<string, string | null>();
  for (const f of detail?.files ?? []) {
    const content = await commands.readFile(instance.id, f.name);
    out.set(f.name, content?.text ?? null);
  }
  return out;
}

const EMPTY = { files: null, selected: null, error: null, requirements: null, requirementsError: null, jump: null } as const;

export const useCompare = create<CompareState>((set) => ({
  open: false,
  left: null,
  right: null,
  loading: false,
  ...EMPTY,
  show: async (specId, left, right) => {
    const id = ++seq;
    set({ ...EMPTY, open: true, left, right, loading: true });
    // Two separate reads: one that fails or is slow never holds the other (DIF-06).
    const files = async () => {
      try {
        const [l, r] = await Promise.all([sideOf(specId, left), sideOf(specId, right)]);
        if (id !== seq) return;
        const files = classify(l, r);
        // An item of the summary may be open already: it keeps `spec.md`.
        set((s) => ({ files, selected: s.selected ?? files.find((f) => f.state !== "same")?.name ?? files[0]?.name ?? null, loading: false }));
      } catch (e) {
        if (id === seq) set({ loading: false, error: asCmdError(e) });
      }
    };
    const requirements = async () => {
      try {
        const requirements = await commands.compareRequirements(left.id, right.id);
        if (id === seq) set({ requirements });
      } catch (e) {
        if (id === seq) set({ requirementsError: asCmdError(e) });
      }
    };
    await Promise.all([files(), requirements()]);
  },
  select: (name) => set({ selected: name, jump: null }),
  jumpTo: (item, point) => set({ selected: "spec.md", jump: { item, point } }),
  close: () => {
    seq++;
    set({ ...EMPTY, open: false, loading: false });
  },
}));
