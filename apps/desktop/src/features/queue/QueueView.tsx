import { Ban, ChevronDown, ChevronRight, CircleCheck, CircleX, Clock, FilePen, FileX, FolderX, GitCompare, RefreshCw, Settings, ShieldQuestion, TriangleAlert, UserRound, X } from "lucide-react";
import { type ReactNode, type RefObject, useEffect, useLayoutEffect, useRef } from "react";
import { t } from "../../lib/i18n";
import { type CopyRef, events, type QueueGroupView, type QueueView as View, type SignalKind } from "../../lib/ipc";
import { Button, Chip, ErrorText, IconButton, Segmented, type SegmentOption, type Tone, cx, tooltipProps } from "../../ui";
import { type ItemProps, useRovingFocus } from "../../ui/roving";
import { ago } from "../spec-view/labels";
import { guard } from "../unsaved/store";
import { useWorkspace } from "../workspace/store";
import { copyLabel, groupId, type GroupRow, isFiltered, kindLabel, reasonText, type Row, rowsOf, specFolder, specName, type WaitingRow, waitingRows } from "./model";
import { useQueue } from "./store";

// ERR-02: a failure is `--err` with an ✕-like icon and a word; a person waiting is the blue
// accent; `--warn` only for problems (a blocker, diverging copies). Never colour alone: every
// kind has its own icon and its name.
const LOOK: Readonly<Record<SignalKind, { tone: Tone; Icon: typeof X }>> = {
  "gate-failed": { tone: "err", Icon: X },
  unreadable: { tone: "err", Icon: FileX },
  "lint-error": { tone: "err", Icon: CircleX },
  blocked: { tone: "warn", Icon: Ban },
  "awaiting-review": { tone: "acc", Icon: UserRound },
  diverged: { tone: "warn", Icon: GitCompare },
  "done-without-gate": { tone: "neutral", Icon: ShieldQuestion },
  changed: { tone: "neutral", Icon: FilePen },
};

const control =
  "h-[30px] min-w-0 rounded-[var(--radius-md)] border border-line-strong bg-bg px-2.5 text-[12.5px] text-text outline-none focus-visible:border-acc";

/** Where a row's copy is: the spec folder first, never squeezed by the rest and cut at its end
 *  only when it alone is wider than the card; then the copy, which gives way first. The whole
 *  path is the row's tooltip. */
function CopyLine({ copy, lead }: { copy: CopyRef; lead?: string | null }) {
  return (
    <span data-copy-line className="flex min-w-0 gap-1.5 pl-0.5 font-code text-xs text-muted">
      {lead ? <span className="min-w-0 truncate">{lead}</span> : <span className="max-w-full flex-none truncate">{specFolder(copy)}</span>}
      <span aria-hidden="true">·</span>
      <span className="min-w-0 truncate">{copyLabel(copy)}</span>
    </span>
  );
}

function KindChip({ kind }: { kind: SignalKind }) {
  const { tone, Icon } = LOOK[kind];
  return (
    <Chip tone={tone} icon={<Icon aria-hidden="true" className="size-3" />}>
      {kindLabel(kind)}
    </Chip>
  );
}

function when(at: number | null, now: number): string {
  return ago(at, now, t);
}

function rowKind(row: GroupRow): SignalKind {
  return row.type === "diverged" ? "diverged" : row.kind;
}

/** The copy a row is about; a divergence is about the whole spec. */
function rowCopyText(row: GroupRow): string {
  if (row.type === "reason") return copyLabel(row.copy);
  return row.divergence.versions.flat().map(copyLabel).join(", ");
}

function rowLabel(row: GroupRow, now: number): string {
  return t("queue.rowLabel", {
    spec: specName(row.group),
    kind: kindLabel(rowKind(row)),
    reason: reasonText(row),
    copy: rowCopyText(row),
    ago: when(row.at, now),
  });
}

function Centered({ icon, title, children }: { icon: ReactNode; title: string; children?: ReactNode }) {
  return (
    <div className="flex flex-col items-center gap-2 py-16 text-center">
      {icon}
      <p className="m-0 text-sm font-medium">{title}</p>
      {children}
    </div>
  );
}

