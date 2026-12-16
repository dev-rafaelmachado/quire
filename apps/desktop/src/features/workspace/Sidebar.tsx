import { AlertTriangle, ChevronDown, ChevronRight, Folder, GitBranch, Inbox, Layers, Search, Settings, Sparkles, X } from "lucide-react";
import { type FocusEvent as ReactFocusEvent, useId, useLayoutEffect, useRef, useState } from "react";
import { useWindowHeight } from "../../app/viewport";
import { t } from "../../lib/i18n";
import type { ProjectSummary, SpecSummary } from "../../lib/ipc";
import { Button, cx, IconButton, ProgressBar, Segmented, tooltipProps, type BarTone, type SegmentOption } from "../../ui";
import { type ItemProps, useRovingFocus } from "../../ui/roving";
import { focusAfterRemoval, listEntries, type ListEntry, projectItem, specItem } from "./keyboard";
import { filterProjects, specState, specTitle, type SpecState, type StatusFilter } from "./model";
import { ScanFooter } from "./ScanFooter";
import { guard } from "../unsaved/store";
import { specsUnknown, useWorkspace } from "./store";
import { ProblemBadge, useProblemsLabel } from "../problems/ProblemsPanel";
import { SpecChanged } from "../seen/Changed";
import { remember } from "../navigation/store";
import { scrollWithin } from "../spec-view/scrollWithin";
import { goHome, HOME_SHORTCUT, useQueueShowing } from "../queue/home";

/** Below this window height (CSS px of `innerHeight`, already zoomed), the sidebar scrolls as a
 *  whole, the list in the flow of the filters, instead of the list alone: the drawer at 200% in a
 *  960x700 window (350 px) left the list ~10 px under the fixed parts (T31). 500 px keeps about
 *  four rows of list under the filters and the scan footer in the drawer; the docked sidebar
 *  (no close bar) has 36 px more. */
export const SHORT_SIDEBAR = 500;

const STATE_LABEL = {
  complete: "specState.complete",
  inProgress: "specState.inProgress",
  pending: "specState.pending",
  noTasks: "specState.noTasks",
} as const;
const STATE_TEXT: Record<SpecState, string> = {
  complete: "text-ok",
  inProgress: "text-acc",
  pending: "text-faint",
  noTasks: "text-faint",
};
const STATE_BAR: Record<SpecState, BarTone> = { complete: "ok", inProgress: "acc", pending: "faint", noTasks: "faint" };

/** Props the list gives each of its items: the roving tab stop and the keys (KSB-01). */
type ListItemProps = Omit<ItemProps, "onFocus"> & {
  onFocus: (e: ReactFocusEvent<HTMLElement>) => void;
  onBlur: (e: ReactFocusEvent<HTMLElement>) => void;
};

