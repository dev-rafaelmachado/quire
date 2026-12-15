import { ChevronDown } from "lucide-react";
import { type KeyboardEvent as ReactKeyboardEvent, useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { SHORT_HEIGHT, useWindowHeight } from "../../app/viewport";
import { t } from "../../lib/i18n";
import type { ResolvedRef } from "../../lib/ipc";
import { Outline } from "../../lib/markdown/Outline";
import { slug } from "../../lib/markdown/pipeline";
import { annotateDoc, usesByKey } from "../references/annotate";
import { ReferencesPanel } from "../references/ReferencesPanel";
import { RefsContext, type RefsValue } from "../references/RefLink";
import { useReferences } from "../references/store";
import { Button, cx, ErrorText } from "../../ui";
import { GatesPanel } from "../logs-view/GatesPanel";
import { LogsError, LogsSkeleton } from "../logs-view/LogsError";
import { LessonsAside, LessonsPanel } from "../logs-view/Lessons";
import { useLogs } from "../logs-view/store";
import { TaskDetailPanel } from "../tasks-view/TaskDetailPanel";
import { TasksPanel } from "../tasks-view/TasksPanel";
import { useTasks } from "../tasks-view/store";
import { TasksLoadError, TasksSkeleton, useTasksSurface } from "../tasks-view/states";
import { EditBar, takeModesFocus, useModesOnly } from "../editor/EditBar";
import { SplitView } from "../editor/SplitView";
import { useEditor } from "../editor/store";
import { confirmLeave, guard } from "../unsaved/store";
import { clearHighlights, highlightTerms } from "../search/highlight";
import { useSearch } from "../search/store";
import { DiskNotice } from "../conflict/DiskNotice";
import { GoneNotice } from "../conflict/GoneNotice";
import { OrphanNotice } from "../conflict/OrphanNotice";
import { useActiveSection } from "./activeSection";
import { FileView } from "./FileView";
import { displayed } from "./labels";
import { SpecHeader } from "../spec-status/SpecHeader";
import { useSpecStatusUpdates } from "../spec-status/store";
import { MissingFile } from "./MissingFile";
import { isMissing, OTHERS, registerScroller, useSpecView } from "./store";
import { TabBoundary } from "./TabBoundary";
import { Tabs } from "./Tabs";
import { OthersBar } from "./OthersBar";
import { AccessLive, ExternalLinkPanel } from "./ExternalLinkPanel";
import { ProblemsPanel } from "../problems/ProblemsPanel";
import { useProblems } from "../problems/store";
import { HistoryView } from "../history/HistoryView";
import { useHistory } from "../history/store";
import { CompareView } from "../history/CompareView";
import { useCompare } from "../history/compare";
import { scrollWithin } from "./scrollWithin";
import { SeenBar } from "../seen/SeenBar";
import { SeenMarker } from "../seen/marker";
import { useSeen } from "../seen/store";
import { ChangedBar, ChangesView, useChangedFiles } from "../seen/Changed";
import { useChanged } from "../seen/changes";

const NO_REFS: ResolvedRef[] = [];

/** The open "Estado e ações" panel of a short window (below 450 CSS px): at most half of the
 *  spec column, scrolling on its own past that (T23). */
export const CONTROLS_PANEL = "max-h-[50%] flex-none overflow-y-auto overscroll-contain";

/** Center column: the open spec, and the live region that outlives each of its screens. */
export function SpecView() {
  return (
    <>
      <AccessLive />
      <SpecColumn />
    </>
  );
}

/** The rendered file of the open spec. */
function SpecColumn() {
  const detail = useSpecView((s) => s.detail);
  const tab = useSpecView((s) => s.tab);
  const historyOpen = useHistory((s) => s.open);
  const compareOpen = useCompare((s) => s.open);
  const changesOpen = useChanged((s) => s.view !== null);
  const shownInstance = detail ? displayed(detail)?.id : undefined;
  // Another tab, copy or spec leaves the history; its running git calls are cancelled (HIS-06).
  useEffect(() => {
    if (useHistory.getState().open) useHistory.getState().close();
    if (useCompare.getState().open) useCompare.getState().close();
    if (useChanged.getState().view) useChanged.getState().close();
  }, [tab, shownInstance]);
  // The copy on screen: a file of it that the mark leaves keeps its "alterada" until another copy.
  useEffect(() => {
    useChanged.getState().setReading(shownInstance ?? null);
  }, [shownInstance]);
  const changedTabs = useChangedFiles(shownInstance);
  // The status strip follows the copy on screen and every re-read of it (BAR-01, BAR-02).
  useSpecStatusUpdates();
  // The "seen" notices and the pair belong to the spec copy they came from (SEEN-01).
  const seenKey = `${detail?.spec.id ?? ""}\u0000${shownInstance ?? ""}`;
  useEffect(() => {
    useSeen.getState().reset();
  }, [seenKey]);
  const counts = useSpecView((s) => s.counts);
  const selectTab = useSpecView((s) => s.selectTab);
  const doc = useSpecView((s) => s.doc);
  const content = useSpecView((s) => s.content);
  const collapsed = useSpecView((s) => s.collapsed);
  const toggle = useSpecView((s) => s.toggle);
  const active = useSpecView((s) => s.active);
  const setActive = useSpecView((s) => s.setActive);
  const scrollRequest = useSpecView((s) => s.scrollRequest);
  const error = useSpecView((s) => s.error);
  const navigate = useSpecView((s) => s.navigate);
  const file = useSpecView((s) => s.file);
  // A link out of the worktree or a broken one (C4b): its panel says where it leads; what is
  // shown below follows the choice made for that destination (SCU-01).
  const link = useSpecView((s) => s.link);
  const linkOpen = link !== null && link.access !== null && link.access !== undefined;
  const scroller = useRef<HTMLDivElement>(null);
  const mode = useEditor((s) => s.mode);
  const buffer = useEditor((s) => s.buffer);
  const dirty = useEditor((s) => s.dirty);
  const unsaved = dirty && buffer ? buffer.name : null;

  // Active section of the outline, from the first render on (VIW-05, DEB-14).
  const outline = useSpecView((s) => s.outline);
  const onActive = useCallback(
    (id: string | null) => {
      if (id !== useSpecView.getState().active) setActive(id);
    },
    [setActive],
  );
  useActiveSection(scroller, outline, onActive, [doc, collapsed]);

  // A request from the outline, a search or a reference scrolls once, to the heading it named.
  // The active section the scroll then reports must not scroll again: it used to pull the
  // column back to the heading that was at the top before the click.
  const handledScroll = useRef(0);
  useEffect(() => {
    const el = scroller.current;
    const target = active ? document.getElementById(active) : null;
    if (!scrollRequest || scrollRequest === handledScroll.current || !el || !target) return;
    handledScroll.current = scrollRequest;
    scrollWithin(el, target, "start");
    useSpecView.getState().landed(el.scrollTop);
  }, [scrollRequest, active]);

  // The reading column takes the focus when a spec or tab opens, so PageDown, Home, End and
  // Space scroll it and not the window (RL-08). A field being typed in keeps its focus.
  // Once per spec and tab: a live reload of the same file does not take the focus back. A tab
  // reached with the arrows keeps the focus, so the next arrow still moves along (KBD-01).
  const specId = detail?.spec.id;
  const focused = useRef<string | null>(null);
  useEffect(() => {
    const el = scroller.current;
    const key = `${specId ?? ""}\u0000${tab ?? ""}`;
    if (!el || content === null || focused.current === key) return;
    focused.current = key;
    const now = document.activeElement;
    if (now instanceof HTMLElement && now !== document.body && (now.isContentEditable || now.matches("input, textarea, select") || now.closest("[role=dialog], [role=tablist]"))) return;
    el.focus({ preventScroll: true });
  }, [specId, tab, content]);

  // Navigation registers where the reader is (REF-07).
  useEffect(() => {
    registerScroller(scroller.current);
    return () => registerScroller(null);
  });

  // References of the open Markdown file, resolved by the index (REF-04, REF-08).
  const refsInstance = detail ? displayed(detail)?.id : undefined;
  useEffect(() => {
    if (refsInstance !== undefined && file !== null && content?.kind === "markdown" && link === null) void useReferences.getState().load(refsInstance, file);
  }, [refsInstance, file, content, link]);
  const refs = useReferences((s) => (s.instanceId === refsInstance && s.file === file ? s.refs : NO_REFS));
  const shownDoc = useMemo(() => (doc && refs.length > 0 ? annotateDoc(doc, refs) : doc), [doc, refs]);
  const refsValue = useMemo<RefsValue>(
    () => ({
      byKey: usesByKey(refs),
      follow: (r) => useReferences.getState().follow(r),
      showUses: (key) => void useReferences.getState().showUses("requirement", key),
    }),
    [refs],
  );

  // A followed reference or a remembered place: the line (highlighted), the heading of an
  // anchor or the scroll position, once the file is on screen (REF-04, REF-07).
  const flashLine = useSpecView((s) => s.flashLine);
  const anchor = useSpecView((s) => s.anchor);
  const scrollTo = useSpecView((s) => s.scrollTo);
  useEffect(() => {
    const el = scroller.current;
    if (!el || !shownDoc) return;
    if (flashLine === null && anchor === null && scrollTo === null) return;
    // In Editar and Dividir this column is only there until the file's editor loads, and the line
    // is for the editor (LED-04). A file that cannot be edited goes back to Ler, and lands here.
    if (flashLine !== null && mode !== "read") return;
    useSpecView.getState().requestPosition({});
    if (scrollTo !== null) el.scrollTop = scrollTo;
    if (anchor !== null) {
      const id = `h-${slug(anchor)}`;
      if (document.getElementById(id)) navigate(id);
    }
    if (flashLine !== null) {
      const nodes = [...el.querySelectorAll<HTMLElement>(".md [data-src]")];
      const exact = nodes.filter((n) => Number(n.dataset["src"]) === flashLine);
      const target = exact.at(-1) ?? nodes.filter((n) => Number(n.dataset["src"]) <= flashLine).at(-1);
      if (!target) return;
      const heading = target.closest("section")?.querySelector<HTMLElement>(".md-heading[id]");
      if (heading?.id) navigate(heading.id);
      else useSpecView.setState({ jump: null });
      requestAnimationFrame(() => {
        scrollWithin(el, target, "center");
        useSpecView.getState().landed(el.scrollTop);
        target.classList.add("ref-flash");
        window.setTimeout(() => target.classList.remove("ref-flash"), 1600);
      });
    }
  }, [shownDoc, flashLine, anchor, scrollTo, scrollRequest, navigate, mode]);

  // A search result: scroll to its section and highlight the terms (SRC-06).
  const pendingLine = useSpecView((s) => s.pendingLine);
  const terms = useSearch((s) => s.terms);
  useEffect(() => {
    const el = scroller.current;
    if (!el || !doc) return;
    if (terms.length > 0) highlightTerms(el, terms);
    if (pendingLine === null) return;
    const target = [...el.querySelectorAll<HTMLElement>(".md [data-line]")]
      .filter((n) => Number(n.dataset["line"]) <= pendingLine)
      .at(-1);
    const heading = target?.closest("section")?.querySelector<HTMLElement>(".md-heading[id]") ?? (target?.matches(".md-heading[id]") ? target : null);
    useSpecView.getState().requestLine(null);
    if (heading?.id) navigate(heading.id);
    else if (target) scrollWithin(el, target, "start");
  }, [doc, pendingLine, terms, navigate]);
  useEffect(() => () => clearHighlights(), []);

  // The editor follows the file of the center column (its buffer, lock and base).
  const editorInstance = detail ? displayed(detail)?.id : undefined;
  useEffect(() => {
    const editor = useEditor.getState();
    if (editorInstance === undefined || file === null) editor.clear();
    else void editor.load(editorInstance, file);
  }, [editorInstance, file]);

  // Ctrl+S saves in Editar and Dividir (EDT-05); in Ler it does nothing.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== "s") return;
      e.preventDefault();
      if (useEditor.getState().mode !== "read") void useEditor.getState().save();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const tasksView = useTasks((s) => s.view);
  const loadTasks = useTasks((s) => s.load);
  const instanceId = detail ? displayed(detail)?.id : undefined;
  const onTasks = tab === "tasks.md";
  const tasksSurface = useTasksSurface(instanceId);
  useEffect(() => {
    if (onTasks && instanceId !== undefined) void loadTasks(instanceId);
  }, [onTasks, instanceId, loadTasks]);

  const logsGates = useLogs((s) => s.gates);
  const logsLessons = useLogs((s) => s.lessons);
  const loadLogs = useLogs((s) => s.load);
  const logsMine = useLogs((s) => instanceId !== undefined && s.instanceId === instanceId);
  const logsLoading = useLogs((s) => s.loading);
  const logsError = useLogs((s) => (tab === "gates.jsonl" ? s.gatesError : tab === "lessons.jsonl" ? s.lessonsError : null));
  const retryLogs = useLogs((s) => s.retry);
  const onLogs = tab === "gates.jsonl" || tab === "lessons.jsonl";
  const hasGates = detail?.tabs.includes("gates.jsonl") ?? false;
  const hasLessons = detail?.tabs.includes("lessons.jsonl") ?? false;
  useEffect(() => {
    if (onLogs && instanceId !== undefined) void loadLogs(instanceId, { gates: hasGates, lessons: hasLessons });
  }, [onLogs, instanceId, hasGates, hasLessons, loadLogs]);

  // A render error stays in the tab that failed (see TabBoundary); a new tab starts clean.
  const boundaryKey = `${instanceId ?? ""}\u0000${tab ?? ""}\u0000${file ?? ""}`;
  const reload = useCallback(() => void useSpecView.getState().refresh(), []);
  const orphans = detail && instanceId !== undefined ? <OrphanNotice instanceId={instanceId} version={detail} /> : null;
  const editing = mode !== "read" && buffer !== null && buffer.name === file && buffer.locked === null && buffer.format !== null;

  // Reserve room for the file at high zoom by keeping one disclosure next to the tabs (T31).
  // Use the viewport's CSS height, already adjusted for zoom, and keep the reader in place.
  const height = useWindowHeight();
  const compact = height < 450;
  // In a short window that still shows the strip (960x700 at 150%), Ler / Editar / Dividir go
  // next to the tabs instead of taking a line of their own (T16 review).
  const modesOnly = useModesOnly();
  const modesInTabs = (withModes: boolean) => withModes && !!detail && modesOnly && !compact && height < SHORT_HEIGHT;
  const controlsId = useId();
  const controls = useRef<HTMLDivElement>(null);
  const controlsButton = useRef<HTMLButtonElement>(null);
  const buttonFocused = useRef(false);
  const [controlsOpen, setControlsOpen] = useState(false);
  const [controlsFocused, setControlsFocused] = useState(false);
  const expanded = controlsOpen || controlsFocused;
  const closeControls = () => {
    controlsButton.current?.focus({ preventScroll: true });
    setControlsFocused(false);
    setControlsOpen(false);
  };
  const escapeControls = (event: ReactKeyboardEvent) => {
    if (!compact || !expanded || event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    closeControls();
  };
  const focusModes = useRef(false);
  useLayoutEffect(() => {
    // A resize must not hide an action that already has focus.
    if (compact && controlsFocused) setControlsOpen(true);
    // Ler / Editar / Dividir left the tab row for the closed disclosure with the focus: open it.
    if (compact && takeModesFocus()) {
      focusModes.current = true;
      setControlsOpen(true);
    }
    // The disclosure disappears on resize; move its focus to the selected file tab.
    if (compact || !buttonFocused.current) return;
    buttonFocused.current = false;
    controls.current?.closest("main")?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.focus({ preventScroll: true });
  }, [compact, controlsFocused]);
  useLayoutEffect(() => {
    if (!expanded || !focusModes.current) return;
    focusModes.current = false;
    controls.current?.querySelector<HTMLElement>('[role="radio"][tabindex="0"]')?.focus({ preventScroll: true });
  }, [expanded]);
  const endControl =
    compact && !editing && !changesOpen && !compareOpen && !historyOpen ? (
      <Button
        ref={controlsButton}
        variant="ghost"
        data-spec-controls-toggle
        aria-controls={controlsId}
        aria-expanded={expanded}
        className="gap-1 whitespace-nowrap aria-expanded:bg-raise"
        onFocus={() => {
          buttonFocused.current = true;
        }}
        onBlur={() => {
          buttonFocused.current = false;
        }}
        onClick={() => (expanded ? closeControls() : setControlsOpen(true))}
        onKeyDown={escapeControls}
      >
        {t("statusStrip.disclosure")}
        <ChevronDown aria-hidden="true" className={cx("size-3.5 flex-none", expanded && "rotate-180")} />
      </Button>
    ) : null;
  const tabsWith = (withModes: boolean) =>
    detail ? (
      <Tabs
        detail={detail}
        counts={counts}
        tab={tab}
        unsaved={unsaved}
        changed={changedTabs}
        endControl={modesInTabs(withModes) ? <EditBar inline /> : endControl}
        onSelect={(next) => confirmLeave(() => selectTab(next))}
      />
    ) : null;
  const tabs = tabsWith(false);
  // Under "Estado e ações" the panel scrolls on its own and takes at most half of the column, so
  // every control stays reachable and the document keeps the other half (T23: at 960x700 in 200%
  // the strip and an open metadata line left the document 21 px and could push it out of view).
  const readControls = (withModes = false) => (
    <div
      id={controlsId}
      ref={controls}
      hidden={compact && !expanded}
      data-controls-scroll={compact || undefined}
      className={compact ? CONTROLS_PANEL : "flex-none"}
      onFocusCapture={() => setControlsFocused(true)}
      onBlurCapture={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) setControlsFocused(false);
      }}
      onKeyDown={escapeControls}
    >
      {withModes && !modesInTabs(withModes) ? <EditBar /> : null}
      {detail ? <SpecHeader detail={detail} /> : null}
    </div>
  );
  if (detail && editing && file !== null) {
    return (
      <>
        {tabs}
        {orphans}
        {link ? <ExternalLinkPanel compact /> : null}
        <EditBar />
        <GoneNotice />
        <DiskNotice />
        <div role="tabpanel" className="min-h-0 flex-1">
          <TabBoundary resetKey={boundaryKey} name={file} text={buffer.savedText} onReload={reload}>
            <SplitView key={`${buffer.instanceId}\u0000${file}`} name={file} header={detail.headerFiles.includes(file)} preview={mode === "split"} />
          </TabBoundary>
        </div>
      </>
    );
  }

  if (detail && changesOpen) {
    return (
      <>
        {tabs}
        <ChangesView />
      </>
    );
  }

  if (detail && compareOpen) {
    return (
      <>
        {tabs}
        <CompareView />
      </>
    );
  }

  if (detail && historyOpen) {
    return (
      <>
        {tabs}
        <HistoryView />
      </>
    );
  }

  if (detail && isMissing(detail, tab) && tab !== null && instanceId !== undefined) {
    return (
      <>
        {tabs}
        {orphans}
        {readControls()}
        <div role="tabpanel" className="min-h-0 flex-1 overflow-y-auto">
          <MissingFile key={`${instanceId}\u0000${tab}`} instanceId={instanceId} name={tab} />
        </div>
      </>
    );
  }

  if (detail && onLogs && (!logsMine || logsLoading)) {
    // The file on its way: a skeleton with its shape, not the raw JSONL (UX-09, TSK-06).
    return (
      <>
        {tabs}
        {readControls()}
        <div role="tabpanel" className="flex min-h-0 flex-1 flex-col">
          <LogsSkeleton file={tab ?? ""} />
        </div>
      </>
    );
  }

  if (detail && onLogs && logsError && !(tab === "gates.jsonl" ? logsGates : logsLessons)) {
    // A file that exists but cannot be read is not "no gate recorded" (GAT-05).
    return (
      <>
        {tabs}
        {readControls()}
        <div role="tabpanel" className="min-h-0 flex-1 overflow-y-auto px-6 py-4">
          <LogsError file={tab ?? ""} error={logsError} onRetry={() => void retryLogs()} />
        </div>
      </>
    );
  }

  if (detail && onLogs && (tab === "gates.jsonl" ? logsGates : logsLessons)) {
    return (
      <>
        {tabs}
        {readControls()}
        <div role="tabpanel" className="flex min-h-0 flex-1 flex-col">
          <TabBoundary resetKey={boundaryKey} name={tab ?? ""} text={content?.text} onReload={reload}>
            {tab === "gates.jsonl" && logsGates ? <GatesPanel gates={logsGates} /> : null}
            {tab === "lessons.jsonl" && logsLessons ? <LessonsPanel lessons={logsLessons} /> : null}
          </TabBoundary>
        </div>
      </>
    );
  }

  if (detail && onTasks && tasksSurface === "loading") {
    // The tasks on their way: a skeleton with their shape, not the raw markdown that the phases
    // would replace a moment later (UX-09, TSK-06).
    return (
      <>
        {tabs}
        {orphans}
        {readControls()}
        <div role="tabpanel" className="flex min-h-0 flex-1 flex-col">
          <TasksSkeleton />
        </div>
      </>
    );
  }

  if (detail && onTasks && tasksSurface === "structured" && tasksView) {
    return (
      <>
        {tabsWith(true)}
        {orphans}
        {readControls(true)}
        <SeenBar instanceId={instanceId} file={file} />
        <ChangedBar instanceId={instanceId} file={file} />
        <SeenMarker instanceId={instanceId} name={content?.name === file ? file : null} fingerprint={content?.fingerprint ?? null} />
        <div role="tabpanel" className="flex min-h-0 flex-1 flex-col">
          <TabBoundary resetKey={boundaryKey} name="tasks.md" text={content?.text} onReload={reload}>
            <TasksPanel view={tasksView} />
          </TabBoundary>
        </div>
      </>
    );
  }

  const withModes = file !== null && (link === null || linkOpen);
  return (
    <>
      {tabsWith(withModes)}
      {orphans}
      {tab === OTHERS ? <OthersBar /> : null}
      {link ? <ExternalLinkPanel /> : null}
      {detail || file !== null ? readControls(withModes) : null}
      {/* "Seen" marks are for files of the spec: nothing about a file out of the worktree is kept. */}
      {detail && link === null ? <SeenBar instanceId={instanceId} file={file} /> : null}
      {detail && link === null ? <ChangedBar instanceId={instanceId} file={file} /> : null}
      {/* The phases could not be read: say so above the markdown, which still works. */}
      {detail && onTasks && tasksSurface === "error" ? <TasksLoadError /> : null}
      {detail && content && link === null ? <SeenMarker instanceId={instanceId} name={content.name === file ? file : null} fingerprint={content.fingerprint} /> : null}
      <div ref={scroller} role="tabpanel" tabIndex={-1} className="min-h-0 flex-1 overflow-y-auto focus-visible:outline-none">
        {/* Centered with the guide's maximum widths, so an ultrawide window keeps a readable line
            (LAY-06): 960 px for code and plain text, the reading width of .md for Markdown. */}
        <div data-reading className={cx("mx-auto w-full max-w-[1040px] px-10 pb-24 [&_.md]:mx-auto", compact ? "pt-5" : "pt-9")}>
          {error ? (
            <p role="alert" className="m-0 text-warn">
              <ErrorText error={error} />
            </p>
          ) : null}
          {content ? (
            <TabBoundary resetKey={boundaryKey} name={content.name} text={content.text} onReload={reload} inColumn>
              <RefsContext.Provider value={refsValue}>
                <FileView content={content} doc={shownDoc} collapsed={collapsed} onToggle={toggle} />
              </RefsContext.Provider>
            </TabBoundary>
          ) : null}
          {/* "outros" with its files listed above and none open yet (the files came in after the
              tab was selected): the area below the chips is not left blank. */}
          {detail && tab === OTHERS && file === null && !error && detail.others.length + detail.excluded.length > 0 ? (
            <p data-others-none-open className="m-0 text-muted">
              {t("specView.othersNoneOpen")}
            </p>
          ) : null}
          {detail && detail.tabs.length === 0 && detail.others.length === 0 && detail.excluded.length === 0 ? (
            <p className="m-0 text-muted">{t("specView.noFiles")}</p>
          ) : null}
        </div>
      </div>
    </>
  );
}

