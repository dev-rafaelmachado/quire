import { FileQuestion, RotateCw } from "lucide-react";
import { t } from "../../lib/i18n";
import { errorText } from "../../lib/i18n/errors";
import type { CmdError } from "../../lib/ipc";
import { Button, cx, ErrorDetail } from "../../ui";

/** A log file that exists but cannot be read: says so with the reason, which is not the same as
 *  "no gate recorded" (GAT-05), what still works, and offers to read it again (UX-09). An
 *  unreadable file is not a failed gate: `--warn`, never `--err`. */
export function LogsError({ file, error, onRetry }: { file: string; error: CmdError; onRetry?: () => void }) {
  return (
    <div role="alert" className="flex flex-wrap items-start gap-2 text-warn">
      <FileQuestion aria-hidden="true" className="mt-0.5 size-4 flex-none" />
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <p className="m-0">
          {file === "gates.jsonl" ? t("logs.unreadable", { reason: errorText(error) }) : errorText(error)}
          <ErrorDetail error={error} />
        </p>
        <p className="m-0 text-[12.5px] text-muted">{t("logs.unreadableHint")}</p>
      </div>
      {onRetry ? (
        <Button onClick={onRetry} icon={<RotateCw aria-hidden="true" className="size-3.5" />} className="h-7 px-2 text-[12px]">
          {t("logs.retry")}
        </Button>
      ) : null}
    </div>
  );
}

function Bar({ className }: { className: string }) {
  return <span aria-hidden="true" className={cx("block h-3 rounded bg-raise motion-safe:animate-pulse", className)} />;
}

/** A log file on its way: the filter bar and a few rows, the heights of the real ones (UX-09). */
export function LogsSkeleton({ file }: { file: string }) {
  return (
    <div aria-busy="true" data-logs-loading className="flex min-h-0 flex-1 flex-col">
      <span role="status" className="sr-only">
        {t("logs.loadingFile", { file })}
      </span>
      <div aria-hidden="true" className="flex min-h-12 flex-none items-center gap-2.5 border-b border-line px-6 py-2">
        <Bar className="w-32" />
        <Bar className="w-40" />
      </div>
      <div aria-hidden="true" className="flex flex-col gap-4 px-6 pt-4">
        {[0, 1, 2, 3].map((i) => (
          <Bar key={i} className={i % 2 === 0 ? "w-4/5" : "w-3/5"} />
        ))}
      </div>
    </div>
  );
}