function SpecRow({ spec, selected, highlighted, onSelect, item }: { spec: SpecSummary; selected: boolean; highlighted: boolean; onSelect: () => void; item: ListItemProps }) {
  const id = useId();
  const state = specState(spec);
  const progress = spec.instances[spec.defaultIndex]?.progress ?? null;
  const key = spec.issueKey ?? spec.folder;
  const title = specTitle(spec);
  const stateText = t(STATE_LABEL[state]);
  // The name says key, title and state (KSB-04); the rest of the row is its description.
  const name = title !== key ? t("sidebar.specName", { key, title, state: stateText }) : t("sidebar.specNameBare", { key, state: stateText });
  const instanceId = spec.instances[spec.defaultIndex]?.id;
  const problems = useProblemsLabel(instanceId);
  const details = [
    problems,
    progress ? t("progress.label", { n: progress[1], done: progress[0], total: progress[1] }) : null,
    spec.versionsBadge ? t("sidebar.versions", { n: spec.versionsBadge }) : null,
  ].filter((d): d is string => d !== null);
  return (
    <button
      type="button"
      {...item}
      data-sidebar-item
      aria-label={name}
      aria-describedby={`${id}-details ${id}-changed`}
      aria-current={selected ? "true" : undefined}
      onClick={onSelect}
      className={cx(
        "flex w-full flex-col gap-[5px] border-l-2 py-2 pr-3 pl-[34px] text-left focus-visible:-outline-offset-2",
        highlighted ? "border-acc" : "border-transparent",
        selected ? "bg-raise" : highlighted ? "bg-acc-bg/40 hover:bg-panel" : "hover:bg-panel",
      )}
    >
      <span id={`${id}-details`} className="sr-only">
        {details.join(", ")}
      </span>
      <span className="flex w-full items-center gap-2">
        <span className={cx("font-code text-xs", selected ? "text-acc" : "text-muted")}>{key}</span>
        {spec.issueKey ? (
          <span className={cx("min-w-0 flex-1 truncate", selected ? "font-semibold" : "font-medium")}>{title}</span>
        ) : (
          <span className="flex-1" />
        )}
        <ProblemBadge instanceId={instanceId} />
        {spec.versionsBadge ? (
          <span className="flex items-center gap-[3px] text-xs text-faint" aria-hidden="true">
            <Layers aria-hidden="true" className="size-3" />
            <span>{spec.versionsBadge}</span>
          </span>
        ) : null}
      </span>
      <span className="flex items-center gap-2">
        <span className={cx("w-[84px] whitespace-nowrap text-xs", STATE_TEXT[state])}>{stateText}</span>
        {progress ? (
          <>
            <ProgressBar
              done={progress[0]}
              total={progress[1]}
              tone={STATE_BAR[state]}
              label={t("progress.label", { n: progress[1], done: progress[0], total: progress[1] })}
            />
            <span className="font-code text-xs text-faint" aria-hidden="true">
              {progress[0]}/{progress[1]}
            </span>
          </>
        ) : null}
      </span>
      <span id={`${id}-changed`} className="contents">
        <SpecChanged instanceIds={spec.instances.map((i) => i.id)} />
      </span>
    </button>
  );
}

/** Opens a spec from the sidebar: like the palette, where the reader was (the queue, another
 *  spec) is a step back of the history (REF-07, QUE-02). */
function openSpec(specId: number) {
  guard(() => {
    if (specId !== useWorkspace.getState().selectedSpecId) remember();
    useWorkspace.getState().select(specId);
  });
}

function ProjectGroup({ project, item }: { project: ProjectSummary; item: (id: string) => ListItemProps }) {
  const collapsed = useWorkspace((s) => Boolean(s.collapsed[project.key]));
  const toggle = useWorkspace((s) => s.toggleProject);
  const selectedSpecId = useWorkspace((s) => s.selectedSpecId);
  const highlight = useWorkspace((s) => s.highlight);
  const name = project.alias ?? project.name;
  const gitWarning = project.gitWarning ? t("sidebar.gitWarning", { message: project.gitWarning }) : undefined;
  return (
    <div role="group" aria-label={name}>
      <button
        type="button"
        {...item(projectItem(project))}
        data-sidebar-item
        aria-expanded={!collapsed}
        aria-label={collapsed ? t("sidebar.expand", { name }) : t("sidebar.collapse", { name })}
        onClick={() => toggle(project.key)}
        className="flex h-8 w-full items-center gap-2 px-3 text-[13px] font-semibold hover:bg-panel focus-visible:-outline-offset-2"
      >
        {collapsed ? (
          <ChevronRight aria-hidden="true" className="size-3.5 text-faint" />
        ) : (
          <ChevronDown aria-hidden="true" className="size-3.5 text-faint" />
        )}
        <Folder aria-hidden="true" className="size-4 text-muted" />
        <span className="min-w-0 flex-1 truncate text-left" aria-hidden="true">
          {name}
        </span>
        {project.gitWarning ? (
          <span role="img" aria-label={gitWarning} {...tooltipProps(gitWarning)} className="inline-flex">
            <AlertTriangle aria-hidden="true" className="size-3.5 text-warn" />
          </span>
        ) : null}
        <span className="text-[11px] font-medium text-faint" aria-hidden="true">
          {project.specs.length}
        </span>
      </button>
      {!collapsed && project.suggestedPreset ? <PresetSuggestion project={project} preset={project.suggestedPreset} /> : null}
      {collapsed
        ? null
        : project.specs.map((spec) => (
            <SpecRow
              key={spec.id}
              spec={spec}
              selected={spec.id === selectedSpecId}
              highlighted={highlight?.specIds.includes(spec.id) ?? false}
              onSelect={() => openSpec(spec.id)}
              item={item(specItem(spec))}
            />
          ))}
    </div>
  );
}