/** Which right column the open tab uses (design README: 248-320 px, contextual). */
export function useRightColumn(): { kind: "tasks" | "lessons" | "outline" | "references" | "problems" | null; width: 248 | 320 } {
  const tab = useSpecView((s) => s.tab);
  const panel = useReferences((s) => s.panel !== null);
  const problems = useProblems((s) => s.open);
  const history = useHistory((s) => s.open);
  const comparing = useCompare((s) => s.open);
  const changes = useChanged((s) => s.view !== null);
  const hasOutline = useSpecView((s) => s.outline.length > 0);
  const instanceId = useSpecView((s) => (s.detail ? displayed(s.detail)?.id : undefined));
  const surface = useTasksSurface(instanceId);
  const tasksColumn = surface === "structured" || surface === "loading";
  const lessons = useLogs((s) => s.lessons);
  // Editar and Dividir use the whole width; the outline navigates the Ler view.
  const editing = useEditor((s) => s.mode !== "read" && s.buffer !== null && s.buffer.locked === null);
  if (editing || history || comparing || changes) return { kind: null, width: 248 };
  if (panel) return { kind: "references", width: 320 };
  if (problems) return { kind: "problems", width: 320 };
  if (tab === "tasks.md") return { kind: tasksColumn ? "tasks" : hasOutline ? "outline" : null, width: tasksColumn ? 320 : 248 };
  if (tab === "gates.jsonl") return { kind: lessons ? "lessons" : null, width: 320 };
  if (tab === "lessons.jsonl") return { kind: null, width: 248 };
  return { kind: hasOutline ? "outline" : null, width: 248 };
}

