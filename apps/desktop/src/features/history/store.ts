// History of a spec (HIS-01..HIS-04, HIS-06): commits that touched the spec folder, a file in a
// commit, two commits (or a commit and the disk) compared, and one commit opened by hash. Every
// git call has an id; leaving the history cancels what is still running. Read-only: nothing
// here writes, and the disk side of a comparison is read by the app, never by git (TD-32).
import { create } from "zustand";
import { asCmdError, type Change, type CmdError, type Commit, type CommitDetail, commands } from "../../lib/ipc";

/** One file of the spec folder on two sides; `null` when absent on that side. */
export interface FileDiff {
  name: string;
  status: Change["status"];
  before: string | null;
  after: string | null;
  /** A side exists, but its content is not on this machine (partial clone). */
  notLocal?: boolean;
}

export type Pane =
  | { kind: "none" }
  | { kind: "commit"; hash: string; detail: CommitDetail | null }
  | { kind: "file"; commit: Commit; file: string; text: string | null }
  | { kind: "compare"; from: Commit; to: Commit | null; files: FileDiff[] | null };

interface HistoryState {
  open: boolean;
  instanceId: number | null;
  commits: Commit[];
  page: number;
  more: boolean;
  partial: boolean;
  shallow: boolean;
  listLoading: boolean;
  listError: CmdError | null;
  /** Up to two commits picked for a comparison (HIS-03). */
  selected: string[];
  pane: Pane;
  paneLoading: boolean;
  paneError: CmdError | null;
  /** Opens the history of `instanceId` (HIS-01). */
  show: (instanceId: number) => Promise<void>;
  close: () => void;
  loadMore: () => Promise<void>;
  retryList: () => Promise<void>;
  toggleSelect: (hash: string) => void;
  /** A commit by hash or prefix, from the tasks and gates tabs too (HIS-04). */
  openCommit: (instanceId: number, hash: string) => Promise<void>;
  openFile: (commit: Commit, file: string) => Promise<void>;
  compareSelected: () => Promise<void>;
  compareWithDisk: (hash: string) => Promise<void>;
  retryPane: () => Promise<void>;
}

let nextCall = 1;
const running = new Set<number>();
let listSeq = 0;
let paneSeq = 0;
let lastPane: (() => Promise<void>) | null = null;

/** Runs a git call under a fresh id the close can cancel. */
async function call<T>(run: (id: number) => Promise<T>): Promise<T> {
  const id = nextCall++;
  running.add(id);
  try {
    return await run(id);
  } finally {
    running.delete(id);
  }
}

function cancelAll(): void {
  for (const id of running) void commands.historyCancel(id).catch(() => undefined);
  running.clear();
}

const fileName = (path: string) => path.slice(path.lastIndexOf("/") + 1);

export const useHistory = create<HistoryState>((set, get) => {
  const loadPage = async (page: number) => {
    const instanceId = get().instanceId;
    if (instanceId === null) return;
    const seq = ++listSeq;
    set({ listLoading: true, listError: null });
    try {
      const got = await call((id) => commands.historyLog(instanceId, page, id));
      if (seq !== listSeq || !got) return;
      set((s) => ({
        commits: page === 0 ? got.commits : [...s.commits, ...got.commits],
        page,
        more: got.more,
        partial: got.partial,
        shallow: got.shallow,
        listLoading: false,
      }));
    } catch (e) {
      if (seq === listSeq) set({ listLoading: false, listError: asCmdError(e) });
    }
  };

  /** Shows `pane` once `load` fills it; remembers it for "tentar de novo". */
  const runPane = async (first: Pane, load: (seq: number) => Promise<Pane | null>) => {
    const seq = ++paneSeq;
    const again = () => runPane(first, load);
    lastPane = again;
    set({ pane: first, paneLoading: true, paneError: null });
    try {
      const pane = await load(seq);
      if (seq === paneSeq && pane) set({ pane, paneLoading: false });
    } catch (e) {
      if (seq === paneSeq) set({ paneLoading: false, paneError: asCmdError(e) });
    }
  };

  const compare = async (from: Commit, to: Commit | null) => {
    const instanceId = get().instanceId;
    if (instanceId === null) return;
    await runPane({ kind: "compare", from, to, files: null }, async () => {
      const changes = await call((id) => commands.historyChanges(instanceId, from.hash, to?.hash ?? null, id));
      const files: FileDiff[] = [];
      for (const c of Array.isArray(changes) ? changes : []) {
        const name = fileName(c.path);
        const oldName = c.oldPath ? fileName(c.oldPath) : name;
        const before = c.status === "added" ? null : await call((id) => commands.historyFile(instanceId, from.hash, oldName, id));
        let after: string | null = null;
        if (c.status !== "deleted") {
          if (to) after = await call((id) => commands.historyFile(instanceId, to.hash, name, id));
          else after = (await commands.readFile(instanceId, name))?.text ?? null;
        }
        files.push({ name, status: c.status, before: before ?? null, after });
      }
      return { kind: "compare", from, to, files };
    });
  };

  return {
    open: false,
    instanceId: null,
    commits: [],
    page: 0,
    more: false,
    partial: false,
    shallow: false,
    listLoading: false,
    listError: null,
    selected: [],
    pane: { kind: "none" },
    paneLoading: false,
    paneError: null,
    show: async (instanceId) => {
      if (get().open && get().instanceId === instanceId) return;
      cancelAll();
      set({ open: true, instanceId, commits: [], page: 0, more: false, partial: false, shallow: false, selected: [], pane: { kind: "none" }, paneError: null });
      await loadPage(0);
    },
    close: () => {
      // HIS-06: leaving the history cancels the calls still running.
      cancelAll();
      listSeq++;
      paneSeq++;
      lastPane = null;
      set({ open: false, listLoading: false, paneLoading: false, pane: { kind: "none" }, selected: [] });
    },
    loadMore: () => loadPage(get().page + 1),
    retryList: () => loadPage(0),
    toggleSelect: (hash) =>
      set((s) => {
        if (s.selected.includes(hash)) return { selected: s.selected.filter((h) => h !== hash) };
        // Two at most: the oldest pick gives way.
        return { selected: [...s.selected, hash].slice(-2) };
      }),
    openCommit: async (instanceId, hash) => {
      if (!get().open || get().instanceId !== instanceId) void get().show(instanceId);
      await runPane({ kind: "commit", hash, detail: null }, async () => {
        const detail = await call((id) => commands.historyCommit(instanceId, hash, id));
        return detail ? { kind: "commit", hash, detail } : null;
      });
    },
    openFile: async (commit, file) => {
      const instanceId = get().instanceId;
      if (instanceId === null) return;
      await runPane({ kind: "file", commit, file, text: null }, async () => {
        const text = await call((id) => commands.historyFile(instanceId, commit.hash, file, id));
        return { kind: "file", commit, file, text: text ?? null };
      });
    },
    compareSelected: async () => {
      const { commits, selected } = get();
      const picked = commits.filter((c) => selected.includes(c.hash));
      // The list is newest first: compare from the older to the newer.
      const [newer, older] = picked;
      if (newer && older) await compare(older, newer);
    },
    compareWithDisk: async (hash) => {
      const commit = get().commits.find((c) => c.hash === hash);
      if (commit) await compare(commit, null);
    },
    retryPane: async () => {
      await lastPane?.();
    },
  };
});

/** `seconds since the epoch` -> the date as the gates tab shows it. */
export function commitDate(time: number | null): string | null {
  return time === null ? null : new Date(time * 1000).toISOString();
}