function openPreferences() {
  guard(() => useWorkspace.getState().setPrefsOpen(true));
}

function Filters({ view, projectRef }: { view: View; projectRef: RefObject<HTMLSelectElement | null> }) {
  const filter = useQueue((s) => s.filter);
  const setFilter = useQueue((s) => s.setFilter);
  const clear = useQueue((s) => s.clearFilters);
  const project = filter.projects[0] ?? "";
  const kind = filter.kinds[0] ?? "all";
  const projectLabel = (key: string) => view.projects.find((p) => p.key === key)?.label ?? key;
  const shown = view.kinds.filter((k) => k.count > 0 || filter.kinds.includes(k.kind));
  if (kind !== "all" && !shown.some((k) => k.kind === kind)) shown.push({ kind, count: 0 });
  const options: SegmentOption<SignalKind | "all">[] = [
    { value: "all", label: t("queue.allKinds") },
    ...shown.map((k) => ({ value: k.kind, label: t("queue.kindOption", { label: kindLabel(k.kind), n: k.count }), icon: (() => { const { Icon } = LOOK[k.kind]; return <Icon aria-hidden="true" className="size-3" />; })() })),
  ];
  const chips = [
    ...filter.projects.map((p) => ({ key: `p:${p}`, label: projectLabel(p), remove: () => setFilter({ ...filter, projects: filter.projects.filter((x) => x !== p) }) })),
    ...filter.kinds.map((k) => ({ key: `k:${k}`, label: kindLabel(k), remove: () => setFilter({ ...filter, kinds: filter.kinds.filter((x) => x !== k) }) })),
  ];
  return (
    <div className="mt-5 flex flex-col gap-2">
      <div role="group" aria-label={t("queue.filters")} className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <label className="flex items-center gap-2 text-xs text-muted">
          {t("queue.project")}
          <select
            ref={projectRef}
            aria-keyshortcuts="/"
            className={control}
            value={project}
            onChange={(e) => setFilter({ ...filter, projects: e.target.value ? [e.target.value] : [] })}
          >
            <option value="">{t("queue.allProjects")}</option>
            {view.projects.map((p) => (
              <option key={p.key} value={p.key}>
                {t("queue.projectOption", { label: p.label, n: p.count })}
              </option>
            ))}
            {project && !view.projects.some((p) => p.key === project) ? <option value={project}>{project}</option> : null}
          </select>
        </label>
        <Segmented<SignalKind | "all">
          label={t("queue.kind")}
          options={options}
          value={kind}
          onChange={(v) => setFilter({ ...filter, kinds: v === "all" ? [] : [v] })}
          wrap
        />
      </div>
      {isFiltered(filter) ? (
        <div role="group" aria-label={t("queue.active")} className="flex flex-wrap items-center gap-1.5">
          {chips.map((c) => (
            <span key={c.key} className="inline-flex h-7 items-center gap-0.5 rounded-[var(--radius-xl)] bg-acc-bg pr-0.5 pl-2.5 text-xs font-medium text-acc">
              {c.label}
              <IconButton label={t("queue.removeFilter", { label: c.label })} icon={<X className="size-3" />} onClick={c.remove} tip={t("queue.removeFilter", { label: c.label })} className="size-6 text-acc" />
            </span>
          ))}
          <Button variant="ghost" className="h-7" onClick={clear}>
            {t("queue.clear")}
          </Button>
        </div>
      ) : null}
    </div>
  );
}

