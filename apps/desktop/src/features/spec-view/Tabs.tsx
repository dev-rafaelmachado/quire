import { ChevronDown, FilePlus, FolderOpen } from "lucide-react";
import { type ReactNode, type RefObject, useEffect, useId, useRef, useState } from "react";
import { t } from "../../lib/i18n";
import type { FileChanged, SpecDetail } from "../../lib/ipc";
import { cx, tooltipProps } from "../../ui";
import { type SelectResult, useRovingFocus } from "../../ui/roving";
import { type TabCommand, useTabShortcuts } from "../../ui/shortcuts";
import { ago, displayed, tabLabel } from "./labels";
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
  endControl?: ReactNode;
  tab: string | null;
  /** File with unsaved changes in the editor (EDT-06). */
  unsaved?: string | null;
  /** Files of the copy on screen that changed since the reader saw them (CHG-01). */
  changed?: Readonly<Record<string, FileChanged>>;
  /** May answer `false` (or a promise of it) when the switch was cancelled (KBD-03). */
  onSelect: (tab: string) => SelectResult;
}

/** Unsaved mark of a tab; the tab's accessible name says it too. */
function Dot() {
  return <span aria-hidden="true" className="size-1.5 flex-none rounded-full bg-warn" />;
}

/** "Alterada" mark of a tab; the tab's accessible name says it too (CHG-01). */
function ChangedMark() {
  return <span aria-hidden="true" data-changed-tab className="size-1.5 flex-none rounded-full bg-acc" />;
}

/** Accessible name and tooltip of a main tab, with its unsaved and "alterada" marks. */
export function tabNames(file: string, unsaved: boolean, changed: FileChanged | undefined, now = Date.now()): { label: string | undefined; title: string } {
  const name = tabLabel(file);
  if (!changed) return { label: unsaved ? t("editor.unsavedTab", { name }) : undefined, title: name };
  const when = ago(changed.changedAt ?? null, now, t);
  const label = unsaved ? `${t("editor.unsavedTab", { name })}; ${t("changes.badge")} ${when}` : t("changes.tab", { name, ago: when });
  return { label, title: t("changes.tabTitle", { name, ago: when }) };
}

/** Scroll position that shows a tab at `left`..`left + width` in a strip, with a margin for the
 *  edge fade; unchanged when the tab is already in view (RL-07). */
export function revealOffset(scroll: number, view: number, left: number, width: number, margin = 32): number {
  if (left - margin < scroll) return Math.max(0, left - margin);
  if (left + width + margin > scroll + view) return left + width + margin - view;
  return scroll;
}

interface Edges {
  left: boolean;
  right: boolean;
  /** Tabs not fully in view, in strip order, for the "more" menu. */
  hidden: string[];
}

/** Tabs of the strip not fully inside its visible part. */
export function hiddenTabs(el: HTMLElement): string[] {
  const from = el.scrollLeft - 1;
  const to = el.scrollLeft + el.clientWidth + 1;
  return [...el.querySelectorAll<HTMLElement>("[data-tab]")]
    .filter((tab) => tab.offsetLeft + tab.offsetWidth > to || tab.offsetLeft < from)
    .map((tab) => tab.dataset["tab"] ?? "");
}

/** Runs `fn` once the web fonts are in, when they were not yet: the first measure of the strip
 *  happens with the fallback font, whose wider tabs pushed "outros" into the "+1" menu for good
 *  (T23). Returns a cleanup that drops the call. */
export function afterFonts(fn: () => void): () => void {
  const fonts = typeof document === "undefined" ? undefined : (document as Document & { fonts?: FontFaceSet }).fonts;
  if (!fonts) return () => undefined;
  let live = true;
  const run = () => live && fn();
  void fonts.ready.then(run, () => undefined);
  fonts.addEventListener?.("loadingdone", run);
  return () => {
    live = false;
    fonts.removeEventListener?.("loadingdone", run);
  };
}

/** Which ends of the strip hide tabs, to fade them, and which tabs they hide (RL-07). The strip is
 *  measured again whenever it or any tab changes size, and when the fonts finish loading: a tab
 *  that narrows does not resize the strip, so watching the strip alone kept a stale "+n". */
