import { ArrowDownToLine, Check, ChevronDown, ChevronRight, CircleCheck, CircleDashed, CircleDot, Circle, FileQuestion, ListChecks, Lock, RotateCw, X } from "lucide-react";
import { type KeyboardEvent as ReactKeyboardEvent, type RefObject, useEffect, useId, useLayoutEffect, useRef } from "react";
import { t } from "../../lib/i18n";
import { errorText } from "../../lib/i18n/errors";
import { useEditor } from "../editor/store";
import type { PhaseView, Task, TasksView } from "../../lib/ipc";
import { Button, Chip, ChipList, cx, ErrorText, IconButton, ProgressBar, Segmented, tooltipProps, type BarTone, type Tone } from "../../ui";
import { fieldText, gateRunOf, markOf, phaseKey, type TaskMark } from "./model";
import { InlineMd, stripMd } from "../../lib/markdown/InlineMd";
import { type TaskFilter, useTasks } from "./store";
import { useHistory } from "../history/store";
import { displayed } from "../spec-view/labels";
import { useSpecView } from "../spec-view/store";
import { OutcomeIcon, outcomeText } from "../logs-view/outcome";
import { NoteBadge } from "../spec-view/state";
import { scrollWithin } from "../spec-view/scrollWithin";
import { ariaKeys, keysText } from "../shortcuts/catalog";
import { useRovingFocus } from "../../ui/roving";
import { focusAfterRemoval, type ListEntry } from "../workspace/keyboard";
import { TASKS_COLUMN } from "./states";
import { goNext, isNextKey, openDetail, type RowKeys, taskEntries, taskItem, toggleFromKey, useTasksLive } from "./keyboard";

const STATE = {
  complete: { label: "tasks.phaseComplete", tone: "ok", bar: "ok" },
  inProgress: { label: "tasks.phaseInProgress", tone: "acc", bar: "acc" },
  pending: { label: "tasks.phasePending", tone: "neutral", bar: "faint" },
} as const satisfies Record<PhaseView["state"], { label: "tasks.phaseComplete" | "tasks.phaseInProgress" | "tasks.phasePending"; tone: Tone; bar: BarTone }>;

const MARK_LABEL = { done: "tasks.taskDone", next: "tasks.taskNext", pending: "tasks.taskPending" } as const;

function MarkIcon({ mark }: { mark: TaskMark }) {
  const label = t(MARK_LABEL[mark]);
  if (mark === "done") return <CircleCheck role="img" aria-label={label} className="size-4 flex-none text-ok" />;
  if (mark === "next") return <CircleDot role="img" aria-label={label} className="size-4 flex-none text-acc" />;
  return <Circle role="img" aria-label={label} className="size-4 flex-none text-faint" />;
}

/** Short commit hash of a task. With `open`, a button that opens the commit (HIS-04); inside
 *  the task row, which is itself a button, it stays a label. */
export function CommitChip({ hash, open = false }: { hash: string; open?: boolean }) {
  const chip = (
    <Chip tone="acc" mono>
      {hash}
    </Chip>
  );
  if (!open) return <span {...tooltipProps(t("tasks.commit", { hash }))}>{chip}</span>;
  const onClick = () => {
    const d = useSpecView.getState().detail;
    const id = d ? displayed(d)?.id : undefined;
    if (id !== undefined) void useHistory.getState().openCommit(id, hash);
  };
  return (
    <button type="button" className="inline-flex min-h-6 items-center rounded-[var(--radius-sm)]" {...tooltipProps(t("tasks.commit", { hash }))} aria-label={t("history.commitLabel", { hash })} onClick={onClick}>
      {chip}
    </button>
  );
}

/** Annotation of a task line, such as "aguardando revisão visual"; never part of the title. */
/** Why the checkboxes of this view cannot be used now, if they are on at all. */
function useCheckboxBlock(view: TasksView | null): string | null {
  const editingTasks = useEditor((s) => s.dirty && s.buffer?.name === "tasks.md");
  if (!view?.checkbox) return null;
  if (view.locked) return errorText(view.locked);
  if (editingTasks) return t("tasks.checkboxDirty");
  return null;
}

