// The problems of the copy while its file is edited (LED-04, LED-06): a counter in the editing bar,
// with the same number as the status strip, and a list that takes the cursor to each problem.
import { ChevronDown, CircleX, History, LoaderCircle, RefreshCw, ShieldCheck, TriangleAlert } from "lucide-react";
import { type CSSProperties, type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { t } from "../../lib/i18n";
import type { Problem } from "../../lib/ipc";
import { cx, ErrorText, tooltipProps } from "../../ui";
import { rovingMove, useRovingFocus } from "../../ui/roving";
import { currentEditor } from "../editor/EditorPane";
import { useEditor } from "../editor/store";
import { useNavigation } from "../navigation/store";
import { useSpecView } from "../spec-view/store";
import { type Lint, useLint } from "./analysed";
import { problemMessage } from "./messages";
import { byImportance, SeverityIcon } from "./ProblemsPanel";
import { useProblems } from "./store";

/** Under this width of the center column, the counter keeps its icons and numbers only. */
const COMPACT_WIDTH = 560;
/** The same while the result is out of date: its word and "Alterações não salvas" are on the line
 *  too, and Save stays on it (T23). */
const COMPACT_STALE_WIDTH = 720;
/** Room left between the list and the edge of the bar. */
const EDGE = 8;
const ICON = "size-3.5 flex-none";
const RETRY = "retry";

interface Entry {
  key: string;
  problem: Problem;
  /** Line now; null when it was deleted, or the result is of another text (LED-03). */
  line: number | null;
  here: boolean;
}

function useEntries({ report, version }: Lint): Entry[] {
  const buffer = useEditor((s) => s.buffer);
  const lines = useProblems((s) => s.lines);
  if (!report || !buffer) return [];
  const sorted = [...report.problems].sort(byImportance);
  // A problem the editor has no place for yet is on the line the lint saw, if it saw this text.
  const line = (p: Problem) => lines.get(p) ?? (!lines.has(p) && (version === undefined || version === buffer.base) ? p.line : null);
  const here = sorted.filter((p) => p.file === buffer.name).map((problem) => ({ problem, line: line(problem), here: true }));
  const others = sorted.filter((p) => p.file !== buffer.name).map((problem) => ({ problem, line: problem.line, here: false }));
  return [...here, ...others].map((e, i) => ({ ...e, key: String(i) }));
}

/** What the counter says, whole: its text, or its name when only the icons fit. */
function labelOf(lint: Lint): string {
  if (lint.loading) return t("editor.lint.checking");
  if (lint.error) return t("editor.lint.unavailable");
  if (!lint.report) return t("editor.lint.checking");
  const { errorCount: errors, warningCount: warnings } = lint.report;
  const parts = [errors > 0 ? t("problems.errors", { n: errors }) : null, warnings > 0 ? t("problems.warnings", { n: warnings }) : null].filter((p) => p !== null);
  const [first, second] = parts;
  const text = first === undefined ? t("editor.lint.clean") : second === undefined ? first : t("editor.lint.counts", { errors: first, warnings: second });
  return lint.stale ? t("editor.lint.outdated", { text }) : text;
}

function Face({ lint, compact }: { lint: Lint; compact: boolean }) {
  const word = (text: string) => (compact ? null : <span>{text}</span>);
  if (lint.loading || (!lint.report && !lint.error)) {
    return (
      <>
        <LoaderCircle aria-hidden="true" className={cx(ICON, "motion-safe:animate-spin")} />
        {word(t("editor.lint.checking"))}
      </>
    );
  }
  if (lint.error || !lint.report) {
    return (
      <span className="inline-flex items-center gap-1 text-warn">
        <TriangleAlert aria-hidden="true" className={ICON} />
        {word(t("editor.lint.unavailable"))}
      </span>
    );
  }
  const { errorCount: errors, warningCount: warnings } = lint.report;
  const part = (icon: ReactNode, text: string, n: number, tone: string) => (
    <span className={cx("inline-flex items-center gap-1", lint.stale ? undefined : tone)}>
      {icon}
      {compact ? n : text}
    </span>
  );
  const clean = errors + warnings === 0;
  return (
    <>
      {clean ? (
        <span className="inline-flex items-center gap-1">
          <ShieldCheck aria-hidden="true" className={ICON} />
          {word(t("editor.lint.clean"))}
        </span>
      ) : null}
      {errors > 0 ? part(<CircleX aria-hidden="true" className={ICON} />, t("problems.errors", { n: errors }), errors, "text-err") : null}
      {errors > 0 && warnings > 0 && !compact ? <span aria-hidden="true">·</span> : null}
      {warnings > 0 ? part(<TriangleAlert aria-hidden="true" className={ICON} />, t("problems.warnings", { n: warnings }), warnings, "text-warn") : null}
      {lint.stale ? compact ? <History aria-hidden="true" className="size-3 flex-none" /> : <span>{t("editor.lint.outdated", { text: "" }).trim()}</span> : null}
    </>
  );
}

export function LintCounter() {
  const lint = useLint();
  const entries = useEntries(lint);
  const specId = useSpecView((s) => s.specId);
  const instanceId = useEditor((s) => s.buffer?.instanceId ?? null);
  const [open, setOpen] = useState(false);
  const [start, setStart] = useState<"first" | "last">("first");
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const menuId = useId();
  const noteId = useId();
  const compact = useCompact(box, lint.stale ? COMPACT_STALE_WIDTH : COMPACT_WIDTH);
  const place = usePlacement(open, box, panel);

  const checking = lint.loading || (!lint.report && !lint.error);
  const failed = !checking && lint.error !== null;
  const items = [...(failed ? [RETRY] : []), ...entries.map((e) => e.key)];
  const off = (key: string) => entries.some((e) => e.key === key && e.line === null);
  const roving = useRovingFocus({ items, selected: null, orientation: "vertical", followFocus: false, disabled: off });
  const focusEnd = (end: "first" | "last") => {
    const usable = items.filter((i) => !off(i));
    const to = end === "first" ? usable[0] : usable.at(-1);
    if (to) roving.focus(to);
    else panel.current?.focus();
  };
  const close = (refocus: boolean) => {
    setOpen(false);
    if (refocus) button.current?.focus();
  };
  useEffect(() => {
    if (!open) return;
    focusEnd(start);
    const onDown = (e: PointerEvent) => {
      if (e.target instanceof Node && !box.current?.contains(e.target)) setOpen(false);
    };
    document.addEventListener("pointerdown", onDown);
    return () => document.removeEventListener("pointerdown", onDown);
    // Only when it opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  // A new result can take away the item that had the focus: the list keeps it.
  useLayoutEffect(() => {
    if (open && (document.activeElement === null || document.activeElement === document.body)) panel.current?.focus();
  });

  const go = ({ problem, line, here }: Entry) => {
    if (line === null) return;
    const editor = currentEditor();
    close(false);
    if (here && editor) editor.goToLine(line);
    else if (specId !== null) useNavigation.getState().goTo({ specId, instanceId, file: problem.file, line, anchor: null });
  };
  const retry = () => {
    panel.current?.focus();
    if (instanceId !== null) void useProblems.getState().load(instanceId);
  };

  const label = labelOf(lint);
  const group = (title: string, list: readonly Entry[]) =>
    list.length === 0 ? null : (
      <div role="group" aria-label={title} className="flex flex-none flex-col">
        <p role="presentation" aria-hidden="true" className="m-0 px-2.5 pt-2 pb-1 text-[11px] font-semibold tracking-[.06em] text-muted uppercase">
          {title}
        </p>
        {list.map((e) => (
          <button
            key={e.key}
            type="button"
            role="menuitem"
            {...roving.item(e.key)}
            disabled={e.line === null}
            onClick={() => go(e)}
            className="flex w-full min-w-0 items-start gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[12.5px] text-text hover:bg-raise focus-visible:bg-raise disabled:text-muted disabled:hover:bg-transparent"
          >
            <span className="flex h-[1.5em] items-center">
              <SeverityIcon severity={e.problem.severity} />
            </span>
            <span className="min-w-0 flex-1">
              <span className="line-clamp-2 break-words">{problemMessage(e.problem)}</span>
              <span className="block font-code text-xs break-words text-muted">
                {e.line === null
                  ? t("editor.lint.gone", { severity: severityWord(e.problem), file: e.problem.file })
                  : t("editor.lint.place", { severity: severityWord(e.problem), file: e.problem.file, line: e.line })}
              </span>
            </span>
          </button>
        ))}
      </div>
    );

  return (
    <div ref={box} className="relative flex-none">
      <button
        ref={button}
        type="button"
        data-lint-counter=""
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-label={label}
        {...(compact ? tooltipProps(label) : {})}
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
        className={cx("inline-flex h-6 items-center rounded-[var(--radius-sm)] px-1.5 text-[12.5px] whitespace-nowrap text-muted hover:bg-raise aria-expanded:bg-raise", compact ? "gap-1" : "gap-1.5")}
      >
        <Face lint={lint} compact={compact} />
        {compact ? null : <ChevronDown aria-hidden="true" className="size-3 flex-none text-muted" />}
      </button>
      {open ? (
        <div
          ref={panel}
          tabIndex={-1}
          style={place}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.preventDefault();
              e.stopPropagation();
              close(true);
            } else if (e.key === "Tab") close(false);
            else if (e.target === panel.current) {
              // With the focus on the list itself (nothing to choose yet), the arrows enter it.
              const move = rovingMove(e.key, "vertical");
              if (!move) return;
              e.preventDefault();
              focusEnd(move === "next" || move === "first" ? "first" : "last");
            }
          }}
          className="absolute top-[calc(100%+4px)] right-0 z-20 flex max-h-[min(320px,50vh)] w-[360px] max-w-[calc(100vw-32px)] flex-col overflow-y-auto rounded-[var(--radius-md)] border border-line-strong bg-panel p-1 shadow-xl outline-none"
        >
          <div id={noteId} className="flex-none px-2.5 text-[12.5px] text-muted *:my-1.5">
            {checking ? <p>{t("editor.lint.checkingList")}</p> : null}
            {failed && lint.error ? (
              <p>
                <ErrorText error={lint.error} />
              </p>
            ) : null}
            {!checking && !failed && lint.stale ? <p>{t("editor.lint.outdatedNote")}</p> : null}
            {!checking && !failed && lint.report && lint.report.errorCount + lint.report.warningCount === 0 ? <p>{t("problems.none")}</p> : null}
          </div>
          <div id={menuId} role="menu" aria-label={t("problems.title")} aria-describedby={noteId} className="flex flex-none flex-col">
            {failed ? (
              <button
                type="button"
                role="menuitem"
                {...roving.item(RETRY)}
                onClick={retry}
                className="flex items-center gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[12.5px] text-text hover:bg-raise focus-visible:bg-raise"
              >
                <RefreshCw aria-hidden="true" className={cx(ICON, "text-muted")} />
                {t("editor.lint.retry")}
              </button>
            ) : null}
            {group(t("editor.lint.thisFile"), entries.filter((e) => e.here))}
            {group(t("editor.lint.otherFiles"), entries.filter((e) => !e.here))}
          </div>
        </div>
      ) : null}
    </div>
  );
}