/** The preset the index recognized from the folders (PST-01), with an explicit action that
 *  writes it (DEB-03). Dismissing lasts for the session; nothing is written without the click. */
function PresetSuggestion({ project, preset }: { project: ProjectSummary; preset: string }) {
  const dismissed = useWorkspace((s) => Boolean(s.dismissedSuggestions[project.id]));
  const dismiss = useWorkspace((s) => s.dismissSuggestion);
  const apply = useWorkspace((s) => s.applyPreset);
  const editable = useWorkspace((s) => s.config?.editable ?? false);
  const [busy, setBusy] = useState(false);
  if (dismissed) return null;
  return (
    <div role="status" className="mx-3 mb-1 flex items-center gap-2 rounded-[var(--radius-md)] bg-acc-bg px-2.5 py-1.5 text-xs text-acc">
      <Sparkles aria-hidden="true" className="size-3.5 flex-none" />
      <span className="min-w-0 flex-1">{t("sidebar.suggestPreset", { preset })}</span>
      <button
        type="button"
        disabled={!editable || busy}
        onClick={() => {
          setBusy(true);
          void apply(project.name, preset).finally(() => setBusy(false));
        }}
        className="flex-none rounded-[5px] px-1.5 py-0.5 font-medium underline decoration-dotted hover:bg-acc/15 disabled:text-line-strong"
      >
        {t("sidebar.usePreset", { preset })}
      </button>
      <IconButton label={t("sidebar.dismissSuggestion")} icon={<X className="size-3.5" />} onClick={() => dismiss(project.id)} tip={t("sidebar.dismissSuggestion")} className="size-6 text-acc" />
    </div>
  );
}

function HighlightBar({ count, query }: { count: number; query: string }) {
  const setHighlight = useWorkspace((s) => s.setHighlight);
  return (
    <div role="status" className="mx-3 mt-1 flex items-center gap-2 rounded-[var(--radius-md)] bg-acc-bg px-2.5 py-1.5 text-xs text-acc" {...tooltipProps(query)}>
      <GitBranch aria-hidden="true" className="size-3.5 flex-none" />
      <span className="flex-1">{t("cli.highlight", { n: count })}</span>
      <IconButton label={t("cli.clearHighlight")} icon={<X className="size-3.5" />} onClick={() => setHighlight(null)} tip={t("cli.clearHighlight")} className="size-6 text-acc" />
    </div>
  );
}

/** "Precisa de mim", fixed above the projects: the way back to the queue from any spec, also in
 *  the drawer of a narrow window. Selected while the queue is on screen. */
function QueueEntry() {
  const showing = useQueueShowing();
  const label = t("queue.title");
  return (
    <div className="border-b border-line px-2 py-2">
      <button
        type="button"
        data-queue-entry
        aria-current={showing ? "page" : undefined}
        aria-keyshortcuts={HOME_SHORTCUT.aria}
        onClick={goHome}
        {...tooltipProps(t("layout.withShortcut", { label, keys: HOME_SHORTCUT.keys }))}
        className={cx(
          "flex h-8 w-full items-center gap-2 rounded-[var(--radius-md)] border-l-2 px-2.5 text-left text-[13px]",
          showing ? "border-acc bg-raise font-semibold text-text" : "border-transparent font-medium text-muted hover:bg-panel hover:text-text",
        )}
      >
        <Inbox aria-hidden="true" className={cx("size-4 flex-none", showing ? "text-acc" : "text-faint")} />
        <span className="min-w-0 flex-1 truncate">{label}</span>
      </button>
    </div>
  );
}

/** What the list remembers of the item that has the focus, to put it back when the watcher
 *  removes that item (KSB-02). `node` is the element that had it. */
interface Focused {
  id: string;
  node: HTMLElement;
}

const EMPTY_CONTROL = "empty";

/** The projects and their specs as one keyboard list (B4b): a single tab stop, ↑/↓ through
 *  headers and specs, ←/→ to collapse and expand, Enter to open, Home and End. Every key is read
 *  on the items themselves, so nothing fires while typing in the filter or the editor. */
