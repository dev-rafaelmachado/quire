import { ArrowLeft, CircleCheck, CircleDashed, ClipboardCopy, FileQuestion, HelpCircle, Lock, PartyPopper, X } from "lucide-react";
import type { ReactNode } from "react";
import { useOverContent } from "../../app/columns";
import { t } from "../../lib/i18n";
import { failureReason } from "../../lib/i18n/errors";
import type { TasksView } from "../../lib/ipc";
import { Button, Chip, IconButton, ProgressBar, tooltipProps } from "../../ui";
import { CommitChip, NextButton, TasksEmpty } from "./TasksPanel";
import { DetailSkeleton } from "./states";
import { useCopyContext } from "../copy-context/store";
import { useSpecStatus } from "../spec-status/store";
import { NoteBadge } from "../spec-view/state";
import { dependsOn, fieldItems, fieldList, fieldText, gateRunOf, markOf, phaseKey } from "./model";
import { InlineMd, stripMd } from "../../lib/markdown/InlineMd";
import { useTasks } from "./store";
import { useReferences } from "../references/store";
import { OutcomeIcon, outcomeText } from "../logs-view/outcome";

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-1.5">
      <h4 className="m-0 text-[11px] font-semibold tracking-[.06em] text-faint uppercase">{label}</h4>
      {children}
    </div>
  );
}

/** Right column of the tasks tab: the selected task's detail section (TSK-04) or, with no task
 *  selected, one of three states that never overlap (TSK-01): no task at all, every task done
 *  (the summary), or the phases with their counts. Never an empty 320 px column. */