/** Gate of a task row: the outcome of its last run as a distinct shape (passed, failed, unknown,
 *  or not run yet), never colour alone. Under 520 px of card it is the icon only, with the
 *  accessible name and the tooltip saying level and outcome in words (UX-04, TSK-02); with room,
 *  the level shows beside it. The width is the card's (container query), not the window's: the
 *  app zooms (T31). */
export function GateCell({ task, gate }: { task: Task; gate: string | null }) {
  const gates = useTasks((s) => s.gates);
  const ran = gateRunOf(task.commits, gates);
  if (!gate && !ran) return <span aria-hidden="true" className="hidden w-16 flex-none @[520px]:block" />;
  const level = gate ?? ran?.run.level ?? "";
  const outcome = ran?.run.outcome;
  const label = t("tasks.gateRun", { level, status: outcome ? outcomeText(outcome) : t("tasks.gateNotRun") });
  const icon = outcome ? <OutcomeIcon outcome={outcome} className="size-3.5" /> : <CircleDashed aria-hidden="true" className="size-3.5 flex-none text-faint" />;
  return (
    <span role="img" aria-label={label} data-gate={outcome ?? "none"} className="flex flex-none justify-end @[520px]:w-16" {...tooltipProps(label)}>
      <span className="flex size-5 items-center justify-center @[520px]:hidden">{icon}</span>
      <span className="hidden @[520px]:inline-flex">
        <Chip tone={outcome === "failed" ? "err" : "neutral"} icon={icon}>
          {level}
        </Chip>
      </span>
    </span>
  );
}

function TaskRow({ task, mark, selected, gate, keys }: { task: Task; mark: TaskMark; selected: boolean; gate: string | null; keys: RowKeys }) {
  const select = useTasks((s) => s.select);
  const view = useTasks((s) => s.view);
  const toggle = useTasks((s) => s.toggle);
  const toggling = useTasks((s) => s.toggling);
  const block = useCheckboxBlock(view);
  const checkbox = view?.checkbox ?? false;
  const { onKeyDown: rove, ...item } = keys(task);
  // Space on the row is the checkbox (KTS-02): the box itself leaves the tab order, so the list
  // keeps one tab stop; Enter and a click open the task's detail.
  const onKeyDown = (e: ReactKeyboardEvent<HTMLElement>) => {
    if (e.key === " " && !e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey) {
      e.preventDefault();
      if (!e.repeat) void toggleFromKey(task, e.currentTarget);
      return;
    }
    if (isNextKey(e.nativeEvent)) return;
    rove(e);
  };
  return (
    <div
      className={cx(
        "flex min-h-10 w-full min-w-0 items-center rounded-[var(--radius-md)] border",
        selected ? "border-acc bg-acc-bg/40" : "border-transparent hover:bg-raise",
      )}
    >
      {checkbox ? (
        // A real checkbox when the project opted in (CHK-01); it writes only the box (CHK-02).
        // Why it is off is the tooltip of a wrapper: a disabled control gets no pointer events.
        <span className="ml-2.5 flex flex-none @[560px]:ml-3" {...tooltipProps(block ?? t("layout.withShortcut", { label: t("shortcuts.tasks.toggleTip"), keys: keysText("tasksToggle") }))}>
          <input
            type="checkbox"
            tabIndex={-1}
            checked={task.done}
            disabled={block !== null || toggling !== null}
            aria-label={t("tasks.toggle", { id: task.id, title: task.title })}
            onChange={() => void toggle(task)}
            className="size-4 accent-[var(--acc)] disabled:pointer-events-none"
          />
        </span>
      ) : null}
      <button
        type="button"
        aria-current={selected ? "true" : undefined}
        data-task-id={task.id}
        aria-keyshortcuts={checkbox ? ariaKeys("tasksToggle") : undefined}
        {...item}
        onKeyDown={onKeyDown}
        // Holding Space must not click the row (a button activates on keyup).
        onKeyUp={(e) => {
          if (e.key === " ") e.preventDefault();
        }}
        onClick={() => {
          select(task.id);
          openDetail();
        }}
        className="flex min-h-10 w-full min-w-0 items-center gap-2 px-2.5 py-1.5 text-left @[560px]:gap-3 @[560px]:px-3"
      >
        {checkbox ? null : <MarkIcon mark={mark} />}
        <span className="w-10 flex-none font-code text-xs text-muted">{task.id}</span>
        {/* The title comes first (RL-01): a note goes under it while the card is narrow, and only
            beside it, capped, when there is room for both (a 960 px window left the title with 3 to
            5 characters next to the note). Marks render (RL-04). */}
        <span data-title-stack className="flex min-w-0 flex-1 basis-24 flex-col items-start gap-0.5 @[720px]:flex-row @[720px]:items-center @[720px]:gap-3">
          <span data-title className="w-full min-w-0 truncate @[720px]:w-auto @[720px]:flex-1" {...tooltipProps(stripMd(task.title))}>
            <InlineMd plain text={task.title} />
          </span>
          {task.note ? (
            <span data-note className="flex max-w-full min-w-0 @[720px]:max-w-[40%] @[720px]:flex-none">
              <NoteBadge note={task.note} category={task.category} />
            </span>
          ) : null}
        </span>
        {task.requirements.length > 0 ? (
          // Gives way before the title: shows the chips that fit and "+N" (DEB-04).
          <ChipList items={task.requirements} maxChars={16} label={t("tasks.requirementsList", { list: task.requirements.join(", ") })} />
        ) : null}
        {/* A narrow card keeps the room for the title: the hash is in the task panel too (RL-01). */}
        <span className="hidden flex-none justify-center gap-1 font-code text-xs @[400px]:flex @[520px]:min-w-16">
          {task.commits.length > 0 ? (
            task.commits.map((hash) => <CommitChip key={hash} hash={hash} />)
          ) : (
            <span className="text-faint" aria-label={t("tasks.noHash")}>
              —
            </span>
          )}
        </span>
        <GateCell task={task} gate={gate} />
      </button>
    </div>
  );
}