function SpecList({ visible, onClearFilter, short }: { visible: ProjectSummary[]; onClearFilter: () => void; short: boolean }) {
  const projects = useWorkspace((s) => s.projects);
  const loaded = useWorkspace((s) => s.loaded);
  const unknown = useWorkspace(specsUnknown);
  const collapsed = useWorkspace((s) => s.collapsed);
  const selectedSpecId = useWorkspace((s) => s.selectedSpecId);
  const toggle = useWorkspace((s) => s.toggleProject);
  const entries = listEntries(visible, collapsed);
  const ids = entries.map((e) => e.id);
  const selected = selectedSpecId !== null && ids.includes(specItem({ id: selectedSpecId })) ? specItem({ id: selectedSpecId }) : null;
  const roving = useRovingFocus<string>({ items: ids, selected, orientation: "vertical", loop: false, followFocus: false });
  const focused = useRef<Focused | null>(null);
  const before = useRef<ListEntry[]>(entries);
  const emptyControl = useRef<HTMLButtonElement>(null);
  const scroller = useRef<HTMLDivElement>(null);

  // The watcher removed the focused item (or the list came back under the empty-list control):
  // the focus goes to its next visible sibling, or to the control of the empty list (KSB-02).
  useLayoutEffect(() => {
    const prev = before.current;
    before.current = entries;
    const f = focused.current;
    if (!f || f.node.isConnected) return;
    focused.current = null;
    const active = document.activeElement;
    // The focus already went somewhere else on purpose: it stays there.
    if (active && active !== document.body && active.isConnected) return;
    const next = f.id === EMPTY_CONTROL ? null : focusAfterRemoval(prev, f.id, new Set(ids));
    const target = next ?? ids[0];
    if (target !== undefined) roving.focus(target);
    else emptyControl.current?.focus();
  });

  const track = (id: string) => ({
    onFocus: (e: ReactFocusEvent<HTMLElement>) => {
      focused.current = { id, node: e.currentTarget };
    },
    // Leaving for another element, or for nothing with a click outside, forgets the item; a
    // removed item keeps it until the effect above has moved the focus on.
    onBlur: (e: ReactFocusEvent<HTMLElement>) => {
      const node = e.currentTarget;
      queueMicrotask(() => {
        if (focused.current?.node === node && node.isConnected && document.activeElement !== node) focused.current = null;
      });
    },
  });

  const specOf = new Map(visible.flatMap((p) => p.specs.map((s) => [specItem(s), s.id] as const)));
  const projectOf = new Map(visible.map((p) => [projectItem(p), p] as const));
  const firstSpec = (project: ProjectSummary) => (project.specs[0] ? specItem(project.specs[0]) : null);

  /** ←, → and Enter; true when the key was used. ↑/↓, Home and End are the roving's. */
  const onKey = (id: string, key: string): boolean => {
    const project = projectOf.get(id);
    if (project) {
      const isCollapsed = Boolean(collapsed[project.key]);
      if (key === "ArrowLeft") {
        if (!isCollapsed) toggle(project.key);
        return true;
      }
      if (key === "ArrowRight") {
        const first = firstSpec(project);
        if (isCollapsed) toggle(project.key);
        else if (first) roving.focus(first);
        return true;
      }
      return false;
    }
    const specId = specOf.get(id);
    if (specId === undefined) return false;
    if (key === "ArrowLeft") {
      const parent = entries.find((e) => e.id === id)?.parent;
      if (parent) roving.focus(parent);
      return true;
    }
    if (key === "Enter") {
      openSpec(specId);
      return true;
    }
    return false;
  };

  const item = (id: string): ListItemProps => {
    const base = roving.item(id);
    const tracked = track(id);
    return {
      ...base,
      onFocus: (e) => {
        base.onFocus();
        tracked.onFocus(e);
        // In a short window the sidebar scrolls as a whole and handles focus itself.
        if (!short && scroller.current) scrollWithin(scroller.current, e.currentTarget, "nearest");
      },
      onBlur: tracked.onBlur,
      onKeyDown: (e) => {
        if (!(e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) && onKey(id, e.key)) {
          e.preventDefault();
          return;
        }
        base.onKeyDown(e);
      },
    };
  };

  const emptyTrack = track(EMPTY_CONTROL);
  return (
    // Tall: the list scrolls on its own and never gets under 96 px (three rows), whatever the scan
    // footer holds; past that the whole sidebar scrolls. Short: one scroll for everything.
    <div ref={scroller} data-sidebar-list className={cx("pt-1", short ? "flex-none" : "min-h-24 flex-1 overflow-y-auto")}>
      {visible.map((p) => (
        <ProjectGroup key={p.id} project={p} item={item} />
      ))}
      {loaded && visible.length === 0 ? (
        projects.length > 0 ? (
          // Only a filter empties a list that has projects (KSB-03).
          <div className="flex flex-col items-start gap-2 px-4 py-3">
            <p className="m-0 text-xs text-muted">{t("sidebar.noMatch")}</p>
            <Button ref={emptyControl} onClick={onClearFilter} {...emptyTrack}>
              {t("sidebar.clearFilter")}
            </Button>
          </div>
        ) : unknown ? (
          // The way out, "Tentar de novo", is only in the main area (MSG-01).
          <p className="m-0 px-4 py-3 text-xs text-muted">{t("queue.configTitle")}</p>
        ) : (
          <div className="flex flex-col items-start gap-2 px-4 py-3">
            <p className="m-0 text-xs text-muted">{t("sidebar.empty")}</p>
            <Button ref={emptyControl} icon={<Settings aria-hidden="true" className="size-3.5" />} onClick={openPreferences} {...emptyTrack}>
              {t("queue.openPreferences")}
            </Button>
          </div>
        )
      ) : null}
    </div>
  );
}