function useEdges(strip: RefObject<HTMLDivElement | null>, deps: readonly unknown[]): Edges {
  const [edges, setEdges] = useState<Edges>({ left: false, right: false, hidden: [] });
  useEffect(() => {
    const el = strip.current;
    if (!el) return;
    const update = () => {
      const left = el.scrollLeft > 1;
      const right = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
      const hidden = left || right ? hiddenTabs(el) : [];
      setEdges((e) => (e.left === left && e.right === right && e.hidden.join("\u0000") === hidden.join("\u0000") ? e : { left, right, hidden }));
    };
    update();
    el.addEventListener("scroll", update, { passive: true });
    const ro = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(update);
    ro?.observe(el);
    for (const tab of el.querySelectorAll<HTMLElement>("[data-tab]")) ro?.observe(tab);
    const dropFonts = afterFonts(update);
    return () => {
      el.removeEventListener("scroll", update);
      ro?.disconnect();
      dropFonts();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
  return edges;
}

/** "+n" button at the end of the strip when tabs do not fit, with a menu of the hidden ones. The
 *  fade alone was too quiet: at 960 px the last tabs were cut with no hint (RL-07). */
function MoreTabs({ hidden, tab, name, onPick }: { hidden: string[]; tab: string | null; name: (file: string) => string; onPick: (file: string) => void }) {
  const [open, setOpen] = useState(false);
  const [start, setStart] = useState<"first" | "last">("first");
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const menuId = useId();
  const roving = useRovingFocus({ items: hidden, selected: null, orientation: "vertical", followFocus: false });
  const close = (refocus: boolean) => {
    setOpen(false);
    if (refocus) button.current?.focus();
  };
  // The menu opens on its first (or, from ↑, last) item.
  const first = hidden[0];
  const last = hidden[hidden.length - 1];
  useEffect(() => {
    if (!open) return;
    const target = start === "first" ? first : last;
    if (target !== undefined) roving.focus(target);
    const onDown = (e: PointerEvent) => {
      if (e.target instanceof Node && !box.current?.contains(e.target)) setOpen(false);
    };
    document.addEventListener("pointerdown", onDown);
    return () => document.removeEventListener("pointerdown", onDown);
    // Only when it opens: a hidden list that changes while open keeps the focus where it is.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  useEffect(() => {
    if (hidden.length === 0) setOpen(false);
  }, [hidden.length]);
  if (hidden.length === 0) return null;
  const label = t("specView.moreTabs", { n: hidden.length });
  return (
    <div ref={box} className="relative flex h-[41px] flex-none items-center border-b border-line pr-3 pl-1">
      <button
        ref={button}
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-label={label}
        {...tooltipProps(label)}
        onClick={() => {
          setStart("first");
          setOpen((o) => !o);
        }}
        onKeyDown={(e) => {
          if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
          e.preventDefault();
          setStart(e.key === "ArrowDown" ? "first" : "last");
          setOpen(true);
        }}
        className={cx(
          "inline-flex h-6 min-w-6 items-center justify-center gap-0.5 rounded-[var(--radius-sm)] border border-line-strong px-1.5 font-code text-xs",
          open ? "bg-raise text-text" : "bg-panel text-muted hover:bg-raise hover:text-text",
        )}
      >
        {t("specView.moreTabsCount", { n: hidden.length })}
        <ChevronDown aria-hidden="true" className="size-3.5" />
      </button>
      {open ? (
        <div
          id={menuId}
          role="menu"
          aria-label={t("specView.hiddenTabs")}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.preventDefault();
              close(true);
            } else if (e.key === "Tab") close(false);
          }}
          className="absolute top-[calc(100%+4px)] right-3 z-20 flex min-w-[200px] flex-col rounded-[var(--radius-md)] border border-line-strong bg-panel p-1 shadow-xl"
        >
          {hidden.map((file) => (
            <button
              key={file}
              type="button"
              role="menuitemradio"
              aria-checked={file === tab}
              {...roving.item(file)}
              onClick={() => {
                close(false);
                onPick(file);
              }}
              className={cx(
                "flex h-7 min-w-0 items-center gap-1.5 rounded-[var(--radius-sm)] px-2.5 text-left text-[12.5px] hover:bg-raise focus-visible:bg-raise",
                file === tab ? "font-semibold text-text" : "text-text",
              )}
            >
              <span className="min-w-0 truncate">{name(file)}</span>
            </button>
          ))}
        </div>
      ) : null}
    </div>
  );
}

/** One tab per primary file that exists, the missing Markdown ones (NEW-01), then "outros"
 *  (VIW-01). One tab stop, arrows, Home and End; selection follows focus (KBD-01). Ctrl+1…5,
 *  Ctrl+[ and Ctrl+] switch tabs while this is the active component (KBD-02). */