function Banners({ view }: { view: View }) {
  const failedRoots = view.roots.filter((r) => r.error !== null);
  const failures = [
    ...failedRoots.map((r) => ({ path: r.path, message: r.error?.message ?? "" })),
    ...view.pathErrors.filter((e) => !failedRoots.some((r) => r.path === e.path)).map((e) => ({ path: e.path, message: e.message })),
  ];
  return (
    <>
      {failures.length > 0 ? (
        <div role="status" className="mt-4 flex items-start gap-2 rounded-[var(--radius-md)] bg-warn-bg px-3 py-2 text-[12.5px] text-warn">
          <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 flex-none" />
          <div className="min-w-0 flex-1">
            <span className="text-text">{t("queue.partial", { n: failures.length })}</span>
            <details>
              <summary className="cursor-pointer text-muted">{t("queue.partialDetails")}</summary>
              <ul className="m-0 mt-1 list-none p-0 font-code text-xs break-all text-muted">
                {failures.map((f) => (
                  <li key={f.path}>{t("queue.rootError", { path: f.path, message: f.message })}</li>
                ))}
              </ul>
            </details>
          </div>
        </div>
      ) : null}
      {view.scanError ? (
        <div role="status" className="mt-4 flex items-start gap-2 rounded-[var(--radius-md)] bg-warn-bg px-3 py-2 text-[12.5px] text-warn">
          <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 flex-none" />
          <span className="min-w-0 flex-1 text-text">
            {t("queue.scanFailed")} <ErrorText error={view.scanError} />
          </span>
          <Button icon={<RefreshCw aria-hidden="true" className="size-3.5" />} onClick={() => void useWorkspace.getState().rescan()}>
            {t("queue.retry")}
          </Button>
        </div>
      ) : null}
    </>
  );
}

function NoticeBar() {
  const notice = useQueue((s) => s.notice);
  const dismiss = useQueue((s) => s.dismiss);
  if (!notice) return null;
  const failed = notice.kind === "failed";
  return (
    <div
      role={failed ? "alert" : "status"}
      className={cx("mt-4 flex items-center gap-2 rounded-[var(--radius-md)] px-3 py-1.5 text-[12.5px]", failed ? "bg-err-bg text-err" : "bg-warn-bg text-warn")}
    >
      {failed ? <CircleX aria-hidden="true" className="size-4 flex-none" /> : <TriangleAlert aria-hidden="true" className="size-4 flex-none" />}
      <span className="min-w-0 flex-1 text-text">
        {notice.kind === "failed" ? (
          <>
            {t("queue.openFailed")} <ErrorText error={notice.error} />
          </>
        ) : (
          t(notice.kind === "gone" ? "queue.gone" : "queue.ambiguous")
        )}
      </span>
      <IconButton label={t("queue.dismiss")} icon={<X className="size-3.5" />} onClick={dismiss} tip={t("queue.dismiss")} className="size-6" />
    </div>
  );
}

/** The whole path of the copy a row is about; a divergence names its copies already. */
function rowTip(row: Row): string | undefined {
  if (row.type === "reason") return row.copy.path;
  if (row.type === "waiting") return row.item.copy.path;
  return undefined;
}

function RowButton({ row, item, children, label }: { row: Row; item: ItemProps; children: ReactNode; label: string }) {
  const open = useQueue((s) => s.open);
  const setFocused = useQueue((s) => s.setFocused);
  const opening = useQueue((s) => s.opening === row.id);
  return (
    <button
      type="button"
      {...item}
      onFocus={() => {
        item.onFocus();
        setFocused(row.id);
      }}
      aria-label={label}
      aria-busy={opening || undefined}
      data-row={row.id}
      onClick={() => void open(row)}
      {...tooltipProps(rowTip(row))}
      className="flex w-full flex-col gap-0.5 rounded-[var(--radius-md)] px-3 py-2 text-left hover:bg-raise focus-visible:bg-raise"
    >
      {children}
    </button>
  );
}