function openPreferences() {
  guard(() => useWorkspace.getState().setPrefsOpen(true));
}

export function Sidebar() {
  const projects = useWorkspace((s) => s.projects);
  const text = useWorkspace((s) => s.text);
  const status = useWorkspace((s) => s.status);
  const setText = useWorkspace((s) => s.setText);
  const setStatus = useWorkspace((s) => s.setStatus);
  const highlight = useWorkspace((s) => s.highlight);
  const filterRef = useRef<HTMLInputElement>(null);
  const short = useWindowHeight() < SHORT_SIDEBAR;
  const visible = filterProjects(projects, text, status);
  const options: ReadonlyArray<SegmentOption<StatusFilter>> = [
    { value: "all", label: t("sidebar.statusAll") },
    { value: "inProgress", label: t("sidebar.statusInProgress") },
    { value: "done", label: t("sidebar.statusDone") },
  ];
  // "Limpar filtro" clears both filters; the focus goes back to the text filter, where the next
  // one is typed (KSB-03).
  const clearFilter = () => {
    setText("");
    setStatus("all");
    filterRef.current?.focus();
  };
  return (
    <div
      data-sidebar-scroll={short ? "whole" : "list"}
      className="flex min-h-0 flex-1 flex-col overflow-y-auto"
      onFocus={(e) => {
        if (short) scrollWithin(e.currentTarget, e.target, "nearest");
      }}
    >
      <QueueEntry />
      <div className="flex items-center gap-2 pt-2.5 pr-2.5 pb-1.5 pl-4">
        <h2 className="m-0 flex-1 text-[11px] font-semibold tracking-[.06em] text-faint uppercase">{t("sidebar.title")}</h2>
      </div>
      <label className="mx-3 flex h-[30px] items-center gap-2 rounded-[var(--radius-md)] border border-line-strong bg-bg px-2.5 text-faint focus-within:border-acc">
        <Search aria-hidden="true" className="size-3.5" />
        <input
          ref={filterRef}
          type="text"
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder={t("sidebar.filterPlaceholder")}
          aria-label={t("sidebar.filterLabel")}
          className="min-w-0 flex-1 border-0 bg-transparent text-[12.5px] text-text outline-none"
        />
      </label>
      <div className="px-3 pt-2.5 pb-1.5">
        <Segmented label={t("sidebar.statusFilterLabel")} options={options} value={status} onChange={setStatus} />
      </div>
      {highlight ? <HighlightBar count={highlight.specIds.length} query={highlight.query} /> : null}
      <SpecList visible={visible} onClearFilter={clearFilter} short={short} />
      <ScanFooter />
    </div>
  );
}
