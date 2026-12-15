import { RotateCw } from "lucide-react";
import { t } from "../../lib/i18n";
import { errorText } from "../../lib/i18n/errors";
import { ErrorText, IconButton, StatusDot, type DotTone } from "../../ui";
import { useWorkspace } from "./store";

/** Sidebar footer: scan state and per-path errors (DSC-04, DSC-05). The counts of projects,
 *  worktrees and specs are said once, in the status bar (RL-16). */
export function ScanFooter() {
  const scan = useWorkspace((s) => s.scan);
  const config = useWorkspace((s) => s.config);
  const error = useWorkspace((s) => s.error);
  const rescan = useWorkspace((s) => s.rescan);
  const paths = config?.scanPaths ?? [];

  let tone: DotTone = "faint";
  let label = t("scan.idle");
  let title: string | undefined;
  const running = scan?.phase === "scanning" || scan?.phase === "indexing";
  if (config?.error) {
    // The folders are unknown, not missing (MSG-01); the reason is in the line below.
    tone = "warn";
    label = t("scan.configUnread");
  } else if (paths.length === 0 && config) {
    tone = "warn";
    label = t("scan.noScanPaths");
  } else if (scan?.phase === "scanning") {
    tone = "acc";
    label = paths.length === 1 ? t("scan.scanning", { path: paths[0] ?? "" }) : t("scan.scanningMany", { n: paths.length });
  } else if (scan?.phase === "indexing") {
    tone = "acc";
    label = t("scan.indexing", { done: scan.processed, total: scan.total });
  } else if (scan?.phase === "done") {
    tone = scan.errors.length > 0 ? "warn" : "ok";
    label = t("scan.done");
  } else if (scan?.phase === "failed" && scan.code === "index_busy") {
    // The same typed reason as the status bar, short for the sidebar's width (T30).
    tone = "warn";
    label = t("scan.indexBusy");
    title = t("statusbar.indexBusy");
  } else if (scan?.phase === "failed") {
    tone = "warn";
    label = t("scan.failed", { message: errorText({ code: "index" }) });
  }

  return (
    <div className="mt-auto flex flex-col gap-1 border-t border-line px-4 py-2.5" aria-live="polite">
      <div className="flex items-center gap-2">
        <StatusDot tone={tone} pulse={running} />
        <span className="min-w-0 flex-1 truncate text-xs text-muted" title={title ?? label}>
          {label}
        </span>
        <IconButton
          label={t("scan.rescan")}
          icon={<RotateCw className="size-3.5" />}
          onClick={() => void rescan()}
          disabled={running}
          className="-my-1 size-6"
        />
      </div>
      {scan?.errors.map((e) => (
        <span key={e.path} className="pl-[15px] text-xs break-all text-warn">
          {t("scan.pathError", { path: e.path, message: errorText(e) })}
        </span>
      ))}
      {config?.error ? (
        <span className="pl-[15px] text-xs text-warn">
          {t("scan.configError")}{" "}
          <ErrorText error={config.error} />
        </span>
      ) : null}
      {error ? <ErrorText error={error} className="pl-[15px] text-xs text-warn" /> : null}
    </div>
  );
}