function GroupRows({ group, item, now }: { group: QueueGroupView; item: (id: string) => ItemProps; now: number }) {
  const expanded = useQueue((s) => s.expanded[groupId(group)] === true);
  const opening = useQueue((s) => s.opening);
  const openCopy = useQueue((s) => s.openCopy);
  const rows = rowsOf(group);
  return (
    <ul className="m-0 flex list-none flex-col p-0">
      {rows.map((row) => (
        <li key={row.id}>
          <RowButton row={row} item={item(row.id)} label={rowLabel(row, now)}>
            <span className="flex min-w-0 items-center gap-2">
              <KindChip kind={rowKind(row)} />
              <span className="min-w-0 flex-1 truncate text-[13px]">{opening === row.id ? t("queue.opening") : reasonText(row)}</span>
              <span className="flex-none text-xs text-muted">{when(row.at, now)}</span>
            </span>
            {row.type === "reason" ? (
              <CopyLine copy={row.copy} />
            ) : (
              <span className="pl-0.5 text-xs text-muted">{row.divergence.pair ? t("queue.compare") : t("queue.choose")}</span>
            )}
          </RowButton>
          {row.type === "diverged" && !row.divergence.pair && expanded ? (
            <div className="mb-2 ml-3 flex flex-col gap-1.5 border-l border-line pl-3 text-[12.5px]">
              <p className="m-0 text-muted">{t("queue.chooseHint")}</p>
              {row.divergence.versions.map((copies, i) => (
                <div key={copies[0]?.path ?? i} className="flex flex-wrap items-center gap-1.5">
                  <span className="text-muted">{t("queue.version", { n: i + 1 })}</span>
                  {copies.map((c) => (
                    <Button key={c.path} className="h-6" onClick={() => openCopy(c)} {...tooltipProps(c.path)}>
                      {t("queue.openCopy", { copy: copyLabel(c) })}
                    </Button>
                  ))}
                </div>
              ))}
            </div>
          ) : null}
        </li>
      ))}
    </ul>
  );
}

function WaitingSection({ rows, item }: { rows: WaitingRow[]; item: (id: string) => ItemProps }) {
  const open = useQueue((s) => s.waitingOpen);
  const setOpen = useQueue((s) => s.setWaitingOpen);
  if (rows.length === 0) return null;
  return (
    <section className="mt-8">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex items-center gap-1.5 text-[13px] font-semibold text-muted hover:text-text">
        {open ? <ChevronDown aria-hidden="true" className="size-4" /> : <ChevronRight aria-hidden="true" className="size-4" />}
        {t("queue.waiting", { n: rows.length })}
      </button>
      {open ? (
        <>
          <p className="m-0 mt-1 mb-2 pl-5.5 text-xs text-muted">{t("queue.waitingHint")}</p>
          <ul className="m-0 flex list-none flex-col p-0">
            {rows.map((row) => (
              <li key={row.id}>
                <RowButton
                  row={row}
                  item={item(row.id)}
                  label={t("queue.waitingLabel", { spec: specName(row.item), task: row.item.task, copy: copyLabel(row.item.copy) })}
                >
                  <span className="flex min-w-0 items-center gap-2">
                    <Chip icon={<Clock aria-hidden="true" className="size-3" />}>{t("queue.waitingTask", { task: row.item.task })}</Chip>
                    <span className="min-w-0 flex-1 truncate text-[13px]">{specName(row.item)}</span>
                    <span className="flex-none text-xs text-muted">{row.item.projectLabel}</span>
                  </span>
                  <CopyLine copy={row.item.copy} lead={row.item.note} />
                </RowButton>
              </li>
            ))}
          </ul>
        </>
      ) : null}
    </section>
  );
}

function Unrecognized({ view }: { view: View }) {
  if (view.unrecognized.length === 0) return null;
  return (
    <details className="mt-6 text-[12.5px]">
      <summary className="cursor-pointer text-muted">{t("queue.unrecognized", { n: view.unrecognized.length })}</summary>
      <p className="m-0 mt-1 text-xs text-muted">{t("queue.unrecognizedHint")}</p>
      <ul className="m-0 mt-2 flex list-none flex-col gap-1 p-0">
        {view.unrecognized.map((u) => (
          <li key={u.copy.path} className="flex flex-wrap items-baseline gap-x-2">
            <span className="font-medium">{specName(u)}</span>
            <span className="text-muted">{u.projectLabel}</span>
            <span className="font-code text-xs text-muted" {...tooltipProps(u.copy.path)}>
              {copyLabel(u.copy)}
            </span>
            <span className="text-xs text-faint">{u.causes.map((c) => t(`queue.causes.${c}`)).join(", ")}</span>
          </li>
        ))}
      </ul>
    </details>
  );
}

