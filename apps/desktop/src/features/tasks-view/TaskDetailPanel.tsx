import { CircleCheck, Lock, PartyPopper } from "lucide-react";
import type { ReactNode } from "react";
import { t } from "../../lib/i18n";
import { Chip, tooltipProps } from "../../ui";
import { CommitChip } from "./TasksPanel";
import { NoteBadge } from "../spec-view/state";
import { dependsOn, fieldItems, fieldList, fieldText, gateRunOf, markOf } from "./model";
import { InlineMd, stripMd } from "../../lib/markdown/InlineMd";
import { useTasks } from "./store";
import { useReferences } from "../references/store";
import { outcomeText } from "../logs-view/outcome";

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-1.5">
      <h4 className="m-0 text-[11px] font-semibold tracking-[.06em] text-faint uppercase">{label}</h4>
      {children}
    </div>
  );
}

/** Right column of the tasks tab: the selected task's detail section (TSK-04). */
export function TaskDetailPanel() {
  const view = useTasks((s) => s.view);
  const selected = useTasks((s) => s.selected);
  const gates = useTasks((s) => s.gates);
  if (!view) return null;
  if (!selected) return view.phases.length > 0 && view.next === null ? <AllDone /> : null;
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
        <div className="flex items-center gap-2">
          <Chip mono>{selected}</Chip>
          <Chip tone={mark === "done" ? "ok" : mark === "next" ? "acc" : "neutral"}>
            {t(mark === "done" ? "tasks.taskDone" : mark === "next" ? "tasks.taskNext" : "tasks.taskPending")}
          </Chip>
          {commits.map((hash) => (
            <CommitChip key={hash} hash={hash} open />
          ))}
        </div>
        {task?.note ? (
          <div>
            <NoteBadge note={task.note} category={task.category} />
          </div>
        ) : null}
        <h3 className="m-0 text-base leading-snug font-semibold [overflow-wrap:anywhere]">
          <InlineMd text={task?.title ?? detail?.title ?? ""} />
        </h3>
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
        {fieldText(detail, "Gate") ? (
          <Field label={t("tasks.gate")}>
            <div className="flex flex-wrap items-center gap-2">
              <Chip block>{fieldText(detail, "Gate")}</Chip>
              {gate ? (
                <span className="text-xs text-muted">
                  {t("tasks.lastGate", {
                    level: gate.level ?? "",
                    hash: gated ?? "",
                    status: outcomeText(gate.outcome),
                  })}
                </span>
              ) : null}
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

/** Right column when every task is done and none is selected: says so and shows the last
 *  recorded gate, instead of an empty 320 px column (RL-13). */
function AllDone() {
  const gates = useTasks((s) => s.gates);
  // Runs come newest first by R2 (`get_gates`), so the first is the last gate.
  const last = gates[0];
  return (
    <section aria-label={t("tasks.detail")} className="flex min-h-0 flex-1 flex-col gap-2 px-4 pt-6">
      <PartyPopper aria-hidden="true" className="size-5 text-ok" />
      <h3 className="m-0 text-base font-semibold">{t("tasks.allDone")}</h3>
      <p className="m-0 text-[12.5px] text-muted">{t("tasks.allDoneHint")}</p>
      {last ? (
        <p className="m-0 text-xs text-muted">
          {t("tasks.lastRun", {
            level: last.level ?? "",
            hash: (last.head ?? "").slice(0, 7),
            status: outcomeText(last.outcome),
          })}
        </p>
      ) : null}
    </section>
  );
}
