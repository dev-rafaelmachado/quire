import { devParam } from "../../lib/devParams";
import { create } from "zustand";
import { asCmdError, type CmdError, commands, type SearchGroup, type SearchHit, type SearchResults } from "../../lib/ipc";
import { useSpecView } from "../spec-view/store";
import { guard } from "../unsaved/store";
import { useWorkspace } from "../workspace/store";
import { remember } from "../navigation/store";

/** Pause in typing before searching. */
export const SEARCH_DEBOUNCE_MS = 120;

interface SearchState {
  open: boolean;
  text: string;
  projectId: number | null;
  file: string | null;
  /** Only the spec open in the center column (SRC-05). */
  inSpec: boolean;
  results: SearchResults | null;
  loading: boolean;
  error: CmdError | null;
  /** Terms of the last opened result, highlighted in the file (SRC-06). */
  terms: string[];
  /** A result that was not opened (R4): gone, ambiguous or not checked. */
  notice: Exclude<HitCheck, { kind: "found" }> | null;
  setOpen: (open: boolean) => void;
  setText: (text: string) => void;
  setFilters: (f: { projectId?: number | null; file?: string | null; inSpec?: boolean }) => void;
  run: () => Promise<void>;
  /** Checks a result again (R4) and, when it is still there, opens the spec of the result in
   *  that copy, on that file, at that section (SRC-06, FND-05). The full-screen search and the
   *  palette both open their results here. `before` runs once the result is confirmed, before
   *  the unsaved-changes guard (the palette closes itself there). */
  openHit: (group: SearchGroup, hit: SearchHit, options?: { terms?: string[]; before?: () => void }) => Promise<HitCheck>;
}

/** Where a result is now (R4): found (at its line or the one it moved to, in the same copy),
 *  gone, ambiguous, or the check failed. */
export type HitCheck = { kind: "found"; line: number } | { kind: "gone" } | { kind: "ambiguous" } | { kind: "failed"; error: CmdError };

/** R4 for a search result: the copy must still be listed, and the index, asked again for the same
 *  terms in the same spec and file, must still hold the section (same heading) in that copy. At
 *  its line it is found; at one other line it moved there; at several it is ambiguous; nowhere,
 *  or only in another copy, it is gone. Never another copy (R3). */
export async function checkHit(group: SearchGroup, hit: SearchHit, terms: string[]): Promise<HitCheck> {
  const spec = useWorkspace
    .getState()
    .projects.flatMap((p) => p.specs)
    .find((s) => s.id === group.specId);
  if (!spec?.instances.some((i) => i.id === hit.instanceId)) return { kind: "gone" };
  try {
    const now = await commands.search({ text: terms.join(" "), projectId: null, file: hit.file, specId: group.specId });
    const same = now.groups
      .filter((g) => g.specId === group.specId)
      .flatMap((g) => g.hits)
      .filter((h) => h.instanceId === hit.instanceId && h.file === hit.file && h.heading === hit.heading);
    if (same.some((h) => h.line === hit.line)) return { kind: "found", line: hit.line };
    const [moved] = same;
    if (moved && same.length === 1) return { kind: "found", line: moved.line };
    return { kind: same.length === 0 ? "gone" : "ambiguous" };
  } catch (e) {
    return { kind: "failed", error: asCmdError(e) };
  }
}

/** The query an answer is for: an answer for another one is never shown (FND-03, UX-09). */
function queryKey(s: Pick<SearchState, "text" | "projectId" | "file" | "inSpec">, specId: number | null): string {
  return JSON.stringify([s.text, s.projectId, s.file, s.inSpec, s.inSpec ? specId : null]);
}

let timer: ReturnType<typeof setTimeout> | null = null;
// `?search=<text>` opens the panel with that text; `?highlight=<terms>` marks terms in the open
// file (screenshots and demos, like `?open=`).
const URL_SEARCH = devParam("search");
const URL_HIGHLIGHT = devParam("highlight")?.split(/\s+/).filter(Boolean) ?? [];
let seq = 0;

export const useSearch = create<SearchState>((set, get) => ({
  open: URL_SEARCH !== null,
  text: URL_SEARCH ?? "",
  projectId: null,
  file: null,
  inSpec: false,
  results: null,
  loading: false,
  error: null,
  terms: URL_HIGHLIGHT,
  notice: null,
  setOpen: (open) => set({ open }),
  setText: (text) => {
    set({ text, notice: null });
    // An answer on its way is for the old text: it is dropped at once, not after the pause.
    seq++;
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      timer = null;
      void get().run();
    }, SEARCH_DEBOUNCE_MS);
  },
  setFilters: (f) => {
    set({ ...f, notice: null });
    void get().run();
  },
  run: async () => {
    const { text, projectId, file, inSpec } = get();
    const id = ++seq;
    if (text.trim() === "") {
      set({ results: null, loading: false, error: null });
      return;
    }
    set({ loading: true, error: null });
    const specId = inSpec ? useSpecView.getState().specId : null;
    const key = queryKey(get(), specId);
    const current = () => id === seq && queryKey(get(), get().inSpec ? useSpecView.getState().specId : null) === key;
    try {
      const results = await commands.search({ text, projectId, file, specId });
      if (current()) set({ results, loading: false });
    } catch (e) {
      if (current()) set({ loading: false, error: asCmdError(e) });
    }
  },
  openHit: async (group, hit, options = {}) => {
    const terms = options.terms ?? get().results?.terms ?? [];
    const check = await checkHit(group, hit, terms);
    // Gone, ambiguous or not checked: nothing opens (R4); the caller says why and refreshes.
    if (check.kind !== "found") return check;
    options.before?.();
    guard(async () => {
      remember();
      set({ open: false, terms, notice: null });
      const ws = useWorkspace.getState();
      ws.setPrefsOpen(false);
      const view = useSpecView.getState();
      view.requestLine(check.line);
      if (ws.selectedSpecId === group.specId && view.detail) {
        const current = view.detail.spec.instances[view.detail.instanceIndex]?.id;
        if (current !== hit.instanceId) await view.switchInstance(hit.instanceId);
        await useSpecView.getState().showFile(hit.file);
      } else {
        // The spec opens on that copy and that tab.
        useSpecView.setState(({ chosen }) => ({ chosen: { ...chosen, [group.specId]: hit.instanceId }, requestedTab: hit.file }));
        ws.select(group.specId);
      }
    });
    return check;
  },
}));
