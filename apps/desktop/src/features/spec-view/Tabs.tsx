import { FilePlus, FolderOpen } from "lucide-react";
import { type RefObject, useEffect, useRef, useState } from "react";
import { t } from "../../lib/i18n";
import type { SpecDetail } from "../../lib/ipc";
import { cx } from "../../ui";
import { type SelectResult, useRovingFocus } from "../../ui/roving";
import { type TabCommand, useTabShortcuts } from "../../ui/shortcuts";
import { displayed, tabLabel } from "./labels";
import { OTHERS, type TabCounts } from "./store";

function count(file: string, detail: SpecDetail, counts: TabCounts): string | null {
  if (file === "tasks.md") {
    const p = displayed(detail)?.progress;
    return p ? `${p[0]}/${p[1]}` : null;
  }
  if (file === "gates.jsonl" && counts.gates !== undefined) return String(counts.gates);
  if (file === "lessons.jsonl" && counts.lessons !== undefined) return String(counts.lessons);
  return null;
}

interface TabsProps {
  detail: SpecDetail;
  counts: TabCounts;
  tab: string | null;
  /** File with unsaved changes in the editor (EDT-06). */
  unsaved?: string | null;
  /** May answer `false` (or a promise of it) when the switch was cancelled (KBD-03). */
  onSelect: (tab: string) => SelectResult;
}

/** Unsaved mark of a tab; the tab's accessible name says it too. */
function Dot() {
  return <span aria-hidden="true" className="size-1.5 flex-none rounded-full bg-warn" />;
}

/** Scroll position that shows a tab at `left`..`left + width` in a strip, with a margin for the
 *  edge fade; unchanged when the tab is already in view (RL-07). */
export function revealOffset(scroll: number, view: number, left: number, width: number, margin = 32): number {
  if (left - margin < scroll) return Math.max(0, left - margin);
  if (left + width + margin > scroll + view) return left + width + margin - view;
  return scroll;
}