export function TaskDetailPanel() {
  const view = useTasks((s) => s.view);
  const selected = useTasks((s) => s.selected);
  const gates = useTasks((s) => s.gates);
  const loading = useTasks((s) => s.loading);
  const instanceId = useTasks((s) => s.instanceId);
  const close = useTasks((s) => s.clearSelection);
  const overContent = useOverContent();
  if (!view) return loading ? <DetailSkeleton /> : null;
  if (!selected) {
    if (view.total === 0) {
      return (
        <section aria-label={t("tasks.summary")} data-tasks-state="empty" className="flex min-h-0 flex-1 flex-col px-4 pt-2">
          <TasksEmpty />
        </section>
      );
    }
    // R1 comes from the core: no next task means every task is done (A4).
    return view.next === null ? <AllDone view={view} /> : <PhasesOverview view={view} />;
  }
  const checkbox = view.checkbox;
  const task = view.phases.flatMap((p) => p.tasks).find((x) => x.id === selected);
  const detail = view.details.find((d) => d.id === selected);
  // R1 comes from the core (`TasksDoc::next_task`), the same rule as the status strip (A4).
  const next = view.next;
  const allTasks = new Map(view.phases.flatMap((p) => p.tasks).map((x) => [x.id, x]));
  const mark = task ? markOf(task, next) : "pending";
  const where = fieldText(detail, "Onde");
  const deps = dependsOn(detail);
  const reqs = task?.requirements ?? [];
  const ready = fieldItems(detail, "Pronto quando");
  const tests = fieldList(detail, "Testes");
  const what = fieldText(detail, "What");
  const commits = task?.commits ?? [];
  // The last commit of the task is the one its gate ran on; earlier ones are looked up too.
  const ran = gateRunOf(commits, gates);
  const gated = ran?.hash;
  const gate = ran?.run;
  return (
    <section aria-label={t("tasks.detail")} className="flex min-h-0 flex-1 flex-col">
      <div className="flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto px-4 pt-4 pb-4">
        <div className="flex flex-wrap items-center gap-2">
          {/* Back to the summary of the tasks (TSK-01): without it, a selection could never be
              undone and the phases overview would be out of reach. Over the content it is an arrow:
              the only X there closes the panel (LZO-04). */}
          {overContent ? <IconButton label={t("tasks.backToSummary")} tip={t("tasks.backToSummary")} icon={<ArrowLeft className="size-3.5" />} onClick={close} className="-ml-1.5" /> : null}
          <Chip mono>{selected}</Chip>
          <Chip tone={mark === "done" ? "ok" : mark === "next" ? "acc" : "neutral"}>
            {t(mark === "done" ? "tasks.taskDone" : mark === "next" ? "tasks.taskNext" : "tasks.taskPending")}
          </Chip>
          {commits.map((hash) => (
            <CommitChip key={hash} hash={hash} open />
          ))}
          {overContent ? null : <IconButton label={t("tasks.closeDetail")} tip={t("tasks.closeDetailTip")} icon={<X className="size-3.5" />} onClick={close} className="ml-auto" />}
        </div>
        {task?.note ? (
          <div>
            <NoteBadge note={task.note} category={task.category} />
          </div>
        ) : null}
        <h3 className="m-0 text-base leading-snug font-semibold [overflow-wrap:anywhere]">
          <InlineMd text={task?.title ?? detail?.title ?? ""} />
        </h3>
        {instanceId !== null ? (
          // The preview of this task's context (SKI-44); nothing is copied by the click itself.
          <Button
            data-copy-context="task"
            icon={<ClipboardCopy aria-hidden="true" className="size-3.5" />}
            onClick={() => useCopyContext.getState().show({ instanceId, target: { kind: "task", id: selected }, name: selected })}
            className="-mt-2 flex-none self-start"
          >
            {t("copyContext.open")}
          </Button>
        ) : null}
        {!detail ? <p className="m-0 text-[12.5px] text-muted">{t("tasks.noDetail", { id: selected })}</p> : null}
        {what ? (
          <Field label={t("tasks.what")}>
            <p className="m-0 text-[12.5px] text-muted [overflow-wrap:anywhere]">
              <InlineMd text={what} />
            </p>
          </Field>
        ) : null}
        {where ? (
          <Field label={t("tasks.where")}>
            <span className="font-code text-xs break-all text-acc">{where}</span>
          </Field>
        ) : null}
        {deps.length > 0 ? (
          <Field label={t("tasks.dependsOn")}>
            <div className="flex flex-wrap gap-1">
              {deps.map((d) => (
                <Chip key={d} mono tone={allTasks.get(d)?.done ? "ok" : "neutral"} icon={allTasks.get(d)?.done ? <CircleCheck aria-hidden="true" className="size-3" /> : undefined}>
                  {d}
                </Chip>
              ))}
            </div>
          </Field>
        ) : null}
        {reqs.length > 0 ? (
          <Field label={t("tasks.requirement")}>
            <div className="flex min-w-0 flex-wrap gap-1">
              {reqs.map((r) => (
                // A requirement leads to its criterion in spec.md (REF-04).
                <button
                  key={r}
                  type="button"
                  aria-label={t("references.follow", { key: r })}
                  {...tooltipProps(t("references.follow", { key: r }))}
                  className="flex min-h-6 max-w-full min-w-0 items-center rounded-[var(--radius-sm)] text-left focus-visible:outline-2 focus-visible:outline-acc"
                  onClick={() => void useReferences.getState().followRequirement(r)}
                >
                  <Chip tone="acc" mono block>
                    {r}
                  </Chip>
                </button>
              ))}
            </div>
          </Field>
        ) : null}
        {ready.length > 0 ? (
          <Field label={t("tasks.readyWhen")}>
            <ul className="m-0 flex list-none flex-col gap-1.5 p-0">
              {ready.map((item) => (
                <li key={item} className="flex items-start gap-2 text-[12.5px]">
                  <input type="checkbox" disabled checked={task?.done ?? false} aria-label={stripMd(item)} className="mt-0.5 accent-[var(--acc)]" />
                  <span className="min-w-0 [overflow-wrap:anywhere]">
                    <InlineMd text={item} />
                  </span>
                </li>
              ))}
            </ul>
          </Field>
        ) : null}
        {tests.length > 0 ? (
          <Field label={t("tasks.tests")}>
            <div className="flex min-w-0 flex-wrap gap-1">
              {tests.map((x) => (
                <Chip key={x} block>
                  <InlineMd plain text={x} />
                </Chip>
              ))}
            </div>
          </Field>
        ) : null}
        {fieldText(detail, "Gate") || gate ? (
          // The outcome in words: the row shows it as an icon only in a narrow card (TSK-02).
          <Field label={t("tasks.gate")}>
            <div className="flex flex-wrap items-center gap-2">
              {fieldText(detail, "Gate") ? <Chip block>{fieldText(detail, "Gate")}</Chip> : null}
              {gate ? (
                <span data-gate-detail className="flex items-center gap-1.5 text-xs text-muted">
                  <OutcomeIcon outcome={gate.outcome} className="size-3.5" />
                  <span className={gate.outcome === "failed" ? "text-err" : undefined}>
                    {t("tasks.lastGate", {
                      level: gate.level ?? "",
                      hash: gated ?? "",
                      status: outcomeText(gate.outcome),
                    })}
                  </span>
                </span>
              ) : (
                <span data-gate-detail className="flex items-center gap-1.5 text-xs text-muted">
                  <CircleDashed aria-hidden="true" className="size-3.5 flex-none text-faint" />
                  {t("tasks.gateNotRun")}
                </span>
              )}
            </div>
          </Field>
        ) : null}
      </div>
      <p className="m-0 flex flex-none items-start gap-2 border-t border-line px-4 py-3 text-xs text-faint">
        <Lock aria-hidden="true" className="mt-0.5 size-3 flex-none" />
        {checkbox ? t("tasks.checkboxNote") : t("tasks.readOnlyNote")}
      </p>
    </section>
  );
}

