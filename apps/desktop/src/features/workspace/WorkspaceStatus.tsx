import { t } from "../../lib/i18n";
import type { StatusError } from "../../lib/ipc";
import { StatusDot } from "../../ui";
import { counts } from "./model";
import { useWorkspace } from "./store";

/** The reason of a failed scan round or watcher start, in the UI language (WAT-03). */
function errorText(error: StatusError): string {
  switch (error.code) {
    case "scan_failed":
      return t("statusbar.scanFailed", { message: error.message });
    case "scan_panicked":
      return t("statusbar.scanPanicked");
    case "watch_start":
      return t("statusbar.watchStart", { message: error.message });
    default:
      return error.message;
  }
}

/** Status bar: watcher (T21) on the left, counts and index state on the right. */
export function WorkspaceStatus() {
  const projects = useWorkspace((s) => s.projects);
  const scan = useWorkspace((s) => s.scan);
  const watch = useWorkspace((s) => s.watch);
  const c = counts(projects);
  const updating = scan?.phase === "scanning" || scan?.phase === "indexing";
  const watching = watch !== null && watch.repos > 0;
  const error = watch?.error ? errorText(watch.error) : null;
  const tone = error !== null || (watching && watch.fallbacks.length > 0) ? "warn" : watching ? "ok" : "faint";
  return (
    <>
      <div className="flex min-w-0 items-center gap-2">
        <StatusDot tone={tone} />
        <span className="truncate" title={error ?? undefined}>
          {watching ? t("statusbar.watching", { n: watch.repos }) : t("statusbar.watcherOff")}
          {watching && watch.polled > 0
            ? ` · ${t("statusbar.polling", { seconds: Math.round(watch.pollIntervalMs / 100) / 10, n: watch.polled })}`
            : null}
          {watching && watch.fallbacks.length > 0 ? ` · ${t("statusbar.fallbacks", { n: watch.fallbacks.length })}` : null}
          {error !== null ? (
            <>
              {" · "}
              <span role="status" className="text-warn">
                {error}
              </span>
            </>
          ) : null}
        </span>
      </div>
      <div className="flex-1" />
      <span className="flex-none">
        {t("statusbar.counts", { specs: t("scan.specs", { n: c.specs }), projects: t("scan.projects", { n: c.projects }) })}
        {" · "}
        {updating ? t("statusbar.indexUpdating") : t("statusbar.indexFresh")}
      </span>
    </>
  );
}
