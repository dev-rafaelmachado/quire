import { CheckCheck, CircleDashed, CircleDot, CircleX, FileQuestion, ListChecks, ShieldCheck, TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";
import { showRight } from "../../app/columns";
import { errorText, failureReason } from "../../lib/i18n/errors";
import { t } from "../../lib/i18n";
import type { CmdError, GateStatus, LastGate, TasksStatus } from "../../lib/ipc";
import { cx, ProgressBar, tooltipProps } from "../../ui";
import { OutcomeIcon, outcomeText } from "../logs-view/outcome";
import { useProblems } from "../problems/store";
import { useReferences } from "../references/store";
import { useTasks } from "../tasks-view/store";
import { guard } from "../unsaved/store";
import { useSpecView } from "../spec-view/store";
import { useSpecStatus } from "./store";

// Each item keeps one height whatever it shows (a skeleton, a value, a failure), so the strip
// never moves the text under it while it loads (BAR-03). Items wrap as whole units on a narrow
// window and shrink to an ellipsis inside, never cut at the edge (BAR-06).
export const ITEM = "flex h-6 min-w-0 max-w-full flex-none items-center";
/** "Próxima Txx" and the next task's title. The title is the least important text of the strip
 *  and gives way first (T16 review, round 2): the item enters the line with its width without the
 *  title (`basis-0` and its min-content, where the title counts for nothing), so the line breaks
 *  only when the items do not fit even without it; then it grows into what is left of the line, up
 *  to its natural width (`max-content`, title included). The free space goes to the title before
 *  the gap that pushes the actions to the right end. Its floor, "Próxima Txx", stays whole and is
 *  far narrower than the narrowest strip. Same height as the others (BAR-03). */
export const NEXT_ITEM = "flex h-6 max-w-[max-content] grow basis-0 items-center";
/** The last gate and the problem count (or their failures): they give way after the next task's
 *  title, and before anything wraps (T23). Like that item, each enters the line with its floor
 *  (`basis-0` and its min-content, where its texts count for little: see `FIT_TEXT`) and grows up
 *  to its natural width; their large `grow` gives them the free space before the title gets any.
 *  Short of their natural width the texts end in an ellipsis; the whole of them is in the tooltip
 *  and the name. Floors: the icon and three letters, or the icons and the numbers of the counts.
 *  With them and "···", the strip keeps one line down to about 400 px. */
export const FIT_ITEM = "flex h-6 max-w-[max-content] grow-[1000] basis-0 items-center";
const BODY = "inline-flex h-6 min-w-0 max-w-full items-center gap-1.5 rounded-[var(--radius-sm)] px-1 text-[12px] text-muted";
const ACTION = cx(BODY, "hover:bg-raise hover:text-text focus-visible:bg-raise");
const ICON = "size-3.5 flex-none";
/** The box of the next task's title: a one-column grid of `minmax(0, max-content)`, so its
 *  min-content width is 0 (the item's floor is "Próxima Txx") and its max-content width is the
 *  title's, at most about 24 characters. It shrinks down to nothing, before any item wraps. */
export const NEXT_TITLE = "grid min-w-0 grid-cols-[minmax(0,max-content)] overflow-hidden";
/** The title itself, cut with an ellipsis; the whole title is in the tooltip and the name. */
export const NEXT_TITLE_TEXT = "max-w-[24ch] truncate";
/** The box of a text of the gate or the problems, like the title's: its min-content is 32 px
 *  (three letters and the ellipsis), its max-content the whole text (T23). */
export const FIT_TEXT = "grid min-w-8 grid-cols-[minmax(0,max-content)] overflow-hidden";
/** The word after a count ("erros", "avisos"): it may go entirely, the number stays (T23). */
export const FIT_WORD = "grid min-w-0 grid-cols-[minmax(0,max-content)] overflow-hidden";

/** A text that gives way, cut with an ellipsis inside its `FIT_TEXT` box. */
function Fit({ box = FIT_TEXT, className, children }: { box?: string; className?: string | undefined; children: ReactNode }) {
  return (
    <span className={box}>
      <span className={cx("truncate", className)}>{children}</span>
    </span>
  );
}

export type StripItem = "progress" | "next" | "gate" | "problems";

/** The box of an item: the gate and the problems give way before anything wraps (T23). */
function boxOf(item: StripItem): string {
  return item === "gate" || item === "problems" ? FIT_ITEM : ITEM;
}

/** A grey bar about as wide as the item it stands for, so the items wrap the same way before
 *  and after they load (BAR-03). The next task's bar has a fixed part for "Próxima Txx" and a
 *  part for the title that gives way first, like the title does; the gate's and the problems'
 *  have the icon's place and a part that gives way like their text (T23). */
function Skeleton({ item, width }: { item: StripItem; width: string }) {
  const bar = "block h-3 animate-pulse rounded bg-raise";
  if (item === "next") {
    return (
      <div data-status-item={item} data-loading="" className={NEXT_ITEM}>
        <span aria-hidden="true" className="flex min-w-0 items-center gap-1.5 px-1">
          <span className={cx(bar, "w-20 flex-none")} />
          <span data-next-title="" className={NEXT_TITLE}>
            <span className={cx(bar, "max-w-full", width)} />
          </span>
        </span>
      </div>
    );
  }
  if (item === "gate" || item === "problems") {
    return (
      <div data-status-item={item} data-loading="" className={FIT_ITEM}>
        <span aria-hidden="true" className="flex min-w-0 items-center gap-1.5 px-1">
          <span className={cx(bar, "size-3.5 flex-none")} />
          <span className={FIT_TEXT}>
            <span className={cx(bar, "max-w-full", width)} />
          </span>
        </span>
      </div>
    );
  }
  return (
    <div data-status-item={item} data-loading="" className={ITEM}>
      <span aria-hidden="true" className={cx("mx-1", bar, width)} />
    </div>
  );
}

/** One item: a button when it leads somewhere, plain text otherwise; the tooltip is the app's. */
function Item({ item, label, tip, onClick, box = boxOf(item), children }: { item: StripItem; label: string; tip: string; onClick?: (() => void) | undefined; box?: string; children: ReactNode }) {
  return (
    <div data-status-item={item} className={box}>
      {onClick ? (
        <button type="button" className={ACTION} aria-label={label} {...tooltipProps(tip)} onClick={onClick}>
          {children}
        </button>
      ) : (
        <span className={BODY} role="img" aria-label={label} {...tooltipProps(tip)}>
          {children}
        </span>
      )}
    </div>
  );
}

function openTasks(taskId?: string): void {
  guard(async () => {
    await useSpecView.getState().selectTab("tasks.md");
    if (taskId !== undefined) useTasks.getState().revealTask(taskId);
  });
}

function openGates(): void {
  guard(() => useSpecView.getState().selectTab("gates.jsonl"));
}

function openProblems(): void {
  useReferences.getState().closePanel();
  useProblems.getState().setOpen(true);
  showRight();
}

function TasksItems({ tasks, canOpen }: { tasks: TasksStatus; canOpen: boolean }) {
  const go = canOpen ? openTasks : undefined;
  switch (tasks.kind) {
    case "missing":
    case "empty":
      return (
        <Item item="progress" label={t("statusStrip.noTasks")} tip={t("statusStrip.noTasksHint")}>
          <ListChecks aria-hidden="true" className={ICON} />
          <span className="truncate">{t("statusStrip.noTasks")}</span>
        </Item>
      );
    case "notApplicable":
      return (
        <Item item="progress" label={t("statusStrip.tasksFreeText")} tip={t("statusStrip.tasksFreeTextHint")} onClick={go && (() => go())}>
          <ListChecks aria-hidden="true" className={ICON} />
          <span className="truncate">{t("statusStrip.tasksFreeText")}</span>
        </Item>
      );
    case "unreadable": {
      const label = t("statusStrip.tasksUnreadableLabel", { reason: failureReason(tasks.reason) });
      return (
        <Item item="progress" label={label} tip={label} onClick={go && (() => go())}>
          <TriangleAlert aria-hidden="true" className={cx(ICON, "text-warn")} />
          <span className="truncate text-warn">{t("statusStrip.tasksUnreadable")}</span>
        </Item>
      );
    }
    case "read": {
      const { done, total, next } = tasks;
      const progress = t("statusStrip.progressLabel", { done, total });
      return (
        <>
          <Item item="progress" label={progress} tip={progress} onClick={go && (() => go())}>
            <ProgressBar done={done} total={total} tone={done === total ? "ok" : "acc"} label={progress} width={40} />
            <span className="truncate tabular-nums">{t("statusStrip.progress", { done, total, n: total })}</span>
          </Item>
          {next ? (
            <Item item="next" box={NEXT_ITEM} label={t("statusStrip.nextLabel", { id: next.id, title: next.title })} tip={`${next.id}: ${next.title}`} onClick={go && (() => go(next.id))}>
              <CircleDot aria-hidden="true" className={cx(ICON, "text-acc")} />
              <span className="flex-none whitespace-nowrap">{t("statusStrip.next", { id: next.id })}</span>
              {next.title ? (
                <span data-next-title="" className={NEXT_TITLE}>
                  <span className={NEXT_TITLE_TEXT}>{next.title}</span>
                </span>
              ) : null}
            </Item>
          ) : (
            <Item item="next" label={t("statusStrip.allDoneLabel")} tip={t("tasks.allDone")} onClick={go && (() => go())}>
              <CheckCheck aria-hidden="true" className={cx(ICON, "text-ok")} />
              <span className="truncate">{t("statusStrip.allDone")}</span>
            </Item>
          )}
        </>
      );
    }
  }
}

/** The fields that identify the run, in full: the tooltip and the accessible name (UX-08). */
export function gateDetail(last: LastGate): string {
  const parts = [t("statusStrip.gateDetail", { outcome: outcomeText(last.outcome) })];
  if (last.level) parts.push(t("statusStrip.gateLevel", { level: last.level }));
  if (last.head) parts.push(t("statusStrip.gateHead", { head: last.head }));
  if (last.ts) parts.push(t("statusStrip.gateWhen", { ts: last.ts }));
  return parts.join(" · ");
}

/** The commit of the last gate, at most 9 characters (the rest is in the tooltip). */
export function shortHead(head: string): string {
  return head.length > 9 ? `${head.slice(0, 8)}…` : head;
}

function GateItem({ gate, canOpen }: { gate: GateStatus; canOpen: boolean }) {
  const go = canOpen ? openGates : undefined;
  switch (gate.kind) {
    case "missing":
    case "empty":
      return (
        <Item item="gate" label={t("statusStrip.noGates")} tip={t("logs.noGates")} onClick={gate.kind === "empty" ? go : undefined}>
          <CircleDashed aria-hidden="true" className={ICON} />
          <Fit>{t("statusStrip.noGates")}</Fit>
        </Item>
      );
    case "unreadable": {
      const label = t("statusStrip.gatesUnreadableLabel", { reason: failureReason(gate.reason) });
      return (
        <Item item="gate" label={label} tip={t("logs.unreadable", { reason: failureReason(gate.reason) })} onClick={go}>
          <FileQuestion aria-hidden="true" className={cx(ICON, "text-warn")} />
          <Fit className="text-warn">{t("statusStrip.gatesUnreadable")}</Fit>
        </Item>
      );
    }
    case "read": {
      const { last } = gate;
      const detail = gateDetail(last);
      return (
        <Item item="gate" label={t("statusStrip.gateLabel", { detail })} tip={detail} onClick={go}>
          <OutcomeIcon outcome={last.outcome} className={ICON} />
          {/* One line, cut from its end when the strip is short of room: the commit goes first,
              then the outcome (T23). */}
          <Fit>
            {t("statusStrip.lastGate")}
            <span className={cx("ml-1.5", last.outcome === "failed" ? "text-err" : last.outcome === "passed" ? "text-ok" : undefined)}>{outcomeText(last.outcome)}</span>
            {last.head ? <span className="ml-1.5 font-code text-faint">{shortHead(last.head)}</span> : null}
          </Fit>
        </Item>
      );
    }
  }
}

function ProblemsItem({ instanceId }: { instanceId: number }) {
  const mine = useProblems((s) => s.instanceId === instanceId);
  const report = useProblems((s) => (mine ? s.report : null));
  const error = useProblems((s) => (mine ? s.error : null));
  if (error) {
    const label = t("statusStrip.lintUnavailableLabel", { reason: errorText(error) });
    return (
      <Item item="problems" label={label} tip={label} onClick={openProblems}>
        <TriangleAlert aria-hidden="true" className={cx(ICON, "text-warn")} />
        <Fit className="text-warn">{t("statusStrip.lintUnavailable")}</Fit>
      </Item>
    );
  }
  if (!report) return <Skeleton item="problems" width="w-30" />;
  const { errorCount: errors, warningCount: warnings } = report;
  if (errors + warnings === 0) {
    return (
      <Item item="problems" label={t("statusStrip.noProblemsLabel")} tip={t("problems.none")} onClick={openProblems}>
        <ShieldCheck aria-hidden="true" className={ICON} />
        <Fit>{t("statusStrip.noProblems")}</Fit>
      </Item>
    );
  }
  const counts = t("problems.badge", { errors: t("problems.errors", { n: errors }), warnings: t("problems.warnings", { n: warnings }) });
  return (
    <Item item="problems" label={t("statusStrip.problemsLabel", { errors: t("problems.errors", { n: errors }), warnings: t("problems.warnings", { n: warnings }) })} tip={counts} onClick={openProblems}>
      {errors > 0 ? (
        <span className="inline-flex min-w-0 items-center text-err">
          <CircleX aria-hidden="true" className={cx(ICON, "mr-1")} />
          <Count text={t("problems.errors", { n: errors })} n={errors} />
        </span>
      ) : null}
      {warnings > 0 ? (
        <span className="inline-flex min-w-0 items-center text-warn">
          <TriangleAlert aria-hidden="true" className={cx(ICON, "mr-1")} />
          <Count text={t("problems.warnings", { n: warnings })} n={warnings} />
        </span>
      ) : null}
    </Item>
  );
}

/** "2 avisos": the number stays, the word gives way (T23). The translated text is split at the
 *  number, wherever the language puts it; a text without it gives way whole. The space between
 *  the number and the word is a margin, which goes with the word. */
function Count({ text, n }: { text: string; n: number }) {
  const at = text.indexOf(String(n));
  if (at < 0) return <Fit>{text}</Fit>;
  const before = text.slice(0, at).trim();
  const after = text.slice(at + String(n).length).trim();
  return (
    <>
      {before ? <Fit box={cx(FIT_WORD, "mr-1")}>{before}</Fit> : null}
      <span className="flex-none">{n}</span>
      {after ? <Fit box={cx(FIT_WORD, "ml-1")}>{after}</Fit> : null}
    </>
  );
}

function Unavailable({ item, error }: { item: StripItem; error: CmdError }) {
  const label = t("statusStrip.unavailableLabel", { reason: errorText(error) });
  return (
    <Item item={item} label={label} tip={label}>
      <TriangleAlert aria-hidden="true" className={cx(ICON, "text-warn")} />
      <Fit className="text-warn">{t("statusStrip.unavailable")}</Fit>
    </Item>
  );
}

/** Progress, "Próxima Txx" (R1), "Último gate" (R2) and the problem count of the copy on
 *  screen, each leading to the task, the gate or the problems panel (BAR-01). Each part loads
 *  and fails on its own (BAR-03, BAR-04). `children` are the actions at the right end. */
export function StatusStrip({ instanceId, tabs, children }: { instanceId: number; tabs: readonly string[]; children?: ReactNode }) {
  const mine = useSpecStatus((s) => s.instanceId === instanceId);
  const status = useSpecStatus((s) => (mine ? s.status : null));
  const error = useSpecStatus((s) => (mine ? s.error : null));
  const lintBusy = useProblems((s) => s.instanceId !== instanceId || (s.report === null && s.error === null));
  const busy = (status === null && error === null) || lintBusy;
  return (
    <div
      role="group"
      aria-label={t("statusStrip.label")}
      aria-busy={busy || undefined}
      data-status-strip
      className="flex min-h-10 flex-none flex-wrap items-center gap-x-3 gap-y-0.5 border-b border-line px-5 py-2"
    >
      {busy ? <span className="sr-only">{t("statusStrip.loading")}</span> : null}
      {error ? (
        <>
          <Unavailable item="progress" error={error} />
          <Unavailable item="gate" error={error} />
        </>
      ) : status === null ? (
        <>
          <Skeleton item="progress" width="w-26" />
          <Skeleton item="next" width="w-32" />
          <Skeleton item="gate" width="w-40" />
        </>
      ) : (
        <>
          <TasksItems tasks={status.tasks} canOpen={tabs.includes("tasks.md")} />
          <GateItem gate={status.gate} canOpen={tabs.includes("gates.jsonl")} />
        </>
      )}
      <ProblemsItem instanceId={instanceId} />
      {children ? <div className="ml-auto flex min-w-0 max-w-full flex-wrap items-center gap-x-2.5 gap-y-1">{children}</div> : null}
    </div>
  );
}