function Loading() {
  const found = useWorkspace((s) => s.scan?.found ?? 0);
  return (
    <div role="status" aria-live="polite" className="mt-6 flex flex-col gap-3">
      <p className="m-0 text-[12.5px] text-muted">
        {t("queue.loading")} {found > 0 ? t("queue.loadingFound", { n: found }) : null}
      </p>
      {[0, 1, 2].map((i) => (
        <div key={i} aria-hidden="true" className="flex flex-col gap-2 rounded-[var(--radius-md)] border border-line px-3 py-3">
          <div className="h-3 w-1/3 animate-pulse rounded bg-raise" />
          <div className="h-3 w-2/3 animate-pulse rounded bg-raise" />
        </div>
      ))}
    </div>
  );
}

function List({ view, now }: { view: View; now: number }) {
  const focused = useQueue((s) => s.focused);
  const waitingOpen = useQueue((s) => s.waitingOpen);
  const groupRows = view.groups.flatMap(rowsOf);
  const waiting = waitingRows(view.waiting);
  const items = [...groupRows.map((r) => r.id), ...(waitingOpen ? waiting.map((r) => r.id) : [])];
  const roving = useRovingFocus<string>({ items, selected: focused, orientation: "vertical", loop: false, followFocus: false });
  const restored = useRef(false);
  useLayoutEffect(() => {
    if (restored.current) return;
    restored.current = true;
    if (focused && items.includes(focused)) roving.focus(focused);
  });
  return (
    <>
      {view.groups.length > 0 ? (
        <ul aria-label={t("queue.list")} className="m-0 mt-5 flex list-none flex-col gap-3 p-0">
          {view.groups.map((g) => (
            <li key={groupId(g)} className="rounded-[var(--radius-md)] border border-line bg-panel px-1 py-1">
              <h2 className="m-0 flex min-w-0 items-baseline gap-2 px-3 pt-1.5 pb-1 text-[13.5px] font-semibold">
                <span className="min-w-0 truncate">{specName(g)}</span>
                <span className="flex-none text-xs font-normal text-muted">{g.projectLabel}</span>
                {g.issueKey && g.title && !g.title.includes(g.issueKey) ? <span className="flex-none font-code text-xs font-normal text-muted">{g.issueKey}</span> : null}
              </h2>
              <GroupRows group={g} item={roving.item} now={now} />
            </li>
          ))}
        </ul>
      ) : null}
      <WaitingSection rows={waiting} item={roving.item} />
    </>
  );
}

function Body({ view, projectRef }: { view: View; projectRef: RefObject<HTMLSelectElement | null> }) {
  const filter = useQueue((s) => s.filter);
  const clear = useQueue((s) => s.clearFilters);
  const now = Date.now();
  const filtered = isFiltered(filter);
  if (view.roots.length > 0 && view.roots.every((r) => r.error !== null)) {
    return (
      <Centered icon={<FolderX aria-hidden="true" className="size-8 text-err" />} title={t("queue.unreachableTitle")}>
        <p className="m-0 text-[12.5px] text-muted">{t("queue.unreachableHint")}</p>
        <ul className="m-0 list-none p-0 font-code text-xs break-all text-muted">
          {view.roots.map((r) => (
            <li key={r.path}>{t("queue.rootError", { path: r.path, message: r.error?.message ?? "" })}</li>
          ))}
        </ul>
        <div className="mt-2 flex gap-2">
          <Button icon={<RefreshCw aria-hidden="true" className="size-3.5" />} onClick={() => void useWorkspace.getState().rescan()}>
            {t("queue.retry")}
          </Button>
          <Button icon={<Settings aria-hidden="true" className="size-3.5" />} onClick={openPreferences}>
            {t("queue.openPreferences")}
          </Button>
        </div>
      </Centered>
    );
  }
  const empty = view.groups.length === 0;
  return (
    <>
      <Banners view={view} />
      {view.total > 0 || filtered ? <Filters view={view} projectRef={projectRef} /> : null}
      <NoticeBar />
      {empty && filtered ? (
        <Centered icon={<CircleX aria-hidden="true" className="size-8 text-faint" />} title={t("queue.noMatchTitle")}>
          {view.total > 0 ? <p className="m-0 text-[12.5px] text-muted">{t("queue.noMatchHint", { n: view.total })}</p> : null}
          <Button className="mt-2" onClick={clear}>
            {t("queue.clear")}
          </Button>
        </Centered>
      ) : empty ? (
        <Centered icon={<CircleCheck aria-hidden="true" className="size-8 text-ok" />} title={t("queue.emptyTitle")}>
          <p className="m-0 text-[12.5px] text-muted">
            {view.specs > 0
              ? t("queue.emptyHint", { specs: t("scan.specs", { n: view.specs }), projects: t("scan.projects", { n: view.projectsTotal }), ago: when(view.computedAt, now) })
              : t("queue.noSpecsHint")}
          </p>
        </Centered>
      ) : null}
      <List view={view} now={now} />
      <Unrecognized view={view} />
    </>
  );
}

