import { devParam } from "../../lib/devParams";
import { create } from "zustand";
import { asCmdError, type CmdError, commands, type EditableFile, type FileContent, type OpenOrigin, type SpecDetail } from "../../lib/ipc";
import { stripHeaderMapped } from "../../lib/markdown/header";
import { ancestry, buildDoc, type Doc, outline, type OutlineEntry, toHast } from "../../lib/markdown/pipeline";
import { displayed } from "./labels";

/** Tab id of the "outros" tab; primary tabs use their file name. */
export const OTHERS = "\u0000others";

export interface TabCounts {
  gates?: number;
  lessons?: number;
}

interface SpecViewState {
  specId: number | null;
  detail: SpecDetail | null;
  tab: string | null;
  /** File shown in the center column. */
  file: string | null;
  content: FileContent | null;
  doc: Doc | null;
  outline: OutlineEntry[];
  counts: TabCounts;
  collapsed: ReadonlySet<string>;
  active: string | null;
  /** Bumped to ask the view to scroll to `active`. */
  scrollRequest: number;
  error: CmdError | null;
  /** Instance chosen per spec; lasts for the session (DUP-04). */
  chosen: Readonly<Record<number, number>>;
  /** File to show when the next spec opens (`quire open <file>`). */
  requestedTab: string | null;
  /** Source line of a section to scroll to once the file is rendered (search, SRC-06). */
  pendingLine: number | null;
  requestLine: (line: number | null) => void;
  /** Line to scroll to and highlight once the file is rendered (a followed reference, REF-04). */
  flashLine: number | null;
  /** Heading anchor to scroll to once the file is rendered (a link with `#anchor`). */
  anchor: string | null;
  /** Scroll position to restore once the file is rendered (back and forward, REF-07). */
  scrollTo: number | null;
  /** Asks for the position of a navigation; `null` fields clear it. */
  requestPosition: (p: { line?: number | null; anchor?: string | null; scrollTop?: number | null }) => void;
  /** Shows a file of the open spec: its tab, or the "outros" tab on that file. */
  showFile: (file: string) => Promise<void>;
  /** Message about a change made outside the app (WAT-04). */
  notice: string | null;
  setNotice: (notice: string | null) => void;
  /** How the open spec was opened: `queue` from "Precisa de mim" keeps the pair V1→V2 of a
   *  changed file before its "seen" mark moves (SEEN-01). Lasts while the spec stays open. */
  origin: OpenOrigin;
  /** The next `open` comes from `origin` (the queue calls this before selecting a spec, since
   *  the app opens the selected spec). */
  openNextFrom: (origin: OpenOrigin) => void;
  open: (specId: number | null, origin?: OpenOrigin) => Promise<void>;
  /** Re-reads the open spec after a change on disk, keeping tab, collapsed sections and
   *  scroll position (WAT-02). */
  refresh: () => Promise<void>;
  /** Shows another instance of the open spec, keeping the current tab (DUP-04). */
  switchInstance: (instanceId: number) => Promise<void>;
  selectTab: (tab: string) => Promise<void>;
  show: (file: string) => Promise<void>;
  /** A missing primary file was just created (NEW-04): its tab shows the template at once,
   *  before the index lists it; the next refresh brings the backend's view. */
  created: (file: EditableFile) => void;
  /** The file appeared on disk while it was being created (NEW-02): nothing was written; the
   *  tab shows the file on disk, with a notice, once the index lists it. */
  appeared: (name: string, notice: string) => Promise<void>;
  toggle: (id: string) => void;
  setActive: (id: string | null) => void;
  navigate: (id: string) => void;
}

const EMPTY: ReadonlySet<string> = new Set();

/** A primary file the open copy lacks: its tab offers to create it (NEW-01). */
export function isMissing(detail: SpecDetail | null, tab: string | null): boolean {
  return detail !== null && tab !== null && detail.missingFiles.includes(tab);
}

/** The file created by the app and not yet listed by the index: a refresh in between keeps it. */
let justCreated: string | null = null;

/** The rendered document; `data-line` keeps the file's line numbers even without the header
 *  block, so search results and the split view point at the right place. */