export function Tabs({ detail, counts, tab, unsaved = null, changed, endControl, onSelect }: TabsProps) {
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
    // Tabs before it may change width when the fonts come in, moving it out of view.
    const dropFonts = afterFonts(reveal);
    return () => {
      ro?.disconnect();
      dropFonts();
    };
  }, [tab, detail]);
  // After the reveal above, so the hidden tabs are read where the strip ended up.
  const edges = useEdges(strip, [detail, tab, counts]);
  // A tab that does not fit whole is listed in the "+n" menu and not drawn half cut in the strip.
  // Opacity, not display or visibility: the strip keeps its width (no feedback loop with the
  // measure) and the tab can still take the focus from the arrows, which brings it into view.
  const cut = new Set(edges.hidden);
  const cutClass = (file: string) => cut.has(file) && "pointer-events-none opacity-0 focus-visible:opacity-100";
  const name = (file: string) =>
    file === OTHERS ? `${t("specView.othersLabel")} (${extra})` : detail.missingFiles.includes(file) ? t("create.missingTab", { name: tabLabel(file) }) : tabLabel(file);
  return (
    <div className="relative flex flex-none">
      <div className="relative min-w-0 flex-1">
        <div ref={strip} role="tablist" aria-label={t("specView.tabsLabel")} className="relative flex h-[41px] items-center gap-0.5 overflow-x-auto border-b border-line px-4 [scrollbar-width:none]">
          {detail.tabs.map((file) => {
            const n = count(file, detail, counts);
            const names = tabNames(file, unsaved === file, changed?.[file]);
            return (
              <button
                key={file}
                type="button"
                role="tab"
                data-tab={file}
                aria-selected={tab === file}
                aria-label={names.label}
                {...tooltipProps(names.title)}
                {...roving.item(file)}
                onClick={() => void roving.select(file)}
                data-cut={cut.has(file) || undefined}
                className={cx(tabClass(tab === file), cutClass(file))}
              >
                <span className="min-w-0 truncate">{tabLabel(file)}</span>
                {n !== null ? <span className="font-code text-xs text-faint">{n}</span> : null}
                {changed?.[file] ? <ChangedMark /> : null}
                {unsaved === file ? <Dot /> : null}
              </button>
            );
          })}
          {detail.missingFiles.map((file) => (
            <button
              key={file}
              type="button"
              role="tab"
              data-tab={file}
              aria-selected={tab === file}
              aria-label={t("create.missingTab", { name: tabLabel(file) })}
              {...tooltipProps(t("create.missing"))}
              {...roving.item(file)}
              onClick={() => void roving.select(file)}
              className={cx(
                "-mb-px flex h-10 max-w-[180px] flex-none items-center gap-1.5 border-b-2 px-3 whitespace-nowrap",
                tab === file ? "border-acc font-semibold text-text" : "border-transparent font-medium text-faint hover:text-text",
                cutClass(file),
              )}
              data-cut={cut.has(file) || undefined}
            >
              <FilePlus aria-hidden="true" className="size-3.5 flex-none" />
              <span className="min-w-0 truncate">{tabLabel(file)}</span>
            </button>
          ))}
          {extra > 0 ? (
            <>
              {detail.tabs.length > 0 ? <span aria-hidden="true" data-tabs-separator className={cx("mx-2 h-4 w-px flex-none bg-line", cut.has(OTHERS) && "opacity-0")} /> : null}
              <button
                type="button"
                role="tab"
                data-tab={OTHERS}
                aria-selected={tab === OTHERS}
                aria-label={`${t("specView.othersLabel")} (${extra})`}
                {...roving.item(OTHERS)}
                onClick={() => void roving.select(OTHERS)}
                data-cut={cut.has(OTHERS) || undefined}
                className={cx(tabClass(tab === OTHERS), cutClass(OTHERS))}
              >
                <FolderOpen aria-hidden="true" className="size-3.5" />
                {t("specView.others")}
                <span className="font-code text-xs text-faint">{extra}</span>
                {othersUnsaved ? <Dot /> : null}
              </button>
            </>
          ) : null}
        </div>
        {edges.left ? <span aria-hidden="true" className="pointer-events-none absolute top-0 bottom-px left-0 w-8 bg-linear-to-r from-bg to-transparent" /> : null}
        {edges.right ? <span aria-hidden="true" className="pointer-events-none absolute top-0 bottom-px right-0 w-8 bg-linear-to-l from-bg to-transparent" /> : null}
      </div>
      <MoreTabs hidden={edges.hidden} tab={tab} name={name} onPick={(file) => void roving.select(file)} />
      {endControl ? <div className="flex flex-none items-center border-b border-line px-2">{endControl}</div> : null}
    </div>
  );
}