/** The home screen with no spec open (A2b): what needs the author, grouped by spec. `before` is
 *  where "Continuar" and the recent specs go (A2c). */
export function QueueView({ before }: { before?: ReactNode }) {
  const view = useQueue((s) => s.view);
  const error = useQueue((s) => s.error);
  const config = useWorkspace((s) => s.config);
  const scroller = useRef<HTMLDivElement>(null);
  const projectRef = useRef<HTMLSelectElement>(null);

  useEffect(() => {
    void useQueue.getState().load();
    let unlisten: (() => void) | null = null;
    let cancelled = false;
    void events.triageChanged
      .listen(() => void useQueue.getState().load())
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  // Back to the queue: the scroll where it was (QUE-02).
  useLayoutEffect(() => {
    if (scroller.current) scroller.current.scrollTop = useQueue.getState().scrollTop;
  }, []);

  // `/` goes to the filters (QUE-07), unless typing somewhere.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "/" || e.ctrlKey || e.metaKey || e.altKey) return;
      const el = e.target as HTMLElement | null;
      if (el && (el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName))) return;
      if (!projectRef.current) return;
      e.preventDefault();
      projectRef.current.focus();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const noWorkspace = view ? view.roots.length === 0 : config !== null && config.scanPaths.length === 0;
  const groups = view?.groups.length ?? 0;
  return (
    <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto" onScroll={(e) => useQueue.getState().setScrollTop(e.currentTarget.scrollTop)}>
      <section aria-labelledby="queue-title" className="mx-auto max-w-[880px] px-10 pt-8 pb-24">
        {before}
        <header className="flex items-baseline gap-3">
          <h1 id="queue-title" className="m-0 text-lg font-semibold">
            {t("queue.title")}
          </h1>
          {view && !noWorkspace && groups > 0 ? <span className="text-[12.5px] text-muted">{t("queue.count", { n: groups })}</span> : null}
        </header>
        {noWorkspace ? (
          <Centered icon={<FolderX aria-hidden="true" className="size-8 text-faint" />} title={t("queue.noWorkspaceTitle")}>
            <p className="m-0 text-[12.5px] text-muted">{t("queue.noWorkspaceHint")}</p>
            <Button className="mt-2" icon={<Settings aria-hidden="true" className="size-3.5" />} onClick={openPreferences}>
              {t("queue.openPreferences")}
            </Button>
          </Centered>
        ) : view === null && error ? (
          <div role="alert" className="mt-6 flex items-center gap-2 text-[12.5px] text-err">
            <CircleX aria-hidden="true" className="size-4 flex-none" />
            <ErrorText error={error} className="text-text" />
            <Button onClick={() => void useQueue.getState().load()}>{t("queue.retry")}</Button>
          </div>
        ) : view === null ? (
          <Loading />
        ) : (
          <Body view={view} projectRef={projectRef} />
        )}
      </section>
    </div>
  );
}