/** The phases with their counts, when tasks are pending and none is selected (TSK-01). */
function PhasesOverview({ view }: { view: TasksView }) {
  return (
    <section aria-label={t("tasks.summary")} data-tasks-state="phases" className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-4 pt-4 pb-4">
      <h3 className="m-0 text-[11px] font-semibold tracking-[.06em] text-faint uppercase">{t("tasks.phases")}</h3>
      <ul className="m-0 flex list-none flex-col gap-2.5 p-0">
        {view.phases.map((p, i) => {
          const title = p.number === null ? t("tasks.implicitPhase") : t("tasks.phaseTitle", { n: p.number, title: p.title });
          const state = p.state === "complete" ? "tasks.phaseComplete" : p.state === "inProgress" ? "tasks.phaseInProgress" : "tasks.phasePending";
          return (
            <li key={phaseKey(p, i)} className="flex flex-col gap-1">
              <span className="line-clamp-2 text-[12.5px] font-medium [overflow-wrap:anywhere]" {...tooltipProps(stripMd(title))}>
                <InlineMd plain text={title} />
              </span>
              <span className="flex items-center gap-2">
                <span className="font-code text-xs text-muted">{t("tasks.count", { done: p.done, total: p.total })}</span>
                <ProgressBar done={p.done} total={p.total} tone={p.state === "complete" ? "ok" : p.state === "inProgress" ? "acc" : "faint"} width={64} label={t("progress.label", { n: p.total, done: p.done, total: p.total })} />
                <Chip tone={p.state === "complete" ? "ok" : p.state === "inProgress" ? "acc" : "neutral"}>{t(state)}</Chip>
              </span>
            </li>
          );
        })}
      </ul>
      <div>
        <NextButton view={view} />
      </div>
    </section>
  );
}

/** The last gate by R2, as the status strip reads it (the UI has no rule of its own, A4). */
function LastGate({ instanceId }: { instanceId: number | null }) {
  const mine = useSpecStatus((s) => s.instanceId !== null && s.instanceId === instanceId);
  const status = useSpecStatus((s) => (mine ? s.status : null));
  const error = useSpecStatus((s) => (mine ? s.error : null));
  const gate = status?.gate;
  if (!gate) {
    return error ? (
      <p className="m-0 text-xs text-muted">{t("tasks.gateUnavailable")}</p>
    ) : (
      <p aria-busy="true" className="m-0 text-xs text-muted">
        {t("tasks.gateLoading")}
      </p>
    );
  }
  switch (gate.kind) {
    case "missing":
    case "empty":
      return (
        <p className="m-0 flex items-center gap-1.5 text-xs text-muted">
          <CircleDashed aria-hidden="true" className="size-3.5 flex-none text-faint" />
          {t("logs.noGates")}
        </p>
      );
    case "unreadable":
      return (
        <p className="m-0 flex items-center gap-1.5 text-xs text-warn">
          <FileQuestion aria-hidden="true" className="size-3.5 flex-none" />
          {t("logs.unreadable", { reason: failureReason(gate.reason) })}
        </p>
      );
    case "read": {
      const { last } = gate;
      return (
        <p data-last-gate={last.outcome} className="m-0 flex items-start gap-1.5 text-xs text-muted">
          <OutcomeIcon outcome={last.outcome} className="mt-px size-3.5" />
          <span className={last.outcome === "failed" ? "text-err" : undefined}>
            {t("tasks.lastRun", { level: last.level ?? "", hash: (last.head ?? "").slice(0, 7), status: outcomeText(last.outcome) })}
          </span>
        </p>
      );
    }
  }
}

/** Right column when every task is done and none is selected: says so, with the last gate by R2
 *  and the commits of the tasks, instead of an empty 320 px column (RL-13, TSK-01). A done task
 *  without a commit cannot be verified (P4), so the summary counts those. */
function AllDone({ view }: { view: TasksView }) {
  const instanceId = useTasks((s) => s.instanceId);
  const tasks = view.phases.flatMap((p) => p.tasks);
  const commits = [...new Set(tasks.flatMap((x) => x.commits))];
  const unverifiable = tasks.filter((x) => x.done && x.commits.length === 0).length;
  return (
    <section aria-label={t("tasks.summary")} data-tasks-state="done" className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-4 pt-6 pb-4">
      <div className="flex flex-col gap-2">
        <PartyPopper aria-hidden="true" className="size-5 text-ok" />
        <h3 className="m-0 text-base font-semibold">{t("tasks.allDone")}</h3>
        <p className="m-0 text-[12.5px] text-muted">{t("tasks.allDoneHint")}</p>
      </div>
      <Field label={t("tasks.lastGateTitle")}>
        <LastGate instanceId={instanceId} />
      </Field>
      <Field label={t("tasks.commitsTitle")}>
        {commits.length > 0 ? (
          <>
            <p className="m-0 text-xs text-muted">{t("tasks.commits", { n: commits.length })}</p>
            <div className="flex flex-wrap gap-1">
              {commits.map((hash) => (
                <CommitChip key={hash} hash={hash} open />
              ))}
            </div>
          </>
        ) : (
          <p className="m-0 text-xs text-muted">{t("tasks.noCommits")}</p>
        )}
        {unverifiable > 0 ? (
          <p className="m-0 flex items-center gap-1.5 text-xs text-muted">
            <HelpCircle aria-hidden="true" className="size-3.5 flex-none" />
            {t("tasks.unverifiable", { n: unverifiable })}
          </p>
        ) : null}
      </Field>
    </section>
  );
}
