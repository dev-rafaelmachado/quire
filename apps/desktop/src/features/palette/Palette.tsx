import { CircleX, Command, FileText, Info, Loader2, Search } from "lucide-react";
import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from "react";
import { t } from "../../lib/i18n";
import type { SearchGroup, SearchHit, SearchResults } from "../../lib/ipc";
import { Button, ErrorText, tooltipProps } from "../../ui";
import { useEditor } from "../editor/store";
import { HitNotice } from "../search/HitNotice";
import { Snippet } from "../search/Snippet";
import { useSearch } from "../search/store";
import { keysText } from "../shortcuts/catalog";
import { useSpecView } from "../spec-view/store";
import { specTitle } from "../workspace/model";
import { specsUnknown, useWorkspace } from "../workspace/store";
import { CONTENT_MIN, contentTerm, useContent } from "./content";
import { rank } from "./fuzzy";
import { middleEllipsis } from "./middle";
import { type PaletteItem, paletteItems } from "./items";
import { SEARCH_PREFIX, setPaletteOpener, usePalette } from "./store";

const SHOWN = 50;
/** Specs and commands kept above the snippets when the content is searched too (FND-02). */
const ITEMS_WITH_CONTENT = 8;

/** The top bar's search field: the focus goes back to it when the palette was opened with the
 *  focus on nothing (Ctrl+K on the page). */
export const FIND_FIELD = "[data-find-field]";

interface Row {
  id: string;
  label: string;
  /** A shortcut, short and shown whole. */
  hint?: string;
  /** The project of a spec or the branch of a snippet: the title has priority, so this is cut
   *  first, in the middle, to PLACE_MAX characters; the whole name is in the tooltip and in the
   *  option's accessible name (RL-17). */
  place?: string;
  snippet?: string;
  icon: "spec" | "command" | "hit";
  run: () => void;
  /** A content result, opened through the search's own path after R4 (FND-05). */
  hit?: { group: SearchGroup; hit: SearchHit };
}

interface Section {
  id: string;
  /** Name of the group for assistive technology. */
  label: string;
  /** The spec of a group of snippets, shown above them. */
  spec?: { key: string; title: string; project: string };
  /** The label is shown above the rows (only when the list mixes items and snippets). */
  heading: boolean;
  rows: Row[];
}

function itemRows(query: string, items: PaletteItem[], recent: string[], limit: number): Row[] {
  const toRow = (i: PaletteItem): Row => ({ id: i.id, label: i.label, ...(i.hint ? { hint: i.hint } : {}), ...(i.place ? { place: i.place } : {}), icon: i.group, run: i.run });
  if (query.trim() === "") {
    const byId = new Map(items.map((i) => [i.id, i]));
    const first = recent.flatMap((id) => (byId.has(id) ? [byId.get(id) as PaletteItem] : []));
    const rest = items.filter((i) => !recent.includes(i.id));
    return [...first, ...rest].slice(0, limit).map(toRow);
  }
  return items
    .map((i) => ({ i, s: rank(query, i) }))
    .filter((x): x is { i: PaletteItem; s: number } => x.s !== null)
    .sort((a, b) => b.s - a.s)
    .slice(0, limit)
    .map((x) => toRow(x.i));
}

/** One group per spec, as the full-screen search; at most SHOWN snippets in all. */
function contentSections(groups: SearchGroup[]): Section[] {
  const specs = new Map(useWorkspace.getState().projects.flatMap((p) => p.specs.map((s) => [s.id, s] as const)));
  const out: Section[] = [];
  let left = SHOWN;
  for (const g of groups) {
    if (left <= 0) break;
    const hits = g.hits.slice(0, left);
    left -= hits.length;
    const summary = specs.get(g.specId);
    const key = g.issueKey ?? g.folder;
    const title = summary ? specTitle(summary) : (g.title ?? g.folder);
    out.push({
      id: `content:${g.specId}`,
      label: t("palette.contentGroup", { key, title, project: g.project }),
      spec: { key, title, project: g.project },
      heading: true,
      rows: hits.map((h) => ({
        id: `hit:${g.specId}:${h.instanceId}:${h.file}:${h.line}`,
        label: h.heading ? `${h.file} · ${h.heading}` : h.file,
        ...(h.branch ? { place: h.branch } : {}),
        snippet: h.snippet,
        icon: "hit" as const,
        run: () => undefined,
        hit: { group: g, hit: h },
      })),
    });
  }
  return out;
}

function countHits(results: SearchResults | null): number {
  return results ? results.groups.reduce((n, g) => n + g.hits.length, 0) : 0;
}

/** A project or branch beside a title (RL-17): never wider than PLACE_MAX characters, cut in the
 *  middle, so the title keeps the room. A cut name shows whole in the app's tooltip, and the
 *  accessible name reads it whole. */
function Place({ name, className }: { name: string; className: string }) {
  const shown = middleEllipsis(name);
  if (shown === name) return <span className={`flex-none whitespace-nowrap ${className}`}>{name}</span>;
  return (
    <span data-place className={`flex-none whitespace-nowrap ${className}`} {...tooltipProps(name)}>
      <span aria-hidden="true">{shown}</span>
      <span className="sr-only">{name}</span>
    </span>
  );
}