function PhaseCard({ phase, index, next, filter, keys }: { phase: PhaseView; index: number; next: string | null; filter: TaskFilter; keys: RowKeys }) {
  const view = useTasks((s) => s.view);
  const expanded = useTasks((s) => s.expanded.has(phaseKey(phase, index)));
  const toggle = useTasks((s) => s.togglePhase);
  const selected = useTasks((s) => s.selected);
  const st = STATE[phase.state];
  const title = phase.number === null ? t("tasks.implicitPhase") : t("tasks.phaseTitle", { n: phase.number, title: phase.title });
  const tasks = filter === "pending" ? phase.tasks.filter((x) => !x.done) : phase.tasks;
  const done = new Set(phase.tasks.filter((x) => x.done).map((x) => x.id));
  const gateOf = (id: string) => fieldText(view?.details.find((d) => d.id === id), "Gate");
  return (
    <section className="@container rounded-[var(--radius-lg)] border border-line bg-panel">
      <h3 className="m-0">
        <button
          type="button"
          aria-expanded={expanded}
          aria-label={expanded ? t("tasks.collapse", { title }) : t("tasks.expand", { title })}
          onClick={() => toggle(phaseKey(phase, index))}
          // Narrow cards stack it: the title on its own row (up to two lines), then counter, bar and
          // state; from 480 px on, one 40 px row (RL-02).
          className="flex w-full flex-col gap-1.5 px-4 py-2.5 text-left @[480px]:h-10 @[480px]:flex-row @[480px]:items-center @[480px]:gap-3 @[480px]:py-0"
        >
          <span className="flex min-w-0 items-start gap-3 @[480px]:flex-1 @[480px]:items-center">
            {expanded ? (
              <ChevronDown aria-hidden="true" className="mt-[3px] size-3.5 flex-none text-faint @[480px]:mt-0" />
            ) : (
              <ChevronRight aria-hidden="true" className="mt-[3px] size-3.5 flex-none text-faint @[480px]:mt-0" />
            )}
            <span className="line-clamp-2 min-w-0 flex-1 text-sm font-semibold [overflow-wrap:anywhere] @[480px]:line-clamp-1" aria-hidden="true" {...tooltipProps(stripMd(title))}>
              <InlineMd plain text={title} />
            </span>
          </span>
          <span className="flex flex-none items-center gap-3 pl-[26px] @[480px]:pl-0">
            <span className="font-code text-xs text-muted" aria-hidden="true">
              {t("tasks.count", { done: phase.done, total: phase.total })}
            </span>
            <ProgressBar done={phase.done} total={phase.total} tone={st.bar} width={80} label={t("progress.label", { n: phase.total, done: phase.done, total: phase.total })} />
            <Chip tone={st.tone} icon={phase.state === "complete" ? <Check aria-hidden="true" className="size-3" /> : undefined}>
              {t(st.label)}
            </Chip>
          </span>
        </button>
      </h3>
      {expanded ? (
        <div className="@container flex flex-col gap-1 px-3 pb-3">
          {phase.diagram.length > 0 ? (
            <div role="group" aria-label={t("tasks.diagram")} className="flex flex-col gap-1.5 px-2 pb-2">
              {phase.diagram.map((chain, ci) => (
                <div key={ci} className="flex flex-wrap items-center gap-1.5">
                  {chain.map((id, i) => (
                    // Chip and the arrow after it wrap together: a line ends in "›" and the next one
                    // starts with a chip, never with an orphan arrow or a lone id (RL-11).
                    <span key={`${id}-${i}`} className="flex items-center gap-1.5">
                      <Chip mono tone={done.has(id) ? "ok" : id === next ? "acc" : "neutral"}>
                        {id}
                      </Chip>
                      {i < chain.length - 1 ? <ChevronRight aria-hidden="true" className="size-3 text-faint" /> : null}
                    </span>
                  ))}
                </div>
              ))}
            </div>
          ) : null}
          {tasks.map((task) => (
            <TaskRow key={`${task.id}-${task.line}`} task={task} mark={markOf(task, next)} selected={task.id === selected} gate={gateOf(task.id)} keys={keys} />
          ))}
        </div>
      ) : null}
    </section>
  );
}