function docOf(text: string, header: boolean): Doc {
  if (!header) return buildDoc(toHast(text));
  const { text: shown, mapLine } = stripHeaderMapped(text);
  return buildDoc(toHast(shown, mapLine));
}
// `?tab=<file>` opens that tab of the first spec opened (screenshots and demos, with `?open=`).
let pendingTab: string | null =
  devParam("tab");
// The origin of the next spec opened. `?origin=queue` opens the first one as if from the queue
// (A3b demos, with `?open=`).
let pendingOrigin: OpenOrigin | null = devParam("origin") === "queue" ? "queue" : null;

async function loadCounts(detail: SpecDetail): Promise<TabCounts> {
  const instance = displayed(detail);
  if (!instance) return {};
  const counts: TabCounts = {};
  const jobs: Promise<void>[] = [];
  if (detail.tabs.includes("gates.jsonl")) {
    jobs.push(commands.getGates(instance.id).then((g) => void (counts.gates = g.counts.runs)));
  }
  if (detail.tabs.includes("lessons.jsonl")) {
    jobs.push(commands.getLessons(instance.id).then((l) => void (counts.lessons = l.lessons.length)));
  }
  await Promise.allSettled(jobs);
  return counts;
}

export const useSpecView = create<SpecViewState>((set, get) => ({
  specId: null,
  detail: null,
  tab: null,
  file: null,
  content: null,
  doc: null,
  outline: [],
  counts: {},
  collapsed: EMPTY,
  active: null,
  scrollRequest: 0,
  error: null,
  chosen: {},
  requestedTab: null,
  pendingLine: null,
  requestLine: (pendingLine) => set({ pendingLine }),
  flashLine: null,
  anchor: null,
  scrollTo: null,
  requestPosition: ({ line = null, anchor = null, scrollTop = null }) => set({ flashLine: line, anchor, scrollTo: scrollTop }),
  notice: null,
  setNotice: (notice) => set({ notice }),
  origin: "direct",
  openNextFrom: (origin) => {
    pendingOrigin = origin;
  },
  open: async (specId, origin = "direct") => {
    const from = pendingOrigin ?? origin;
    if (specId !== null) pendingOrigin = null;
    set({ specId, origin: from, detail: null, tab: null, file: null, content: null, doc: null, outline: [], counts: {}, error: null });
    if (specId === null) return;
    try {
      const detail = await commands.getSpec(specId, get().chosen[specId] ?? null).catch(() =>
        // The chosen copy may be gone (e.g. its worktree was removed): fall back to the default.
        commands.getSpec(specId, null),
      );
      if (get().specId !== specId) return;
      set({ detail });
      void loadCounts(detail).then((counts) => get().specId === specId && set({ counts }));
      const wanted = pendingTab ?? get().requestedTab;
      pendingTab = null;
      set({ requestedTab: null });
      if (wanted !== null && (detail.tabs.includes(wanted) || detail.others.includes(wanted))) await get().showFile(wanted);
      else if (wanted !== null && detail.missingFiles.includes(wanted)) await get().selectTab(wanted);
      else await get().selectTab(detail.tabs[0] ?? OTHERS);
    } catch (e) {
      set({ error: asCmdError(e) });
    }
  },
  refresh: async () => {
    const { specId, detail, file } = get();
    const instance = detail ? displayed(detail) : undefined;
    if (specId === null || !detail || !instance) return;
    try {
      const next = await commands.getSpec(specId, instance.id);
      if (get().specId !== specId) return;
      set({ detail: next });
      void loadCounts(next).then((counts) => get().specId === specId && set({ counts }));
      // The missing file of the open tab now exists (created here or outside): show it.
      const tab = get().tab;
      if (tab !== null && isMissing(detail, tab) && next.tabs.includes(tab)) {
        await get().selectTab(tab);
        return;
      }
      if (!file) return;
      if (justCreated === file) {
        if (!next.files.some((f) => f.name === file)) return;
        justCreated = null;
      }
      if (!next.files.some((f) => f.name === file)) {
        set({ content: null, doc: null, outline: [], notice: null, error: null });
        await get().selectTab(next.tabs[0] ?? OTHERS);
        return;
      }
      const content = await commands.readFile(instance.id, file);
      if (get().file !== file || get().specId !== specId) return;
      let doc: Doc | null = null;
      if (content.kind === "markdown" && content.text !== null) {
        doc = docOf(content.text, next.headerFiles.includes(file));
      }
      // Collapsed sections and the active heading are kept: ids come from the heading text.
      set({ content, doc, outline: doc ? outline(doc) : [] });
    } catch {
      // The instance may be gone; the list reconciliation decides what to show (WAT-04).
    }
  },
  switchInstance: async (instanceId) => {
    const { specId, tab } = get();
    if (specId === null) return;
    try {
      const detail = await commands.getSpec(specId, instanceId);
      if (get().specId !== specId) return;
      set(({ chosen }) => ({ detail, chosen: { ...chosen, [specId]: instanceId } }));
      void loadCounts(detail).then((counts) => get().specId === specId && set({ counts }));
      const keep = tab !== null && (tab === OTHERS ? detail.others.length + detail.excluded.length > 0 : detail.tabs.includes(tab) || detail.missingFiles.includes(tab));
      await get().selectTab(keep && tab !== null ? tab : (detail.tabs[0] ?? OTHERS));
    } catch (e) {
      set({ error: asCmdError(e) });
    }
  },
  showFile: async (file) => {
    const { detail } = get();
    if (!detail) return;
    if (detail.tabs.includes(file) || detail.missingFiles.includes(file)) {
      await get().selectTab(file);
    } else if (detail.others.includes(file)) {
      set({ tab: OTHERS });
      await get().show(file);
    }
  },
  selectTab: async (tab) => {
    const { detail } = get();
    if (!detail) return;
    set({ tab });
    const file = tab === OTHERS ? detail.others[0] : detail.missingFiles.includes(tab) ? undefined : tab;
    if (file) await get().show(file);
    else set({ file: null, content: null, doc: null, outline: [] });
  },
  show: async (file) => {
    const { detail } = get();
    const instance = detail ? displayed(detail) : undefined;
    if (!detail || !instance) return;
    set({ file, content: null, doc: null, outline: [], collapsed: EMPTY, active: null, error: null });
    try {
      const content = await commands.readFile(instance.id, file);
      if (get().file !== file) return;
      let doc: Doc | null = null;
      if (content.kind === "markdown" && content.text !== null) {
        doc = docOf(content.text, detail.headerFiles.includes(file));
      }
      set({ content, doc, outline: doc ? outline(doc) : [] });
    } catch (e) {
      set({ error: asCmdError(e) });
    }
  },
  created: (file) => {
    const { detail } = get();
    if (!detail) return;
    const name = file.name;
    const text = file.text ?? "";
    const size = new TextEncoder().encode(text).length;
    const next: SpecDetail = {
      ...detail,
      tabs: detail.tabs.includes(name) ? detail.tabs : [...detail.tabs, name],
      missingFiles: detail.missingFiles.filter((n) => n !== name),
      files: detail.files.some((f) => f.name === name) ? detail.files : [...detail.files, { name, size, mtimeMs: null, primary: true }],
    };
    const doc = docOf(text, detail.headerFiles.includes(name));
    justCreated = name;
    set({
      detail: next,
      tab: name,
      file: name,
      // Created by the app and not yet read back: no version on disk was shown yet.
      content: { name, kind: "markdown", size, text, large: false, fingerprint: "" },
      doc,
      outline: outline(doc),
      collapsed: EMPTY,
      active: null,
      error: null,
    });
  },
  appeared: async (name, notice) => {
    set({ notice });
    if (get().tab !== name) return;
    await get().refresh();
  },
  toggle: (id) =>
    set(({ collapsed }) => {
      const next = new Set(collapsed);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return { collapsed: next };
    }),
  setActive: (active) => set({ active }),
  navigate: (id) => {
    const { doc, collapsed, scrollRequest } = get();
    const path = doc ? ancestry(doc, id) : [];
    const next = new Set(collapsed);
    for (const p of path) next.delete(p);
    set({ collapsed: next, active: id, scrollRequest: scrollRequest + 1 });
  },
}));

/** The scroll area of the center column, registered by the view: navigation reads its position
 *  before leaving a file (REF-07). */
let scroller: HTMLElement | null = null;
export function registerScroller(el: HTMLElement | null): void {
  scroller = el;
}
export function currentScrollTop(): number | null {
  return scroller ? scroller.scrollTop : null;
}