/** Drops what the reader asked to see in the right column (problems, references). Its panel over
 *  the content has a single close button (LZO-04): closing it leaves the file's own column, so the
 *  outline is there the next time. */
export function closeAsked(): void {
  useProblems.getState().setOpen(false);
  useReferences.getState().closePanel();
}

/** Right column: task detail, lessons beside the gates, or the outline of the file. */
export function SpecRight() {
  const { kind } = useRightColumn();
  const key = useSpecView((s) => `${s.specId ?? ""}\u0000${s.tab ?? ""}`);
  return (
    <TabBoundary resetKey={`${key}\u0000${kind ?? ""}`} name={kind ?? ""} compact>
      <RightColumn kind={kind} />
    </TabBoundary>
  );
}

function RightColumn({ kind }: { kind: ReturnType<typeof useRightColumn>["kind"] }) {
  const lessons = useLogs((s) => s.lessons);
  const selectTab = useSpecView((s) => s.selectTab);
  if (kind === "references") return <ReferencesPanel />;
  if (kind === "problems") return <ProblemsPanel />;
  if (kind === "tasks") return <TaskDetailPanel />;
  if (kind === "lessons" && lessons) return <LessonsAside lessons={lessons} onOpen={() => guard(() => selectTab("lessons.jsonl"))} />;
  return <SpecOutline />;
}

/** Right column: outline of the file. */
export function SpecOutline() {
  const entries = useSpecView((s) => s.outline);
  const active = useSpecView((s) => s.active);
  const navigate = useSpecView((s) => s.navigate);
  if (entries.length === 0) return null;
  return <Outline entries={entries} active={active} onNavigate={navigate} />;
}