/** Whether the checkboxes write, and why not when they cannot (CHK-01, CHK-04, SAV-11). */
function CheckboxState({ view }: { view: TasksView }) {
  const block = useCheckboxBlock(view);
  const changed = useTasks((s) => s.changedNotice);
  const toggleError = useTasks((s) => s.toggleError);
  const dismiss = useTasks((s) => s.dismissChanged);
  return (
    <>
      {!view.checkbox ? (
        <Chip icon={<Lock aria-hidden="true" className="size-3" />}>{t("tasks.readOnly")}</Chip>
      ) : block ? (
        <Chip tone="warn" icon={<Lock aria-hidden="true" className="size-3" />}>
          {block}
        </Chip>
      ) : (
        <Chip tone="acc">{t("tasks.checkboxOn")}</Chip>
      )}
      {changed || toggleError ? (
        <span role="status" className="flex items-center gap-1.5 text-[12px] text-warn">
          {toggleError ? <ErrorText error={toggleError} /> : t("tasks.changedOnDisk")}
          <IconButton label={t("live.dismiss")} icon={<X className="size-3" />} onClick={dismiss} className="size-6 text-warn" />
        </span>
      ) : null}
    </>
  );
}

/** "Ir para a próxima (Txx)": selects R1, opens its phase and scrolls the list to it (TSK-04).
 *  With no next task it stays in the tab order, marked `aria-disabled` and saying why, instead
 *  of vanishing or going silent. */