const severityWord = (p: Problem) => t(`problems.severity.${p.severity}`);

type BoxRef = React.RefObject<HTMLElement | null>;

/** The line of the editing bar the counter is on, as wide as the center column. */
function lineOf(box: BoxRef): Element | null {
  return box.current?.closest("[data-edit-line]") ?? null;
}

/** Whether the center column is too narrow for the words (LED-04). */
function useCompact(box: BoxRef, limit: number): boolean {
  const [compact, setCompact] = useState(false);
  useLayoutEffect(() => {
    const bar = lineOf(box);
    if (!bar) return;
    const measure = () => setCompact(bar.clientWidth > 0 && bar.clientWidth < limit);
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const watch = new ResizeObserver(measure);
    watch.observe(bar);
    return () => watch.disconnect();
  }, [box, limit]);
  return compact;
}

/** The list hangs from the right end of the counter, moved right when the column is too narrow
 *  for it: it never goes under the sidebar. */
function usePlacement(open: boolean, box: BoxRef, panel: BoxRef): CSSProperties | undefined {
  const [shift, setShift] = useState(0);
  useLayoutEffect(() => {
    const measure = () => {
      const bar = lineOf(box)?.getBoundingClientRect();
      const anchor = box.current?.getBoundingClientRect();
      const width = panel.current?.offsetWidth;
      if (!bar || !anchor || !width) return;
      setShift(Math.max(0, Math.round(bar.left + EDGE - (anchor.right - width))));
    };
    if (!open) return;
    measure();
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, [open, box, panel]);
  return shift > 0 ? { right: -shift } : undefined;
}
