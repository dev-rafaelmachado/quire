import { devParam } from "../../lib/devParams";
import { create } from "zustand";
import { type Access, asCmdError, type CmdError, commands, type EditableFile, type ExternalLink, type FileContent, type OpenOrigin, type SpecDetail } from "../../lib/ipc";
import { stripHeaderMapped } from "../../lib/markdown/header";
import { ancestry, buildDoc, type Doc, outline, type OutlineEntry, toHast } from "../../lib/markdown/pipeline";
import { useEditor } from "../editor/store";
import { displayed } from "./labels";

/** Tab id of the "outros" tab; primary tabs use their file name. */
export const OTHERS = "\u0000others";

export interface TabCounts {
  gates?: number;
  lessons?: number;
}

export interface Jump {
  /** Outline entry the jump led to: the heading itself, or the nearest one above it that the
   *  outline lists. */
  id: string;
  /** Scroll position the jump left the column at; `null` until it has scrolled. */
  top: number | null;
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
  /** The section of the last jump (a reference, a search, the outline), which stays active until
   *  the reader scrolls (AJU-02). */
  jump: Jump | null;
  /** The jump scrolled the column, which now stands at `top`. */
  landed: (top: number) => void;
  error: CmdError | null;
  /** The shown file is a link C4a left out (out of the worktree or broken): what it leads to
   *  and what the session allows for it (SCU-01). `null` for files of the spec. */
  link: ExternalLink | null;
  /** Why the last choice about `link` was not applied. */
  linkError: CmdError | null;
  linkBusy: boolean;
  /** Opens the shown link for reading, or allows editing it, for the destination on screen
   *  (SCU-01, SCU-02). True when the backend accepted the choice. */
  chooseLink: (access: Access) => Promise<boolean>;
  /** Closes what was allowed for the shown link: its content leaves the screen. */
  revokeLink: () => Promise<void>;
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
  /** The file the position is of: an editor still open on another one leaves it alone (LED-04). */
  positionOf: { instanceId: number | null; file: string } | null;
  /** Asks for the position of a navigation; `null` fields clear it. */
  requestPosition: (p: { line?: number | null; anchor?: string | null; scrollTop?: number | null; of?: { instanceId: number | null; file: string } | null }) => void;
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

/** An entry C4a left out of the open spec: a link out of the worktree or a broken link. Shown
 *  only through its link panel; its bytes are read only after a choice (SCU-01). */
export function isExcluded(detail: SpecDetail | null, name: string | null): boolean {
  return detail !== null && name !== null && detail.excluded.some((e) => e.name === name);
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

/** What the session allows for `link`, as the editor depends on it. */
function accessOf(link: ExternalLink | null): Access | "closed" | null {
  return link === null ? null : (link.access ?? "closed");
}

/** The editor's lock follows the access of the link it shows (SCU-01, SCU-02, EDT-08): closed is
 *  `outside_worktree`, open for reading is `edit_external`, editing allowed has no lock. The
 *  editor asks the backend again once the access changed. `force` is a choice of the user (the
 *  buffer is locked, or its edits were already dealt with); without it unsaved edits are kept,
 *  and the backend refuses to save them where the access no longer allows it. */
async function followAccess(instanceId: number, file: string, force: boolean): Promise<void> {
  const editor = useEditor.getState();
  const buffer = editor.buffer;
  if (!buffer || buffer.instanceId !== instanceId || buffer.name !== file) return;
  if (!force && editor.dirty) return;
  await editor.load(instanceId, file);
}

/** Asks where the excluded `file` leads and reads it when the session allows it (SCU-01). `keep`
 *  leaves the choice error and the reading position as they are (a re-read). */
async function loadLink(instanceId: number, file: string, keep: boolean): Promise<void> {
  const s = useSpecView;
  try {
    const before = s.getState().link;
    const link = await commands.externalLink(instanceId, file);
    if (s.getState().file !== file) return;
    s.setState(keep ? { link } : { link, linkError: null });
    // A re-read that finds another access (the link was pointed elsewhere): the editor follows.
    if (before !== null && before.name === file && accessOf(before) !== accessOf(link)) await followAccess(instanceId, file, false);
    if (link.state === "external" && link.access !== null && link.access !== undefined) await readLink(instanceId, file, s.getState().detail, keep);
    else s.setState({ content: null, doc: null, outline: [] });
  } catch (e) {
    if (s.getState().file === file) s.setState({ link: null, content: null, doc: null, outline: [], error: asCmdError(e) });
  }
}

/** Reads the destination of the excluded `file`; the backend checks the choice (SCU-05). */
async function readLink(instanceId: number, file: string, detail: SpecDetail | null, keep: boolean): Promise<void> {
  const s = useSpecView;
  try {
    const content = await commands.readFile(instanceId, file);
    if (s.getState().file !== file) return;
    const doc = content.kind === "markdown" && content.text !== null ? docOf(content.text, detail?.headerFiles.includes(file) ?? false) : null;
    s.setState({ content, doc, outline: doc ? outline(doc) : [], ...(keep ? {} : { collapsed: EMPTY }) });
  } catch (e) {
    if (s.getState().file !== file) return;
    s.setState({ content: null, doc: null, outline: [], linkError: asCmdError(e) });
  }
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
  jump: null,
  error: null,
  link: null,
  linkError: null,
  linkBusy: false,
  chosen: {},
  requestedTab: null,
  pendingLine: null,
  requestLine: (pendingLine) => set({ pendingLine }),
  flashLine: null,
  anchor: null,
  scrollTo: null,
  positionOf: null,
  requestPosition: ({ line = null, anchor = null, scrollTop = null, of = null }) => set({ flashLine: line, anchor, scrollTo: scrollTop, positionOf: of }),
  notice: null,
  setNotice: (notice) => set({ notice }),
  origin: "direct",
  openNextFrom: (origin) => {
    pendingOrigin = origin;
  },
  open: async (specId, origin = "direct") => {
    const from = pendingOrigin ?? origin;
    if (specId !== null) pendingOrigin = null;
    set({ specId, origin: from, detail: null, tab: null, file: null, content: null, doc: null, outline: [], counts: {}, error: null, link: null, linkError: null });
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
      if (wanted !== null && (detail.tabs.includes(wanted) || detail.others.includes(wanted) || isExcluded(detail, wanted))) await get().showFile(wanted);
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
      // A link out of the worktree: ask again where it leads; its content follows the choice.
      if (isExcluded(next, file)) {
        await loadLink(instance.id, file, true);
        return;
      }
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
    } else if (detail.others.includes(file) || isExcluded(detail, file)) {
      set({ tab: OTHERS });
      await get().show(file);
    }
  },
  selectTab: async (tab) => {
    const { detail } = get();
    if (!detail) return;
    set({ tab });
    const file = tab === OTHERS ? (detail.others[0] ?? detail.excluded[0]?.name) : detail.missingFiles.includes(tab) ? undefined : tab;
    if (file) await get().show(file);
    else set({ file: null, content: null, doc: null, outline: [] });
  },
  show: async (file) => {
    const { detail } = get();
    const instance = detail ? displayed(detail) : undefined;
    if (!detail || !instance) return;
    set({ file, content: null, doc: null, outline: [], collapsed: EMPTY, active: null, jump: null, error: null, link: null, linkError: null, linkBusy: false });
    if (isExcluded(detail, file)) {
      await loadLink(instance.id, file, false);
      return;
    }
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
  chooseLink: async (access) => {
    const { detail, file, link } = get();
    const instance = detail ? displayed(detail) : undefined;
    if (!instance || file === null || link?.token == null) return false;
    set({ linkBusy: true, linkError: null });
    try {
      const next = await commands.allowExternal(instance.id, file, access, link.token);
      if (get().file !== file) return false;
      set({ link: next, linkBusy: false });
      await readLink(instance.id, file, detail, false);
      await followAccess(instance.id, file, true);
      return true;
    } catch (e) {
      if (get().file !== file) return false;
      // The link may lead elsewhere now: show the destination it has (SCU-02), then the refusal,
      // so the panel tells it once, with the link as it is now.
      await loadLink(instance.id, file, true);
      if (get().file === file) set({ linkError: asCmdError(e), linkBusy: false });
      return false;
    }
  },
  revokeLink: async () => {
    const { detail, file } = get();
    const instance = detail ? displayed(detail) : undefined;
    if (!instance || file === null || !get().link) return;
    set({ linkBusy: true, linkError: null });
    try {
      const next = await commands.revokeExternal(instance.id, file);
      if (get().file !== file) return;
      set({ link: next, linkBusy: false, content: null, doc: null, outline: [] });
      await followAccess(instance.id, file, true);
    } catch (e) {
      if (get().file === file) set({ linkError: asCmdError(e), linkBusy: false });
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
      jump: null,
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
    const { doc, outline: entries, collapsed, scrollRequest } = get();
    const path = doc ? ancestry(doc, id) : [];
    const next = new Set(collapsed);
    for (const p of path) next.delete(p);
    const section = [...path].reverse().find((p) => entries.some((e) => e.id === p));
    set({ collapsed: next, active: id, jump: section ? { id: section, top: null } : null, scrollRequest: scrollRequest + 1 });
  },
  landed: (top) => set(({ jump }) => (jump ? { jump: { ...jump, top } } : {})),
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