export function NextButton({ view }: { view: TasksView }) {
  const reveal = useTasks((s) => s.revealTask);
  const why = useId();
  // R1 comes from the core, the same rule as the status strip (A4).
  const next = view.next;
  if (next) {
    return (
      <Button onClick={() => reveal(next)} icon={<ArrowDownToLine aria-hidden="true" className="size-3.5" />}>
        {t("tasks.goNext", { id: next })}
      </Button>
    );
  }
  const reason = view.total === 0 ? t("tasks.noNextEmpty") : t("tasks.noNextDone");
  return (
    <>
      <Button aria-disabled="true" aria-describedby={why} {...tooltipProps(reason)} icon={<ArrowDownToLine aria-hidden="true" className="size-3.5" />} className="aria-disabled:cursor-not-allowed aria-disabled:opacity-60 aria-disabled:hover:bg-panel">
        {t("tasks.goNextNone")}
      </Button>
      <span id={why} className="sr-only">
        {reason}
      </span>
    </>
  );
}

/** Brings the row of a revealed task into view and focuses it, scrolling only the list (never
 *  `scrollIntoView`, RL-08). Waits for the row: the phase may open, or the tasks arrive, after
 *  the request. */
function useReveal(scroller: RefObject<HTMLDivElement | null>): void {
  const reveal = useTasks((s) => s.reveal);
  const view = useTasks((s) => s.view);
  const expanded = useTasks((s) => s.expanded);
  const filter = useTasks((s) => s.filter);
  useEffect(() => {
    const el = scroller.current;
    if (!reveal || !el) return;
    const row = [...el.querySelectorAll<HTMLElement>("[data-task-id]")].find((r) => r.dataset.taskId === reveal.id);
    if (!row) return;
    row.focus({ preventScroll: true });
    scrollWithin(el, row, "center");
    useTasks.getState().revealed(reveal.seq);
  }, [reveal, view, expanded, filter, scroller]);
}

/** `tasks.md` with no task line: why the list is empty and what makes tasks appear (UX-09). */
export function TasksEmpty() {
  return (
    <div className="flex flex-col items-start gap-1.5 py-4">
      <ListChecks aria-hidden="true" className="size-5 text-faint" />
      <p className="m-0 text-[13px] font-semibold">{t("tasks.noTasks")}</p>
      <p className="m-0 text-[12.5px] text-muted">{t("tasks.noTasksHint")}</p>
    </div>
  );
}

/** `gates.jsonl` exists but could not be read: the tasks stay, without their gate marks. Not a
 *  failure of the gate, so `--warn`, never `--err` (UX-09). */
function GatesNotice() {
  const error = useTasks((s) => s.gatesError);
  const reload = useTasks((s) => s.reload);
  if (!error) return null;
  return (
    <div role="alert" className="flex flex-none flex-wrap items-center gap-2 border-b border-line px-6 py-2 text-[12.5px] text-warn">
      <FileQuestion aria-hidden="true" className="size-4 flex-none" />
      <span className="min-w-0">
        {t("tasks.gatesUnreadable", { reason: errorText(error) })} <span className="text-muted">{t("tasks.gatesUnreadableHint")}</span>
      </span>
      <Button onClick={() => void reload()} icon={<RotateCw aria-hidden="true" className="size-3.5" />} className="h-7 px-2 text-[12px]">
        {t("tasks.retry")}
      </Button>
    </div>
  );
}