/** Ctrl+K and the top bar's search field (B2): specs, commands and, after "/" or CONTENT_MIN
 *  letters, snippets of the content grouped by spec, in one list (CMD-01..05, FND-01..FND-06).
 *  It only reads: what it runs is a navigation, a view change or the save the editor already
 *  had (FND-06). */
export function Palette() {
  const open = usePalette((s) => s.open);
  const query = usePalette((s) => s.query);
  const recent = usePalette((s) => s.recent);
  const { setOpen, setQuery, remember } = usePalette.getState();
  const results = useContent((s) => s.results);
  const loading = useContent((s) => s.loading);
  const error = useContent((s) => s.error);
  const notice = useContent((s) => s.notice);
  const indexing = useWorkspace((s) => s.scan?.phase === "scanning" || s.scan?.phase === "indexing");
  // The items follow what is loaded: specs, the open spec, the editor.
  const projects = useWorkspace((s) => s.projects);
  const unknown = useWorkspace(specsUnknown);
  const detail = useSpecView((s) => s.detail);
  const buffer = useEditor((s) => s.buffer);
  const mode = useEditor((s) => s.mode);
  const [active, setActive] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  /** What had the focus when the palette opened; it gets it back on Esc. */
  const opener = useRef<HTMLElement | null>(null);
  const slash = query.startsWith(SEARCH_PREFIX);
  const term = contentTerm(query);

  useEffect(() => {
    if (!open) return;
    opener.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    setPaletteOpener(opener.current);
    input.current?.focus();
  }, [open]);
  useEffect(() => setActive(0), [query]);
  // The content query follows the term; closing drops it (FND-02, FND-03).
  useEffect(() => {
    if (open) useContent.getState().request(term ?? "");
    else useContent.getState().clear();
  }, [open, term]);
  // The index changed (a scan, a project added or removed, a save): the same term again; the
  // answer for the old index, if it comes back later, is dropped (FND-03).
  const seenProjects = useRef(projects);
  useEffect(() => {
    if (seenProjects.current === projects) return;
    seenProjects.current = projects;
    if (open) useContent.getState().refresh();
  }, [open, projects]);

  const sections: Section[] = useMemo(() => {
    if (!open) return [];
    const out: Section[] = [];
    if (!slash) {
      const rows = itemRows(query, paletteItems(), recent, term !== null ? ITEMS_WITH_CONTENT : SHOWN);
      if (rows.length > 0) out.push({ id: "items", label: t("palette.items"), heading: term !== null, rows });
    }
    if (term) out.push(...contentSections(results?.groups ?? []));
    return out;
    // paletteItems() reads these stores; listing them keeps the items current.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, slash, term, query, recent, results, projects, detail, buffer, mode]);
  const list = useMemo(() => sections.flatMap((s) => s.rows), [sections]);

  if (!open) return null;
  const close = () => setOpen(false);
  /** Esc or a click outside: the focus goes back where it was, else to the search field. */
  const dismiss = () => {
    const back = opener.current;
    close();
    const usable = back && back !== document.body && back.isConnected && !back.closest("[inert]");
    (usable ? back : document.querySelector<HTMLElement>(FIND_FIELD))?.focus({ preventScroll: true });
  };
  const openHit = async ({ group, hit }: NonNullable<Row["hit"]>) => {
    const terms = useContent.getState().results?.terms ?? [];
    const check = await useSearch.getState().openHit(group, hit, { terms, before: close });
    if (check.kind === "found") return;
    // R4: nothing opened; the palette stays, says why and lists again.
    useContent.getState().setNotice(check);
    if (check.kind !== "failed") useContent.getState().refresh();
  };
  const runRow = (row: Row) => {
    if (row.id === "search") {
      setQuery(SEARCH_PREFIX);
      return;
    }
    if (row.hit) {
      void openHit(row.hit);
      return;
    }
    remember(row.id);
    close();
    row.run();
  };
  const onKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((a) => Math.min(list.length - 1, a + 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((a) => Math.max(0, a - 1));
    } else if (e.key === "Enter") {
      e.preventDefault();
      const row = list[active];
      if (row) runRow(row);
    } else if (e.key === "Escape") {
      e.preventDefault();
      dismiss();
    }
  };

  const searching = term !== null && term !== "";
  const waiting = searching && results === null && loading && !error;
  /** The one line under the list (FND-04): what the list is, or why it is empty. */
  const message = waiting
    ? t("palette.searching")
    : list.length === 0 && !error
      ? slash && !searching
        ? t("palette.searchHint")
        : unknown
          ? t("queue.configTitle")
          : `${t("palette.nothing")} ${t("palette.nothingHint", { keys: keysText("fullSearch") })}`
      : searching && !slash && results !== null && countHits(results) === 0
        ? t(unknown ? "queue.configTitle" : "palette.noContent")
        : term === null && query.trim() !== ""
          ? t("palette.contentHint", { n: CONTENT_MIN })
          : searching && results?.truncated
            ? t("search.truncated")
            : t("palette.keys");
  const activeId = list[active] ? `palette-opt-${active}` : undefined;
  let index = 0;
  return (
    <div className="fixed inset-0 z-50 flex items-start justify-center bg-black/30 px-4 pt-[12vh]" onMouseDown={(e) => e.target === e.currentTarget && dismiss()}>
      <div role="dialog" aria-modal="true" aria-label={t("palette.title")} className="flex max-h-[70vh] w-full max-w-[640px] flex-col overflow-hidden rounded-[var(--radius-lg)] border border-line bg-panel shadow-2xl">
        <div className="flex items-center gap-2 border-b border-line px-3">
          {slash ? <Search aria-hidden="true" className="size-4 flex-none text-faint" /> : <Command aria-hidden="true" className="size-4 flex-none text-faint" />}
          <input
            ref={input}
            role="combobox"
            aria-expanded="true"
            aria-controls="palette-list"
            aria-autocomplete="list"
            aria-activedescendant={activeId}
            aria-label={t("palette.input")}
            placeholder={t("palette.placeholder")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={onKey}
            className="h-11 min-w-0 flex-1 bg-transparent text-[14px] outline-none"
          />
          {searching && loading ? <Loader2 aria-hidden="true" className="size-4 flex-none animate-spin text-faint motion-reduce:animate-none" /> : null}
        </div>
        <div id="palette-list" role="listbox" aria-label={slash ? t("palette.results") : term !== null ? t("palette.mixed") : t("palette.items")} className="min-h-0 flex-1 overflow-y-auto p-1.5">
          {sections.map((section) => (
            <div key={section.id} role="group" aria-label={section.label}>
              {section.heading ? (
                <div data-section-heading aria-hidden="true" className="flex min-w-0 items-center gap-2 px-3 pt-2 pb-1 text-xs whitespace-nowrap" {...tooltipProps(section.spec ? section.label : undefined)}>
                  {section.spec ? (
                    // The same spec as its row above: same icon, key and title in the same type.
                    <>
                      <FileText aria-hidden="true" className="size-3.5 flex-none text-faint" />
                      <span className="flex-none font-medium text-text">{section.spec.key}</span>
                      <span className="min-w-0 truncate font-medium text-text">{section.spec.title}</span>
                      <Place name={section.spec.project} className="text-faint" />
                    </>
                  ) : (
                    <span className="font-medium text-muted">{section.label}</span>
                  )}
                </div>
              ) : null}
              {section.rows.map((row) => {
                const i = index++;
                return (
                  <div
                    key={row.id}
                    id={`palette-opt-${i}`}
                    role="option"
                    aria-selected={i === active}
                    onMouseEnter={() => setActive(i)}
                    onMouseDown={(e) => {
                      e.preventDefault();
                      runRow(row);
                    }}
                    className={`flex cursor-pointer flex-col gap-0.5 rounded-[var(--radius-md)] px-3 py-1.5 ${i === active ? "bg-raise" : ""}`}
                  >
                    <span className="flex items-center gap-2 text-[13px]">
                      {row.icon === "spec" ? <FileText aria-hidden="true" className="size-3.5 flex-none text-faint" /> : null}
                      <span className="min-w-0 flex-1 truncate">{row.label}</span>
                      {row.place ? <Place name={row.place} className="text-xs text-faint" /> : null}
                      {row.hint ? <span className="flex-none text-xs text-faint">{row.hint}</span> : null}
                    </span>
                    {row.snippet ? (
                      <span className="truncate text-[12px] text-muted">
                        <Snippet snippet={row.snippet} />
                      </span>
                    ) : null}
                  </div>
                );
              })}
            </div>
          ))}
        </div>
        <div className="flex flex-none flex-col gap-1.5 border-t border-line px-3 py-2 text-[12px] text-muted">
          {notice ? <HitNotice notice={notice} /> : null}
          {error ? (
            <div role="alert" className="flex flex-wrap items-center gap-x-3 gap-y-1 text-[12.5px]">
              <span className="flex min-w-0 flex-1 items-start gap-1.5">
                <CircleX aria-hidden="true" className="mt-0.5 size-4 flex-none text-err" />
                <span className="min-w-0 text-text">
                  <span className="font-semibold text-err">{t("palette.contentFailed")}</span> <ErrorText error={error} />
                </span>
              </span>
              <Button onClick={() => useContent.getState().refresh()}>{t("palette.retry")}</Button>
            </div>
          ) : null}
          <div role="status" className="flex min-h-5 flex-col gap-0.5">
            {indexing ? (
              <span className="flex items-center gap-1.5 text-text">
                <Info aria-hidden="true" className="size-3.5 flex-none text-acc" />
                {t("palette.indexing")}
              </span>
            ) : null}
            <span>{message}</span>
          </div>
        </div>
      </div>
    </div>
  );
}

/** Ctrl+K anywhere, the editor included (CMD-01): handled in the capture phase, before any
 *  other key binding. */
export function usePaletteShortcut(): void {
  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        e.stopPropagation();
        const p = usePalette.getState();
        p.setOpen(!p.open);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);
}
