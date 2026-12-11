import { t } from "../../lib/i18n";
import type { StatusError } from "../../lib/ipc";
import { StatusDot } from "../../ui";
import { useZoom } from "../../app/zoom";
import { counts } from "./model";
import { useWorkspace } from "./store";

/** The reason of a failed scan round or watcher start, in the UI language (WAT-03). */
function errorText(error: StatusError): string {
  switch (error.code) {
    case "scan_failed":
      return t("statusbar.scanFailed", { message: error.message });
    case "scan_panicked":
      return t("statusbar.scanPanicked");
    case "index_busy":
      return t("statusbar.indexBusy");
    case "watch_start":
      return t("statusbar.watchStart", { message: error.message });
    case "user_state_full":
      return t("statusbar.userStateFull");
    case "user_state_denied":
      return t("statusbar.userStateDenied");
    case "user_state_failed":
      return t("statusbar.userStateFailed");
    default:
      return error.message;
  }
}

/** Status bar: watcher (T21) on the left, counts and index state on the right. */
export function WorkspaceStatus() {
  const projects = useWorkspace((s) => s.projects);
  const scan = useWorkspace((s) => s.scan);
  const watch = useWorkspace((s) => s.watch);
  const storage = useWorkspace((s) => s.storage);
  const zoom = useZoom((s) => s.notice);
  const c = counts(projects);
  const updating = scan?.phase === "scanning" || scan?.phase === "indexing";
  const watching = watch !== null && watch.repos > 0;
  const error = watch?.error ? errorText(watch.error) : null;
  const short = watch?.error?.code === "index_busy" ? t("statusbar.indexBusyShort") : null;
  // A failed write of the local state: the last good version stays (USR-08). The detail names
  // the file and, for a mark, the spec file; never its text.
  const stored = storage ? errorText(storage) : null;
  const tone = error !== null || stored !== null || (watching && watch.fallbacks.length > 0) ? "warn" : watching ? "ok" : "faint";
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
              {/* Narrow windows show a short form; the whole reason stays in the tooltip and
                  is what the live region reads (T30, 640 px CSS). */}
              <span role="status" className="text-warn" title={error}>
                {short !== null ? (
                  <>
                    <span className="@max-[800px]:sr-only">{error}</span>
                    <span aria-hidden="true" className="hidden @max-[800px]:inline">
                      {short}
                    </span>
                  </>
                ) : (
                  error
                )}
              </span>
            </>
          ) : null}
          {stored !== null ? (
            <>
              {" · "}
              <span role="status" className="text-warn" title={storage?.message}>
                {stored}
              </span>
            </>
          ) : null}
        </span>
      </div>
      <div className="flex-1" />
      <span className="flex-none">
        {/* A changed zoom, for a moment (ZOM-05). The live region is always there, empty in
            between, so a screen reader announces each change; a plain live region, not a
            `status`, which the bar keeps for warnings. */}
        <span aria-live="polite" aria-atomic="true" data-zoom-notice className="text-text">
          {zoom !== null ? t("statusbar.zoom", { percent: zoom }) : null}
        </span>
        {zoom !== null ? " · " : null}
        {t("statusbar.counts", { specs: t("scan.specs", { n: c.specs }), projects: t("scan.projects", { n: c.projects }) })}
        {" · "}
        {updating ? t("statusbar.indexUpdating") : t("statusbar.indexFresh")}
      </span>
    </>
  );
}