/** `tasks.md` by phase (TSK-01..03); checkboxes only when the project opted in (CHK-01). */
export function TasksPanel({ view }: { view: TasksView }) {
  const filter = useTasks((s) => s.filter);
  const setFilter = useTasks((s) => s.setFilter);
  const scroller = useRef<HTMLDivElement>(null);
  useReveal(scroller);
  const keys = useTaskKeys(view, scroller);
  // R1 comes from the core, the same rule as the status strip (A4).
  const next = view.next;
  const phasesDone = view.phases.filter((p) => p.state === "complete").length;
  const visible = filter === "pending" ? view.phases.filter((p) => p.tasks.some((x) => !x.done)) : view.phases;
  return (
    <>
      <div className="flex min-h-12 flex-none flex-wrap items-center gap-2.5 border-b border-line px-6 py-2">
        <span className="font-code text-[13px] font-semibold">
          {t("tasks.count", { done: view.done, total: view.total })}
          <span className="ml-1 font-sans text-xs font-normal text-muted">{t("tasks.word", { n: view.total })}</span>
        </span>
        <ProgressBar done={view.done} total={view.total} tone={view.done === view.total ? "ok" : "acc"} width={180} label={t("progress.label", { n: view.total, done: view.done, total: view.total })} />
        <Chip>{t("tasks.phasesDone", { done: phasesDone, total: view.phases.length })}</Chip>
        <CheckboxState view={view} />
        <div className="flex-1" />
        <NextButton view={view} />
        <Segmented
          label={t("tasks.filterLabel")}
          value={filter}
          onChange={setFilter}
          options={[
            { value: "all", label: t("tasks.all") },
            { value: "pending", label: t("tasks.pending") },
          ]}
        />
      </div>
      <GatesNotice />
      <div
        ref={scroller}
        data-tasks-list
        // Focus lands here only when the last row it was on left the list (see useTaskKeys).
        tabIndex={-1}
        onKeyDown={(e) => {
          if (!isNextKey(e.nativeEvent)) return;
          e.preventDefault();
          goNext();
        }}
        className="min-h-0 flex-1 overflow-y-auto"
      >
        <div data-tasks-column className={cx(TASKS_COLUMN, "pt-5 pb-24")}>
          {view.phases.length === 0 ? <TasksEmpty /> : null}
          {visible.map((p) => {
            const index = view.phases.indexOf(p);
            return <PhaseCard key={phaseKey(p, index)} phase={p} index={index} next={next} filter={filter} keys={keys} />;
          })}
        </div>
      </div>
      <TasksLive />
    </>
  );
}

/** What the keyboard did, for screen readers (a toggle, the next task, why nothing happened). */
function TasksLive() {
  const message = useTasksLive((s) => s.message);
  useEffect(() => () => useTasksLive.setState({ message: null }), []);
  return (
    <div data-tasks-live aria-live="polite" aria-atomic="true" className="sr-only">
      {message ? <span key={message.seq}>{message.text}</span> : null}
    </div>
  );
}

/** The roving focus of the task rows (B4c, KTS-01): one tab stop on the selected task (or the
 *  first), ↑/↓, Home and End without wrapping, and the focus kept when its row leaves the list,
 *  as when a task checked by Space is hidden by "Pendentes": the next row of its phase, else
 *  the one before, else the nearest row, else the list itself (KSB-02). */
function useTaskKeys(view: TasksView, scroller: RefObject<HTMLDivElement | null>): RowKeys {
  const expanded = useTasks((s) => s.expanded);
  const filter = useTasks((s) => s.filter);
  const selectedId = useTasks((s) => s.selected);
  const entries = taskEntries(view.phases, expanded, filter);
  const ids = entries.map((e) => e.id);
  const selected = ids.find((id) => selectedId !== null && id.startsWith(`${selectedId}@`)) ?? null;
  const roving = useRovingFocus<string>({ items: ids, selected, orientation: "vertical", loop: false, followFocus: false });
  const focused = useRef<{ id: string; node: HTMLElement } | null>(null);
  const before = useRef<ListEntry[]>(entries);

  useLayoutEffect(() => {
    const prev = before.current;
    before.current = entries;
    const f = focused.current;
    if (!f || f.node.isConnected) return;
    focused.current = null;
    const active = document.activeElement;
    if (active && active !== document.body && active.isConnected) return;
    const target = focusAfterRemoval(prev, f.id, new Set(ids)) ?? ids[0];
    if (target !== undefined) roving.focus(target);
    else scroller.current?.focus({ preventScroll: true });
  });

  return (task) => {
    const id = taskItem(task);
    const item = roving.item(id);
    return {
      ...item,
      onFocus: (e) => {
        item.onFocus();
        focused.current = { id, node: e.currentTarget };
      },
      // Leaving for another element forgets the row; a removed row keeps it until the effect
      // above has moved the focus on.
      onBlur: (e) => {
        const node = e.currentTarget;
        queueMicrotask(() => {
          if (focused.current?.node === node && node.isConnected && document.activeElement !== node) focused.current = null;
        });
      },
    };
  };
}
