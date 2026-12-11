// The content part of the palette (B2, FND-02..FND-04): snippets of the specs for the term typed
// after "/" or once it has CONTENT_MIN letters. Its own query, apart from the full-screen search
// (Ctrl+Shift+F), which keeps its text and filters. Only the answer of the last request is kept
// (FND-03, UX-09). Read only: the one command it calls is `search` (FND-06).
import { create } from "zustand";
import { asCmdError, type CmdError, commands, type SearchResults } from "../../lib/ipc";
import type { HitCheck } from "../search/store";
import { SEARCH_PREFIX } from "./store";

/** Letters (or digits) the palette waits for before it also searches the content (FND-02).
 *  The index has no prefix table, so the last term is a prefix scan of the FTS vocabulary: one
 *  or two letters ("a*", "de*") match most of it and come back as a page of noise from every
 *  spec, while short typing is usually a spec key or a command, which the fuzzy match already
 *  finds. Three keeps the meaningful short terms (api, jwt, sql, ttl). "/" searches from the
 *  first letter. Recorded in design.md by the lead. */
export const CONTENT_MIN = 3;

/** Pause in typing before the content is searched (as the full-screen search). */
export const CONTENT_DEBOUNCE_MS = 120;

/** The content term of a palette query: what follows "/", or the query itself once it has
 *  CONTENT_MIN letters or digits; `null` when the content is not searched. */
export function contentTerm(query: string): string | null {
  if (query.startsWith(SEARCH_PREFIX)) return query.slice(SEARCH_PREFIX.length).trim();
  const letters = query.match(/[\p{L}\p{N}]/gu)?.length ?? 0;
  return letters >= CONTENT_MIN ? query.trim() : null;
}

/** Where the answers come from; the `?demo=palette-*` hooks swap it for a pretend one. */
export interface ContentSource {
  search: (text: string) => Promise<SearchResults>;
}

const ipcSource: ContentSource = {
  search: (text) => commands.search({ text, projectId: null, file: null, specId: null }),
};
let source: ContentSource = ipcSource;

export function setContentSource(next: ContentSource | null): void {
  source = next ?? ipcSource;
}

/** Why a result was not opened (R4): it moved away, became ambiguous or could not be checked. */
export type ContentNotice = Exclude<HitCheck, { kind: "found" }>;

interface ContentState {
  /** The term searched; "" when the content is not searched. */
  term: string;
  /** The answer for `term`; `null` until the first one arrives. */
  results: SearchResults | null;
  loading: boolean;
  error: CmdError | null;
  notice: ContentNotice | null;
  /** A new term: what was shown goes, and its answer comes after a pause in typing. */
  request: (term: string) => void;
  /** The same term again (the index changed, "Tentar de novo"), keeping what is shown. */
  refresh: () => void;
  setNotice: (notice: ContentNotice | null) => void;
  clear: () => void;
}

let seq = 0;
let timer: ReturnType<typeof setTimeout> | null = null;

function stopTimer(): void {
  if (timer) clearTimeout(timer);
  timer = null;
}

export const useContent = create<ContentState>((set, get) => {
  const run = async () => {
    const term = get().term;
    if (term === "") return;
    // Every request takes a new token: an answer that comes back after a newer request (another
    // term, or the same term after the index changed) is dropped (FND-03).
    const id = ++seq;
    set({ loading: true, error: null });
    try {
      const results = await source.search(term);
      if (id === seq && get().term === term) set({ results, loading: false });
    } catch (e) {
      if (id === seq && get().term === term) set({ error: asCmdError(e), loading: false });
    }
  };
  return {
    term: "",
    results: null,
    loading: false,
    error: null,
    notice: null,
    request: (term) => {
      if (term === get().term) return;
      stopTimer();
      // Invalidates an answer on its way at once, before the pause ends.
      seq++;
      set({ term, results: null, error: null, notice: null, loading: term !== "" });
      if (term === "") return;
      timer = setTimeout(() => {
        timer = null;
        void run();
      }, CONTENT_DEBOUNCE_MS);
    },
    refresh: () => {
      if (get().term === "") return;
      stopTimer();
      void run();
    },
    setNotice: (notice) => set({ notice }),
    clear: () => {
      stopTimer();
      seq++;
      set({ term: "", results: null, loading: false, error: null, notice: null });
    },
  };
});
