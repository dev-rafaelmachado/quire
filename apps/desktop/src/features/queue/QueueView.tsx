import { Ban, ChevronDown, ChevronRight, ChevronUp, CircleCheck, CircleX, Clock, Eye, EyeOff, FilePen, FileX, FolderX, GitCompare, Info, RefreshCw, Settings, ShieldQuestion, SkipForward, TriangleAlert, Undo2, UserRound, X } from "lucide-react";
import { type KeyboardEvent as ReactKeyboardEvent, type ReactNode, type RefObject, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { useWindowHeight } from "../../app/viewport";
import { t } from "../../lib/i18n";
import { errorText } from "../../lib/i18n/errors";
import { type CmdError, type ConfigView, type CopyRef, events, type QueueGroupView, type QueueView as View, type SignalKind } from "../../lib/ipc";
import { Button, Chip, ErrorDetail, ErrorText, IconButton, Segmented, type SegmentOption, type Tone, cx, tooltipProps } from "../../ui";
import { type ItemProps, useRovingFocus } from "../../ui/roving";
import { SeenBar } from "../seen/SeenBar";
import { useSeen } from "../seen/store";
import { keysText } from "../shortcuts/catalog";
import { ago } from "../spec-view/labels";
import { guard } from "../unsaved/store";
import { useWorkspace } from "../workspace/store";
import { type FocusAfter, focusAround, notSeeable, rowFingerprint, rowSubject, SEEN_KEY, SKIP_KEY, type Split, splitRows, undoSkip, useQueueActions } from "./actions";
import { HOME_COMPACT, useHomeFit } from "./home";
import { copyLabel, type DivergenceRow, groupId, type GroupRow, isFiltered, kindLabel, reasonText, type Row, specFolder, specName, type WaitingRow, waitingRows } from "./model";
import { ProjectMenu } from "./ProjectMenu";
import { type QueueNotice, useQueue } from "./store";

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

/** A row's time. Its row's actions show over its slot on hover and while the focus is in the
 *  row, so the time hides then (it stays in the row's accessible name) instead of peeking out
 *  beside them as a clipped "há". The slot is at least as wide as the actions reach into the row
 *  (`right-7` + two `size-7` buttons + `gap-0.5`, less the row's `px-3` and its arrow: 3.125rem),
 *  so they never cover the reason either; hiding keeps the slot, so nothing moves (T23). */
function RowTime({ at, now }: { at: number | null; now: number }) {
  return (
    <span data-row-time className="min-w-[3.125rem] flex-none text-right text-xs text-muted group-focus-within/row:invisible group-hover/row:invisible">
      {when(at, now)}
    </span>
  );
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

/** An empty or blocked state. Its heading takes the focus when the last row leaves (QAC-05). */
function Centered({ icon, title, children }: { icon: ReactNode; title: string; children?: ReactNode }) {
  return (
    <div className="flex flex-col items-center gap-2 py-16 text-center">
      {icon}
      <h2 data-queue-empty tabIndex={-1} className="m-0 text-sm font-medium">
        {title}
      </h2>
      {children}
    </div>
  );
}

function openPreferences() {
  guard(() => useWorkspace.getState().setPrefsOpen(true));
}

function Filters({ view, projectRef }: { view: View; projectRef: RefObject<HTMLButtonElement | null> }) {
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
  const height = useWindowHeight();
  const compact = height < HOME_COMPACT;
  // At 150% in a 960×600 window, the multi-line filters alone can hide the first card.
  const foldable = height < 450;
  const [open, setOpen] = useState(false);
  const filtersId = useId();
  const hiddenProjectRef = useRef<HTMLButtonElement>(null);
  const hidden = foldable && !open;
  return (
    <div className={cx("flex flex-col gap-2", compact ? "mt-3" : "mt-5")}>
      {foldable ? (
        <Button
          ref={hidden ? projectRef : null}
          aria-controls={filtersId}
          aria-expanded={open}
          variant="ghost"
          className="h-7 self-start"
          icon={open ? <ChevronDown className="size-3.5" /> : <ChevronRight className="size-3.5" />}
          onClick={() => setOpen(!open)}
        >
          {t("queue.filters")}
        </Button>
      ) : null}
      <div id={filtersId} hidden={hidden}>
        <div role="group" aria-label={t("queue.filters")} className="flex flex-wrap items-center gap-x-4 gap-y-2" onFocus={() => setOpen(true)}>
          <ProjectMenu projects={view.projects} value={project} onChange={(p) => setFilter({ ...filter, projects: p ? [p] : [] })} buttonRef={hidden ? hiddenProjectRef : projectRef} />
          <Segmented<SignalKind | "all">
            label={t("queue.kind")}
            options={options}
            value={kind}
            onChange={(v) => setFilter({ ...filter, kinds: v === "all" ? [] : [v] })}
            wrap
          />
        </div>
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
    ...failedRoots.map((r) => ({ path: r.path, message: errorText({ code: r.error?.code ?? "" }) })),
    ...view.pathErrors.filter((e) => !failedRoots.some((r) => r.path === e.path)).map((e) => ({ path: e.path, message: errorText(e) })),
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

const NOTICE_TEXT = {
  gone: "queue.gone",
  ambiguous: "queue.ambiguous",
  copyGone: "queue.copyGone",
  converged: "queue.converged",
} as const satisfies Record<Exclude<QueueNotice["kind"], "failed">, string>;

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
          t(NOTICE_TEXT[notice.kind])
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

/** What the row does, at its end (FIL-01): an arrow to the right opens something else; one up or
 *  down shows and hides the versions below. Beside both lines and before the row's actions, which
 *  never cover it. The row's name and `aria-expanded` already say it. */
function RowArrow({ expanded }: { expanded: boolean | undefined }) {
  const Icon = expanded === undefined ? ChevronRight : expanded ? ChevronUp : ChevronDown;
  return <Icon aria-hidden="true" data-row-arrow={expanded === undefined ? "open" : expanded ? "collapse" : "expand"} className="size-4 flex-none text-muted" />;
}

function RowButton({
  row,
  item,
  children,
  label,
  onOpen,
  controls,
}: {
  row: Row;
  item: ItemProps;
  children: ReactNode;
  label: string;
  /** What Enter and a click do; by default the store's `open`. */
  onOpen?: () => void;
  /** The panel this row shows and hides (the versions of a divergence to pick from). */
  controls?: { id: string; expanded: boolean } | undefined;
}) {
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
      aria-expanded={controls?.expanded}
      aria-controls={controls?.expanded ? controls.id : undefined}
      data-row={row.id}
      onClick={() => (onOpen ? onOpen() : void open(row))}
      {...tooltipProps(rowTip(row))}
      className="flex w-full items-center gap-2 rounded-[var(--radius-md)] px-3 py-2 text-left hover:bg-raise focus-visible:bg-raise"
    >
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">{children}</span>
      <RowArrow expanded={controls?.expanded} />
    </button>
  );
}

/** What a row's actions do; `null` for a row with none (a task waiting for something else).
 *  `open` and `compare` put the focus back in the queue when nothing opened (R4). */
interface RowAct {
  seen: () => void;
  skip: () => void;
  open: () => void;
  compare: (a: CopyRef, b: CopyRef) => void;
}

/** "Marcar como visto" and "Pular por agora" (or "Voltar à fila" for a skipped row), shown on
 *  hover and while the focus is in the row (QAC-01), over the time's slot of the first line and
 *  no taller than it reaches (`top-1` + `size-7`, no padding), so the path below stays whole, and
 *  before the row's arrow (`right-7`: `right-1` + its `size-4` + `gap-2`). Seeing a row the core does not clear by
 *  seeing keeps its place, marked unavailable, and says why (QAC-04). Only the focused row's
 *  buttons are in the Tab order. */
function RowActions({ row, act, stop, skipped }: { row: GroupRow; act: RowAct; stop: boolean; skipped: boolean }) {
  const whyId = useId();
  const subject = rowSubject(row);
  const blocked = notSeeable(row);
  const tabIndex = stop ? 0 : -1;
  return (
    <div
      role="group"
      aria-label={t("queue.actions.group", { subject })}
      data-row-actions
      className="absolute top-1 right-7 flex items-center gap-0.5 rounded-[var(--radius-md)] bg-raise opacity-0 group-focus-within/row:opacity-100 group-hover/row:opacity-100"
    >
      {skipped ? null : blocked === null ? (
        <IconButton label={t("queue.actions.markSeen", { subject })} tip={t("queue.actions.markSeenTip", { keys: keysText("queueSeen") })} icon={<Eye className="size-4" />} aria-keyshortcuts={SEEN_KEY} tabIndex={tabIndex} onClick={act.seen} />
      ) : (
        <>
          <IconButton
            label={t("queue.actions.markSeen", { subject })}
            tip={t("queue.actions.noSeenTip", { why: t(`queue.actions.why.${blocked}`) })}
            icon={<EyeOff className="size-4" />}
            aria-disabled="true"
            aria-describedby={whyId}
            aria-keyshortcuts={SEEN_KEY}
            data-no-seen={blocked}
            tabIndex={tabIndex}
            onClick={act.seen}
            className="cursor-default hover:bg-transparent"
          />
          <span id={whyId} className="sr-only">
            {t(`queue.actions.why.${blocked}`)}
          </span>
        </>
      )}
      {skipped ? (
        <IconButton label={t("queue.actions.unskip", { subject })} tip={t("queue.actions.unskipTip", { keys: keysText("queueSkip") })} icon={<Undo2 className="size-4" />} aria-keyshortcuts={SKIP_KEY} tabIndex={tabIndex} onClick={act.skip} />
      ) : (
        <IconButton label={t("queue.actions.skip", { subject })} tip={t("queue.actions.skipTip", { keys: keysText("queueSkip") })} icon={<SkipForward className="size-4" />} aria-keyshortcuts={SKIP_KEY} tabIndex={tabIndex} onClick={act.skip} />
      )}
    </div>
  );
}

/** A row with its actions; V and P act on it while the focus is anywhere in it (QAC-06). */
function ActionItem({ row, act, item, skipped, children }: { row: GroupRow; act: RowAct; item: ItemProps; skipped: boolean; children: ReactNode }) {
  const onKeyDown = (e: ReactKeyboardEvent<HTMLLIElement>) => {
    if (e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey || e.repeat) return;
    const key = e.key.toUpperCase();
    if (key !== SEEN_KEY && key !== SKIP_KEY) return;
    e.preventDefault();
    if (key === SEEN_KEY) act.seen();
    else act.skip();
  };
  return (
    <li className="group/row relative" onKeyDown={onKeyDown}>
      {children}
      <RowActions row={row} act={act} stop={item.tabIndex === 0} skipped={skipped} />
    </li>
  );
}

/** Room left between the versions just shown and the status bar (LZO-05). */
const PICKER_ROOM = 16;

/** Three or more versions of a spec (A2b): two of them to compare, picked with their boxes (two
 *  at most, the oldest pick gives way, as in the history), or one copy opened as it is. The
 *  pair is checked again before anything opens (R4). */
function VersionPicker({ id, row, compare }: { id: string; row: DivergenceRow; compare: (a: CopyRef, b: CopyRef) => void }) {
  const [picked, setPicked] = useState<number[]>([]);
  const openCopy = useQueue((s) => s.openCopy);
  const busy = useQueue((s) => s.opening === row.id);
  const versions = row.divergence.versions;
  const toggle = (i: number) => setPicked((p) => (p.includes(i) ? p.filter((x) => x !== i) : [...p, i].slice(-2)));
  // In the order of the versions, whatever the order of the picks.
  const [a, b] = [...picked].sort((x, y) => x - y).map((i) => versions[i]?.[0]);
  return (
    <div id={id} role="group" aria-label={t("queue.pickVersions")} className="mb-2 ml-3 flex flex-col gap-1.5 border-l border-line pl-3 text-[12.5px]">
      <p className="m-0 text-muted">{t("queue.chooseHint")}</p>
      {versions.map((copies, i) => (
        <div key={copies[0]?.path ?? i} className="flex flex-wrap items-center gap-1.5">
          <label className="inline-flex items-center gap-1.5 text-muted">
            <input
              type="checkbox"
              checked={picked.includes(i)}
              onChange={() => toggle(i)}
              aria-label={t("queue.pickVersion", { n: i + 1, copies: copies.map(copyLabel).join(", ") })}
            />
            {t("queue.version", { n: i + 1 })}
          </label>
          {copies.map((c) => (
            <Button key={c.path} className="h-6" onClick={() => openCopy(c)} {...tooltipProps(c.path)}>
              {t("queue.openCopy", { copy: copyLabel(c) })}
            </Button>
          ))}
        </div>
      ))}
      <div>
        <Button
          className="h-7"
          icon={<GitCompare aria-hidden="true" className="size-3.5" />}
          disabled={!a || !b || busy}
          onClick={() => {
            if (a && b) compare(a, b);
          }}
        >
          {t("queue.compareTwo")}
        </Button>
      </div>
    </div>
  );
}

function GroupRows({ group, rows, item, act, now }: { group: QueueGroupView; rows: GroupRow[]; item: (id: string) => ItemProps; act: (row: GroupRow) => RowAct; now: number }) {
  const expanded = useQueue((s) => s.expanded[groupId(group)] === true);
  const opening = useQueue((s) => s.opening);
  const pickerId = useId();
  const list = useRef<HTMLUListElement>(null);
  const wasExpanded = useRef(expanded);
  // The versions just shown may start below the fold or end right at the status bar, which cut
  // "Comparar as duas" at 960x600 (LZO-05). Only when the row opens them: coming back to the queue
  // restores the scroll it had (QUE-02).
  useLayoutEffect(() => {
    const opened = expanded && !wasExpanded.current;
    wasExpanded.current = expanded;
    if (!opened) return;
    const picker = document.getElementById(pickerId);
    const scroller = list.current?.closest<HTMLElement>("[data-queue-scroller]");
    if (!picker || !scroller) return;
    const box = scroller.getBoundingClientRect();
    const past = picker.getBoundingClientRect().bottom + PICKER_ROOM - box.bottom;
    // The row itself, above its versions, never scrolls out of sight.
    const above = (picker.parentElement ?? picker).getBoundingClientRect().top - box.top;
    if (past > 0) scroller.scrollTop += Math.max(0, Math.min(past, above));
  }, [expanded, pickerId]);
  return (
    <ul ref={list} className="m-0 flex list-none flex-col p-0">
      {rows.map((row) => {
        const acts = act(row);
        const choose = row.type === "diverged" && !row.divergence.pair;
        return (
          <ActionItem key={row.id} row={row} act={acts} item={item(row.id)} skipped={false}>
            <RowButton row={row} item={item(row.id)} label={rowLabel(row, now)} onOpen={acts.open} controls={choose ? { id: pickerId, expanded } : undefined}>
              <span className="flex min-w-0 items-center gap-2">
                <KindChip kind={rowKind(row)} />
                <span className="min-w-0 flex-1 truncate text-[13px]">{opening === row.id ? t("queue.opening") : reasonText(row)}</span>
                <RowTime at={row.at} now={now} />
              </span>
              {row.type === "reason" ? (
                <CopyLine copy={row.copy} />
              ) : (
                <span className="pl-0.5 text-xs text-muted">{row.divergence.pair ? t("queue.compare") : t("queue.choose")}</span>
              )}
            </RowButton>
            {row.type === "diverged" && choose && expanded ? <VersionPicker key={rowFingerprint(row)} id={pickerId} row={row} compare={acts.compare} /> : null}
          </ActionItem>
        );
      })}
    </ul>
  );
}

/** "Pulados (N)": out of the queue for this session, each with "Voltar à fila" (QAC-03). Built
 *  like "Esperando outra coisa": a toggle with its count, closed by default. */
function SkippedSection({ rows, item, act, now }: { rows: GroupRow[]; item: (id: string) => ItemProps; act: (row: GroupRow) => RowAct; now: number }) {
  const open = useQueueActions((s) => s.skippedOpen);
  const setOpen = useQueueActions((s) => s.setSkippedOpen);
  if (rows.length === 0) return null;
  return (
    <section className="mt-8">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex min-h-6 items-center gap-1.5 text-[13px] font-semibold text-muted hover:text-text">
        {open ? <ChevronDown aria-hidden="true" className="size-4" /> : <ChevronRight aria-hidden="true" className="size-4" />}
        {t("queue.actions.skippedGroup", { n: rows.length })}
      </button>
      {open ? (
        <>
          <p className="m-0 mt-1 mb-2 pl-5.5 text-xs text-muted">{t("queue.actions.skippedHint")}</p>
          <ul aria-label={t("queue.actions.skippedGroup", { n: rows.length })} className="m-0 flex list-none flex-col p-0">
            {rows.map((row) => (
              <ActionItem key={row.id} row={row} act={act(row)} item={item(row.id)} skipped>
                <RowButton row={row} item={item(row.id)} label={rowLabel(row, now)} onOpen={act(row).open}>
                  <span className="flex min-w-0 items-center gap-2">
                    <KindChip kind={rowKind(row)} />
                    <span className="min-w-0 flex-1 truncate text-[13px]">{specName(row.group)}</span>
                    <RowTime at={row.at} now={now} />
                  </span>
                  {row.type === "reason" ? <CopyLine copy={row.copy} lead={reasonText(row)} /> : <span className="pl-0.5 text-xs text-muted">{reasonText(row)}</span>}
                </RowButton>
              </ActionItem>
            ))}
          </ul>
        </>
      ) : null}
    </section>
  );
}

function WaitingSection({ rows, item, onOpen }: { rows: WaitingRow[]; item: (id: string) => ItemProps; onOpen: (row: WaitingRow) => void }) {
  const open = useQueue((s) => s.waitingOpen);
  const setOpen = useQueue((s) => s.setWaitingOpen);
  const opening = useQueue((s) => s.opening);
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
                  onOpen={() => onOpen(row)}
                >
                  <span className="flex min-w-0 items-center gap-2">
                    <Chip icon={<Clock aria-hidden="true" className="size-3" />}>{t("queue.waitingTask", { task: row.item.task })}</Chip>
                    <span className="min-w-0 flex-1 truncate text-[13px]">{opening === row.id ? t("queue.opening") : specName(row.item)}</span>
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

/** The rows the list showed last, kept when it goes away (a row opened a spec), so that coming
 *  back to a row that is gone finds the nearest one left (119d). */
let lastShown: string[] = [];

function List({ view, split, now }: { view: View; split: Split; now: number }) {
  const focused = useQueue((s) => s.focused);
  const waitingOpen = useQueue((s) => s.waitingOpen);
  const skippedOpen = useQueueActions((s) => s.skippedOpen);
  const focusAfter = useQueueActions((s) => s.focusAfter);
  const main = split.groups.flatMap((g) => g.rows.map((r) => r.id));
  const skippedIds = split.skipped.map((r) => r.id);
  const waiting = waitingRows(view.waiting);
  const items = [...main, ...(skippedOpen ? skippedIds : []), ...(waitingOpen ? waiting.map((r) => r.id) : [])];
  const roving = useRovingFocus<string>({ items, selected: focused, orientation: "vertical", loop: false, followFocus: false });
  const restored = useRef(false);
  const compact = useHomeFit() === "compact";
  useLayoutEffect(() => {
    if (restored.current) return;
    restored.current = true;
    if (focused && items.includes(focused)) roving.focus(focused);
  });
  // After an action the focus goes to the nearest row left, else to the empty state's heading
  // (QAC-05); after an undo it waits for the row to be back.
  useLayoutEffect(() => {
    if (!focusAfter) return;
    const id = focusAfter.ids.find((i) => items.includes(i));
    if (id !== undefined) {
      roving.focus(id);
      useQueue.getState().setFocused(id);
      useQueueActions.getState().focusLater(null);
      return;
    }
    const heading = focusAfter.empty ? document.querySelector<HTMLElement>("[data-queue-empty]") : null;
    if (heading) {
      heading.focus();
      useQueueActions.getState().focusLater(null);
    }
  });
  // A refresh with no action (the watcher) took away the row that had the focus, here or while
  // a spec was open (back with Alt+←): the focus goes to the nearest row left, else to the empty
  // state's heading, never to the page, where a key would do nothing (119d).
  const shown = useRef<string[]>(lastShown);
  useLayoutEffect(() => {
    const before = shown.current;
    shown.current = items;
    lastShown = items;
    if (focusAfter || !focused || items.includes(focused)) return;
    const active = document.activeElement;
    if (active && active !== document.body) return;
    const at = before.indexOf(focused);
    if (at < 0) return;
    const next = [...before.slice(at + 1), ...before.slice(0, at).reverse()].find((i) => items.includes(i));
    if (next !== undefined) {
      roving.focus(next);
      useQueue.getState().setFocused(next);
    } else document.querySelector<HTMLElement>("[data-queue-empty]")?.focus();
  });
  const act = (row: GroupRow): RowAct => {
    const skipped = skippedIds.includes(row.id);
    // Nothing opened (R4: the reason or a copy is gone, the copies are the same now): the focus
    // stays on the row if the reloaded queue still has it, else goes to the nearest one left.
    const back = (stayed: boolean) => {
      if (!stayed) return;
      const around = focusAround(skipped ? skippedIds : main, row.id);
      useQueueActions.getState().focusLater({ ids: [row.id, ...around.ids], empty: true });
    };
    return {
      open: () => void useQueue.getState().open(row).then(back),
      compare: (a, b) => {
        if (row.type === "diverged") void useQueue.getState().comparePair(row, a, b).then(back);
      },
      seen: () => {
        if (skipped) return;
        if (notSeeable(row) !== null) useQueueActions.getState().explain(row);
        else void useQueueActions.getState().markSeen(row, focusAround(main, row.id));
      },
      skip: () => {
        if (!skipped) {
          useQueueActions.getState().skip(row, focusAround(main, row.id));
          return;
        }
        const around: FocusAfter = focusAround(skippedIds, row.id);
        useQueueActions.getState().unskip(row, { ids: [...around.ids, row.id], empty: true });
      },
    };
  };
  // A waiting task that is no longer there, or no longer alone (R4): the focus stays on it, else
  // on a task of the same copy and id the reloaded queue lists, else on the nearest row left.
  const openWaiting = (row: WaitingRow) => {
    const around = focusAround(
      waiting.map((r) => r.id),
      row.id,
    ).ids;
    const above = [...main, ...(skippedOpen ? skippedIds : [])].reverse();
    const sameTask = (r: WaitingRow) => r.item.task === row.item.task && r.item.copy.identity.copy === row.item.copy.identity.copy;
    void useQueue
      .getState()
      .open(row)
      .then((stayed) => {
        if (!stayed) return;
        // `open` resolves `true` once the queue was reloaded: its tasks are the ones now.
        const same = waitingRows(useQueue.getState().view?.waiting ?? [])
          .filter(sameTask)
          .map((r) => r.id);
        useQueueActions.getState().focusLater({ ids: [row.id, ...same, ...around, ...above], empty: true });
      });
  };
  return (
    <>
      {split.groups.length > 0 ? (
        <ul aria-label={t("queue.list")} className={cx("m-0 flex list-none flex-col gap-3 p-0", compact ? "mt-3" : "mt-5")}>
          {split.groups.map(({ group: g, rows }) => (
            <li key={groupId(g)} className="rounded-[var(--radius-md)] border border-line bg-panel px-1 py-1">
              <h2 className="m-0 flex min-w-0 items-baseline gap-2 px-3 pt-1.5 pb-1 text-[13.5px] font-semibold">
                <span className="min-w-0 truncate">{specName(g)}</span>
                <span className="flex-none text-xs font-normal text-muted">{g.projectLabel}</span>
                {g.issueKey && g.title && !g.title.includes(g.issueKey) ? <span className="flex-none font-code text-xs font-normal text-muted">{g.issueKey}</span> : null}
              </h2>
              <GroupRows group={g} rows={rows} item={roving.item} act={act} now={now} />
            </li>
          ))}
        </ul>
      ) : null}
      <SkippedSection rows={split.skipped} item={roving.item} act={act} now={now} />
      <WaitingSection rows={waiting} item={roving.item} onOpen={openWaiting} />
    </>
  );
}

/** What the last queue action did, for every reader (QAC-05): the "Visto" bar with its
 *  "Desfazer" (the T14 one), or a skip with its own "Desfazer", or why a row cannot be marked.
 *  The live region is always there, so a new message is announced; one message at a time. */
function ActionBar({ view }: { view: View }) {
  const said = useQueueActions((s) => s.said);
  const seenMessage = useSeen((s) => s.message);
  const place = {
    onUndone: () => {
      const id = useQueueActions.getState().lastSeen;
      if (id) useQueueActions.getState().focusLater({ ids: [id], empty: false });
      void useQueue.getState().load();
    },
    onClose: () => {
      const id = useQueue.getState().focused;
      useQueueActions.getState().focusLater({ ids: id ? [id] : [], empty: true });
    },
  };
  const close = () => {
    useQueueActions.getState().hush();
    place.onClose();
  };
  return (
    <div data-queue-live aria-live="polite" aria-atomic="true" className="mt-4 empty:mt-0">
      {seenMessage ? (
        <SeenBar instanceId={undefined} file={null} queue={place} />
      ) : said ? (
        <div data-queue-said={said.kind} className="flex flex-wrap items-center gap-2 rounded-[var(--radius-md)] bg-acc-bg px-3 py-1.5 text-[12.5px] text-acc">
          {said.kind === "noSeen" ? <Info aria-hidden="true" className="size-4 flex-none" /> : <SkipForward aria-hidden="true" className="size-4 flex-none" />}
          <span className="min-w-0 flex-1">{said.text}</span>
          {said.kind === "skipped" ? <Button onClick={() => undoSkip(view)}>{t("queue.actions.undo")}</Button> : null}
          <IconButton label={t("queue.dismiss")} icon={<X className="size-3.5" />} onClick={close} tip={t("queue.dismiss")} className="size-6 text-acc" />
        </div>
      ) : null}
    </div>
  );
}

function Body({ view, split, projectRef }: { view: View; split: Split; projectRef: RefObject<HTMLButtonElement | null> }) {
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
  const empty = split.groups.length === 0;
  const allSkipped = empty && split.skipped.length > 0;
  return (
    <>
      <Banners view={view} />
      {view.total > 0 || filtered ? <Filters view={view} projectRef={projectRef} /> : null}
      {/* Both stay on screen while the list scrolls: the waiting section is at its end, and a
          notice about one of its rows must not land above the fold (119d). */}
      <div data-queue-top className="sticky top-0 z-10">
        <NoticeBar />
        <ActionBar view={view} />
      </div>
      {allSkipped ? (
        <Centered icon={<SkipForward aria-hidden="true" className="size-8 text-faint" />} title={t("queue.actions.allSkippedTitle")}>
          <p className="m-0 text-[12.5px] text-muted">{t("queue.actions.allSkippedHint")}</p>
        </Centered>
      ) : empty && filtered ? (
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
      <List view={view} split={split} now={now} />
      <Unrecognized view={view} />
    </>
  );
}

/** In place of the queue when config.toml was not read (MSG-01): the folders are unknown, which is
 *  not the same as having none. The line is shown only when the core could tell it. */
function ConfigUnread({ config, error, onRead }: { config: ConfigView; error: CmdError; onRead: () => void }) {
  const [reading, setReading] = useState(false);
  const [stillFailing, setStillFailing] = useState(false);
  const retry = async () => {
    setReading(true);
    setStillFailing(false);
    // The last answer is about no folder at all: it must not show while the new one comes.
    useQueue.setState({ view: null, answered: false });
    const read = await useWorkspace.getState().reloadConfig();
    void useQueue.getState().load();
    if (read) {
      onRead();
      return;
    }
    setReading(false);
    setStillFailing(true);
  };
  return (
    <Centered icon={<FileX aria-hidden="true" className="size-8 text-err" />} title={t("queue.configTitle")}>
      <div role="alert" className="flex max-w-full flex-col items-center gap-1 text-[12.5px]">
        <p className="m-0">{t("errors.cause", { cause: errorText(error) })}</p>
        {config.path ? (
          <p className="m-0 text-muted">
            <span className="font-code text-xs break-all">{config.path}</span>
            {config.errorAt ? <>, {t("queue.configPosition", { line: config.errorAt.line, column: config.errorAt.column })}</> : null}
          </p>
        ) : null}
        <ErrorDetail error={error} />
      </div>
      {config.path ? (
        <>
          <p className="m-0 text-[12.5px] text-muted">{t("queue.configHint")}</p>
          <Button className="mt-2" icon={<RefreshCw aria-hidden="true" className="size-3.5" />} aria-disabled={reading} onClick={() => (reading ? undefined : void retry())}>
            {t("queue.retry")}
          </Button>
        </>
      ) : null}
      <p role="status" className="m-0 text-[12.5px] text-muted">
        {stillFailing ? t("queue.configStillFailing") : null}
      </p>
    </Centered>
  );
}

/** The home screen with no spec open (A2b): what needs the author, grouped by spec. `before` is
 *  where "Continuar" and the recent specs go (A2c). */
export function QueueView({ before }: { before?: ReactNode }) {
  const view = useQueue((s) => s.view);
  const error = useQueue((s) => s.error);
  const config = useWorkspace((s) => s.config);
  const scroller = useRef<HTMLDivElement>(null);
  const projectRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    // What the spec view said about "Visto", or the queue said before, is not about this screen.
    useSeen.getState().dismiss();
    useQueueActions.getState().hush();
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

  const skips = useQueueActions((s) => s.skips);
  const pending = useQueueActions((s) => s.pending);
  const split = view ? splitRows(view, skips, pending) : null;
  const noWorkspace = view ? view.roots.length === 0 : config !== null && config.scanPaths.length === 0;
  const configError = config?.error ?? null;
  const title = useRef<HTMLHeadingElement>(null);
  const groups = split?.groups.length ?? 0;
  const compact = useHomeFit() === "compact";
  return (
    <div ref={scroller} data-queue-scroller className="min-h-0 flex-1 overflow-y-auto" onScroll={(e) => useQueue.getState().setScrollTop(e.currentTarget.scrollTop)}>
      <section aria-labelledby="queue-title" className={cx("mx-auto max-w-[880px] px-10 pb-24", compact ? "pt-5" : "pt-8")}>
        {/* Without the config no copy is known, so the visits kept would look gone. */}
        {configError ? null : before}
        <header className="flex items-baseline gap-3">
          <h1 ref={title} id="queue-title" tabIndex={-1} className="m-0 text-lg font-semibold">
            {t("queue.title")}
          </h1>
          {view && !configError && !noWorkspace && groups > 0 ? <span className="text-[12.5px] text-muted">{t("queue.count", { n: groups })}</span> : null}
        </header>
        {config && configError ? (
          <ConfigUnread config={config} error={configError} onRead={() => title.current?.focus()} />
        ) : noWorkspace ? (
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
        ) : view === null || split === null ? (
          <Loading />
        ) : (
          <Body view={view} split={split} projectRef={projectRef} />
        )}
      </section>
    </div>
  );
}