/** Which ends of the strip hide tabs, to fade them (RL-07). */
function useEdges(strip: RefObject<HTMLDivElement | null>, deps: readonly unknown[]): { left: boolean; right: boolean } {
  const [edges, setEdges] = useState({ left: false, right: false });
  useEffect(() => {
    const el = strip.current;
    if (!el) return;
    const update = () => {
      const left = el.scrollLeft > 1;
      const right = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
      setEdges((e) => (e.left === left && e.right === right ? e : { left, right }));
    };
    update();
    el.addEventListener("scroll", update, { passive: true });
    const ro = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(update);
    ro?.observe(el);
    return () => {
      el.removeEventListener("scroll", update);
      ro?.disconnect();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
  return edges;
}

/** One tab per primary file that exists, the missing Markdown ones (NEW-01), then "outros"
 *  (VIW-01). One tab stop, arrows, Home and End; selection follows focus (KBD-01). Ctrl+1…5,
 *  Ctrl+[ and Ctrl+] switch tabs while this is the active component (KBD-02). */
export function Tabs({ detail, counts, tab, unsaved = null, onSelect }: TabsProps) {
  const othersUnsaved = unsaved !== null && detail.others.includes(unsaved);
  // Links out of the worktree and broken links are listed under "outros", never opened (C4a).
  const extra = detail.others.length + detail.excluded.length;
  const tabClass = (selected: boolean) =>
    cx(
      // A long file name is cut, never the strip: each tab has a ceiling and its full name in the
      // tooltip (RL-07).
      "-mb-px flex h-10 max-w-[180px] flex-none items-center gap-1.5 border-b-2 px-3 whitespace-nowrap",
      selected ? "border-acc font-semibold text-text" : "border-transparent font-medium text-muted hover:text-text",
    );
  const strip = useRef<HTMLDivElement>(null);
  const items = [...detail.tabs, ...detail.missingFiles, ...(extra > 0 ? [OTHERS] : [])];
  const roving = useRovingFocus({ items, selected: tab, onSelect });
  const run = (cmd: TabCommand): boolean => {
    const next = cmd.kind === "nth" ? (items[cmd.index] ?? null) : roving.target(cmd.kind);
    if (next === null) return false;
    if (next === tab) return true;
    // From the tab strip the focus follows the tab; from elsewhere it stays, and comes back there
    // if the switch is cancelled (KBD-03).
    const focused = document.activeElement;
    const inStrip = focused instanceof Node && (strip.current?.contains(focused) ?? false);
    void roving.select(next, { focus: inStrip, restore: inStrip ? null : focused });
    return true;
  };
  // The tabs own the shortcuts while the focus is in the center column or was there last.
  useTabShortcuts((node) => (strip.current?.closest("main") ?? strip.current?.parentElement)?.contains(node) ?? false, run);
  const edges = useEdges(strip, [detail, tab]);
  // The selected tab is kept in view when it changes (from the keyboard, a link, a reload) and
  // when the strip narrows: the right column opens after the file loads and takes 248-320 px.
  useEffect(() => {
    const el = strip.current;
    if (!el) return;
    const reveal = () => {
      const sel = el.querySelector<HTMLElement>("[aria-selected=true]");
      if (sel) el.scrollLeft = revealOffset(el.scrollLeft, el.clientWidth, sel.offsetLeft, sel.offsetWidth);
    };
    reveal();
    const ro = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(reveal);
    ro?.observe(el);
    return () => ro?.disconnect();
  }, [tab, detail]);
  return (
    <div className="relative flex-none">
    <div ref={strip} role="tablist" aria-label={t("specView.tabsLabel")} className="relative flex h-[41px] items-center gap-0.5 overflow-x-auto border-b border-line px-4 [scrollbar-width:none]">
      {detail.tabs.map((file) => {
        const n = count(file, detail, counts);
        return (
          <button
            key={file}
            type="button"
            role="tab"
            aria-selected={tab === file}
            aria-label={unsaved === file ? t("editor.unsavedTab", { name: tabLabel(file) }) : undefined}
            title={tabLabel(file)}
            {...roving.item(file)}
            onClick={() => void roving.select(file)}
            className={tabClass(tab === file)}
          >
            <span className="min-w-0 truncate">{tabLabel(file)}</span>
            {n !== null ? <span className="font-code text-xs text-faint">{n}</span> : null}
            {unsaved === file ? <Dot /> : null}
          </button>
        );
      })}
      {detail.missingFiles.map((file) => (
        <button
          key={file}
          type="button"
          role="tab"
          aria-selected={tab === file}
          aria-label={t("create.missingTab", { name: tabLabel(file) })}
          title={t("create.missing")}
          {...roving.item(file)}
          onClick={() => void roving.select(file)}
          className={cx(
            "-mb-px flex h-10 max-w-[180px] flex-none items-center gap-1.5 border-b-2 px-3 whitespace-nowrap",
            tab === file ? "border-acc font-semibold text-text" : "border-transparent font-medium text-faint hover:text-text",
          )}
        >
          <FilePlus aria-hidden="true" className="size-3.5 flex-none" />
          <span className="min-w-0 truncate">{tabLabel(file)}</span>
        </button>
      ))}
      {extra > 0 ? (
        <>
          {detail.tabs.length > 0 ? <span aria-hidden="true" className="mx-2 h-4 w-px flex-none bg-line" /> : null}
          <button
            type="button"
            role="tab"
            aria-selected={tab === OTHERS}
            aria-label={`${t("specView.othersLabel")} (${extra})`}
            {...roving.item(OTHERS)}
            onClick={() => void roving.select(OTHERS)}
            className={tabClass(tab === OTHERS)}
          >
            <FolderOpen aria-hidden="true" className="size-3.5" />
            {t("specView.others")}
            <span className="font-code text-xs text-faint">{extra}</span>
            {othersUnsaved ? <Dot /> : null}
          </button>
        </>
      ) : null}
    </div>
      {edges.left ? <span aria-hidden="true" className="pointer-events-none absolute inset-y-0 left-0 w-8 bg-linear-to-r from-bg to-transparent" /> : null}
      {edges.right ? <span aria-hidden="true" className="pointer-events-none absolute inset-y-0 right-0 w-8 bg-linear-to-l from-bg to-transparent" /> : null}
    </div>
  );
}
