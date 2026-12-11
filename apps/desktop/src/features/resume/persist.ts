// What navigation.json keeps of the interface (RES-07): the filters of the sidebar and of the
// queue, the collapsed projects and the palette's recent items. Read once on start, then written
// as a patch when one of them changes; the columns are kept by `app/columns` (LAY-05) and the
// recents only move by a visit. Everything is by identity (project keys, folders, paths), so a
// rebuilt index finds it as it was.
import { commands, type Navigation, type NavigationPatch, type SignalKind } from "../../lib/ipc";
import { usePalette } from "../palette/store";
import { NO_FILTER, WEIGHT } from "../queue/model";
import { useQueue } from "../queue/store";
import { displayed } from "../spec-view/labels";
import { OTHERS, useSpecView } from "../spec-view/store";
import type { StatusFilter } from "../workspace/model";
import { URL_SIDEBAR_FILTER, useWorkspace } from "../workspace/store";
import { resumeSource } from "./store";

/** Names of the filters in navigation.json. */
export const FILTER = {
  text: "sidebar.text",
  status: "sidebar.status",
  projects: "queue.projects",
  kinds: "queue.kinds",
} as const;

const STATUSES: readonly StatusFilter[] = ["all", "inProgress", "done"];
const WRITE_DELAY = 400;
const VISIT_DELAY = 600;

interface Kept {
  filters: Record<string, string>;
  collapsed: string[];
  palette: string[];
}

function strings(text: string | undefined): string[] {
  if (text === undefined) return [];
  try {
    const value: unknown = JSON.parse(text);
    return Array.isArray(value) ? value.filter((v): v is string => typeof v === "string") : [];
  } catch {
    return [];
  }
}

function isKind(value: string): value is SignalKind {
  return value in WEIGHT;
}

/** What the stores show now, in the shape navigation.json keeps. Defaults are left out. */
function current(): Kept {
  const ws = useWorkspace.getState();
  const queue = useQueue.getState().filter;
  const filters: Record<string, string> = {};
  if (ws.text !== "") filters[FILTER.text] = ws.text;
  if (ws.status !== "all") filters[FILTER.status] = ws.status;
  if (queue.projects.length > 0) filters[FILTER.projects] = JSON.stringify(queue.projects);
  if (queue.kinds.length > 0) filters[FILTER.kinds] = JSON.stringify(queue.kinds);
  return { filters, collapsed: Object.keys(ws.collapsed).sort(), palette: [...usePalette.getState().recent] };
}

/** Puts what was kept back into the stores. */
function apply(nav: Navigation): void {
  const f = nav.filters;
  const status = f[FILTER.status];
  useWorkspace.setState({
    text: URL_SIDEBAR_FILTER ?? f[FILTER.text] ?? "",
    status: STATUSES.find((s) => s === status) ?? "all",
    collapsed: Object.fromEntries(nav.collapsed.map((key) => [key, true] as const)),
  });
  const projects = strings(f[FILTER.projects]);
  const kinds = strings(f[FILTER.kinds]).filter(isKind);
  if (projects.length > 0 || kinds.length > 0) useQueue.getState().setFilter({ ...NO_FILTER, projects, kinds });
  if (nav.palette.length > 0) usePalette.setState({ recent: nav.palette });
}

const same = (a: readonly string[], b: readonly string[]) => a.length === b.length && a.every((v, i) => v === b[i]);
const sameMap = (a: Record<string, string>, b: Record<string, string>) => {
  const keys = Object.keys(a);
  return keys.length === Object.keys(b).length && keys.every((k) => a[k] === b[k]);
};

/** The fields of `next` that differ from `last`, or null when nothing changed. */
export function patchOf(last: Kept, next: Kept): NavigationPatch | null {
  const patch: NavigationPatch = {};
  if (!sameMap(last.filters, next.filters)) patch.filters = next.filters;
  if (!same(last.collapsed, next.collapsed)) patch.collapsed = next.collapsed;
  if (!same(last.palette, next.palette)) patch.palette = next.palette;
  return Object.keys(patch).length > 0 ? patch : null;
}

let started: Promise<void> | null = null;
let stop: (() => void) | null = null;

/** Restores what was kept, then keeps it as it changes. Runs once per app run. */
export function keepNavigation(): Promise<void> {
  started ??= (async () => {
    let nav: Navigation | null = null;
    try {
      nav = await commands.getNavigation();
    } catch {
      // No saved state (or none readable): the defaults stay.
    }
    if (nav) apply(nav);
    let last = current();
    let timer: ReturnType<typeof setTimeout> | null = null;
    const write = () => {
      timer = null;
      const next = current();
      const patch = patchOf(last, next);
      last = next;
      if (patch) void commands.updateNavigation(patch).catch(() => undefined);
    };
    const changed = () => {
      if (timer === null) timer = setTimeout(write, WRITE_DELAY);
    };
    const subs = [useWorkspace.subscribe(changed), useQueue.subscribe(changed), usePalette.subscribe(changed)];
    stop = () => {
      subs.forEach((s) => s());
      if (timer !== null) clearTimeout(timer);
    };
  })();
  return started;
}

/** Back to a first start (tests). */
export function resetKeep(): void {
  stop?.();
  stop = null;
  started = null;
}

// ---------------------------------------------------------------------------------------------
// Visits (RES-01, RES-03): the copy and the tab on screen, once they settle, go first in the
// recents. The backend turns the instance into its identity.

let lastVisit: string | null = null;

/** Records each spec, copy and tab the reader settles on. Returns the unsubscribe. */
export function recordVisits(delay = VISIT_DELAY): () => void {
  let timer: ReturnType<typeof setTimeout> | null = null;
  const unsubscribe = useSpecView.subscribe((s) => {
    if (!s.detail || s.tab === null) return;
    const copy = displayed(s.detail);
    if (!copy) return;
    // "Outros" keeps the file shown; a missing file is remembered as its tab.
    const file = s.tab === OTHERS ? s.file : s.tab;
    const tab = file === (s.detail.tabs[0] ?? null) ? null : file;
    const key = `${copy.id}\u0000${tab ?? ""}`;
    if (key === lastVisit) return;
    lastVisit = key;
    if (timer !== null) clearTimeout(timer);
    timer = setTimeout(() => {
      timer = null;
      void resumeSource()
        .visit(copy.id, tab)
        .catch(() => undefined);
    }, delay);
  });
  return () => {
    unsubscribe();
    if (timer !== null) clearTimeout(timer);
    lastVisit = null;
  };
}
