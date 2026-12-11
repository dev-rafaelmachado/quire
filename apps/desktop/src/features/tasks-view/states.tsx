// Loading and error states of the tasks tab (TSK-06, UX-09): a skeleton with the shape of what
// comes, so nothing jumps when it arrives; a failure says what failed, what still works and
// offers to try again. Never colour alone, and `--err` only for a gate that failed.
import { CircleAlert, RotateCw } from "lucide-react";
import { t } from "../../lib/i18n";
import { errorText } from "../../lib/i18n/errors";
import { useSpecStatus } from "../spec-status/store";
import { Button, cx, ErrorDetail } from "../../ui";
import { useTasks } from "./store";

/** The column of phase cards: the guide's reading width (~736 px, as the rendered Markdown of the
 *  other tabs) plus its 24 px margins, centered in the center column on wide windows (RL-12). The
 *  cards stay at or above 720 px there, where a note goes beside the title (RL-01). */
export const TASKS_COLUMN = "mx-auto flex w-full max-w-[784px] flex-col gap-3 px-6";

export type TasksSurface = "structured" | "loading" | "error" | "plain";

/** What the tasks tab of `instanceId` shows: the phases, a skeleton while they are on their way,
 *  the failure, or the plain markdown (a preset that reads no phases). The strip already knows
 *  when the preset reads no phases, so that case does not flash a skeleton. */
export function useTasksSurface(instanceId: number | undefined): TasksSurface {
  const mine = useTasks((s) => instanceId !== undefined && s.instanceId === instanceId);
  const loading = useTasks((s) => s.loading);
  const failed = useTasks((s) => s.error !== null);
  const structured = useTasks((s) => s.view?.structured ?? false);
  const plain = useSpecStatus((s) => instanceId !== undefined && s.instanceId === instanceId && s.status?.tasks.kind === "notApplicable");
  if (instanceId === undefined) return "plain";
  if (!mine || loading) return plain ? "plain" : "loading";
  if (failed) return "error";
  return structured ? "structured" : "plain";
}

function Bar({ className }: { className: string }) {
  return <span aria-hidden="true" className={cx("block h-3 rounded bg-raise motion-safe:animate-pulse", className)} />;
}

/** The tasks on their way: the toolbar and two phase cards, the same heights as the real ones. */
export function TasksSkeleton() {
  return (
    <div aria-busy="true" data-tasks-loading className="flex min-h-0 flex-1 flex-col">
      <span role="status" className="sr-only">
        {t("tasks.loading")}
      </span>
      <div aria-hidden="true" className="flex min-h-12 flex-none items-center gap-2.5 border-b border-line px-6 py-2">
        <Bar className="w-10" />
        <Bar className="w-44" />
        <Bar className="w-24" />
      </div>
      <div aria-hidden="true" className={cx(TASKS_COLUMN, "pt-5")}>
        {[0, 1].map((i) => (
          <div key={i} className="flex flex-col gap-2 rounded-[var(--radius-lg)] border border-line bg-panel px-4 py-3">
            <Bar className="w-2/5" />
            <Bar className="w-4/5" />
            <Bar className="w-3/5" />
          </div>
        ))}
      </div>
    </div>
  );
}

/** The right column while the tasks are on their way. */
export function DetailSkeleton() {
  return (
    <section aria-label={t("tasks.detail")} aria-busy="true" className="flex flex-col gap-3 px-4 pt-4">
      <span role="status" className="sr-only">
        {t("tasks.loading")}
      </span>
      <Bar className="w-16" />
      <Bar className="w-4/5" />
      <Bar className="w-3/5" />
    </section>
  );
}

/** The tasks could not be read: what failed, what still works (the markdown below, the other
 *  tabs) and "Tentar de novo". A read failure is not a failed gate: `--warn`. */
export function TasksLoadError() {
  const error = useTasks((s) => s.error);
  const retry = useTasks((s) => s.retry);
  if (!error) return null;
  return (
    <div role="alert" className="flex flex-none flex-wrap items-start gap-2 border-b border-line px-6 py-2.5 text-[12.5px] text-warn">
      <CircleAlert aria-hidden="true" className="mt-0.5 size-4 flex-none" />
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span>{t("tasks.loadFailed", { reason: errorText(error) })}</span>
        <span className="text-muted">{t("tasks.loadFailedHint")}</span>
        <ErrorDetail error={error} />
      </div>
      <Button onClick={() => void retry()} icon={<RotateCw aria-hidden="true" className="size-3.5" />} className="h-7 px-2 text-[12px]">
        {t("tasks.retry")}
      </Button>
    </div>
  );
}
