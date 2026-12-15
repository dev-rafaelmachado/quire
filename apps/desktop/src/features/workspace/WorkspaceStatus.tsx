import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { formatNumber, t } from "../../lib/i18n";
import { errorDetail, errorText as refusalText, userStateReason } from "../../lib/i18n/errors";
import type { StatusError, WatchStatus } from "../../lib/ipc";
import { type DotTone, StatusDot, tooltipProps } from "../../ui";
import { useZoom, ZOOM_DEFAULT } from "../../app/zoom";
import { counts } from "./model";
import { specsUnknown, useWorkspace } from "./store";

const WATCH_DETAILS = "watcher-details";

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
    case "user_state_denied": {
      // On Windows also a refused location (SKI-50): the bar says what is wrong with it.
      const reason = userStateReason(error);
      return reason === null ? t("statusbar.userStateDenied") : t("statusbar.userStateRefused", { reason });
    }
    case "user_state_failed":
      return t("statusbar.userStateFailed");
    default:
      return error.message;
  }
}

/** Part of what should be watched is not, or not by the system's events. A refused folder leads
 *  out of its project and is not watched (ESC-01, ESC-03). */
function warned(watch: WatchStatus): boolean {
  return watch.fallbacks.length > 0 || watch.refused.length > 0;
}

/** The watcher's technical details (T21), for the popover of its button. */
function watchDetails(watch: WatchStatus | null): string[] {
  if (watch === null) return [t("statusbar.watcherOff")];
  const refused = watch.refused.length > 0 ? [t("statusbar.refused", { n: watch.refused.length })] : [];
  if (watch.repos === 0) return [t("statusbar.watcherOff"), ...refused];
  const lines = [t("statusbar.watching", { n: watch.repos })];
  if (watch.polled > 0) {
    const seconds = Math.round(watch.pollIntervalMs / 100) / 10;
    lines.push(t("statusbar.polling", { seconds: formatNumber(seconds, Number.isInteger(seconds) ? 0 : 1), n: watch.polled }));
  }
  if (watch.fallbacks.length > 0) lines.push(t("statusbar.fallbacks", { n: watch.fallbacks.length }));
  return [...lines, ...refused];
}

/** The counts of the workspace, said once in the window (RL-16): the sidebar footer keeps the
 *  scan's state only. Extra worktrees show when there are some. */
export function countsText(projects: Parameters<typeof counts>[0]): string {
  const c = counts(projects);
  const parts = [t("scan.specs", { n: c.specs }), t("scan.projects", { n: c.projects })];
  if (c.worktrees > 0) parts.push(t("scan.extraWorktrees", { n: c.worktrees }));
  return parts.join(" · ");
}

/** The watcher's state in a word, with its details on demand (RL-16): a button that opens them
 *  in a popover, by pointer or keyboard; Esc or a press outside closes it. The details are also
 *  its tooltip. */
function WatcherButton({ watch, tone }: { watch: WatchStatus | null; tone: DotTone }) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (e.target instanceof Node && !box.current?.contains(e.target)) setOpen(false);
    };
    window.addEventListener("mousedown", onDown);
    return () => window.removeEventListener("mousedown", onDown);
  }, [open]);
  const watching = watch !== null && watch.repos > 0;
  const label = !watching ? t("statusbar.watcherOff") : warned(watch) ? t("statusbar.watcherWarn") : t("statusbar.watcherOn");
  const details = watchDetails(watch);
  const paths = watch?.fallbacks.map((f) => f.path).filter((p) => p !== "") ?? [];
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "Escape" || !open) return;
    e.preventDefault();
    e.stopPropagation();
    setOpen(false);
    button.current?.focus();
  };
  return (
    <div ref={box} className="relative flex flex-none items-center" onKeyDown={onKey}>
      <button
        ref={button}
        type="button"
        data-watcher
        aria-expanded={open}
        aria-controls={WATCH_DETAILS}
        onClick={() => setOpen((o) => !o)}
        {...tooltipProps(open ? undefined : details.join(" · "))}
        className="-ml-1.5 inline-flex h-6 items-center gap-2 rounded-[var(--radius-sm)] px-1.5 whitespace-nowrap hover:bg-raise hover:text-text aria-expanded:bg-raise aria-expanded:text-text"
      >
        <StatusDot tone={tone} />
        {label}
      </button>
      <div
        id={WATCH_DETAILS}
        role="group"
        aria-label={t("statusbar.watcherDetails")}
        hidden={!open}
        className="absolute bottom-[calc(100%+6px)] left-0 z-20 flex w-max max-w-[min(420px,80vw)] flex-col gap-1 rounded-[var(--radius-md)] border border-line bg-panel px-3 py-2 text-xs text-text shadow-lg"
      >
        {open ? (
          <>
            <span className="text-[11px] font-semibold tracking-[.06em] text-faint uppercase">{t("statusbar.watcherDetails")}</span>
            {details.map((line) => (
              <span key={line}>{line}</span>
            ))}
            {paths.map((path) => (
              <span key={path} className="font-code break-all text-muted">
                {path}
              </span>
            ))}
            {watch?.refused.map((e) => (
              <span key={e.path} className="break-all text-warn">
                {t("scan.pathError", { path: e.path, message: refusalText(e) })}
              </span>
            ))}
          </>
        ) : null}
      </div>
    </div>
  );
}

/** Status bar: the watcher (T21) and its warnings on the left; the counts, said only here, and
 *  the index state on the right (RL-16). */
export function WorkspaceStatus() {
  const projects = useWorkspace((s) => s.projects);
  const unknown = useWorkspace(specsUnknown);
  const scan = useWorkspace((s) => s.scan);
  const watch = useWorkspace((s) => s.watch);
  const storage = useWorkspace((s) => s.storage);
  const zoom = useZoom((s) => s.percent);
  const updating = scan?.phase === "scanning" || scan?.phase === "indexing";
  const watching = watch !== null && watch.repos > 0;
  const error = watch?.error ? errorText(watch.error) : null;
  const short = watch?.error?.code === "index_busy" ? t("statusbar.indexBusyShort") : null;
  // A failed write of the local state: the last good version stays (USR-08). The detail names
  // the file and, for a mark, the spec file; never its text.
  const stored = storage ? errorText(storage) : null;
  const tone = error !== null || stored !== null || (watch !== null && (watch.refused.length > 0 || (watching && warned(watch)))) ? "warn" : watching ? "ok" : "faint";
  return (
    <>
      <div className="flex min-w-0 items-center gap-2">
        <WatcherButton watch={watch} tone={tone} />
        {error !== null || stored !== null ? (
          <span className="min-w-0 truncate" title={error ?? undefined}>
            {error !== null ? (
              // Narrow windows show a short form; the whole reason stays in the tooltip and
              // is what the live region reads (T30, 640 px CSS).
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
            ) : null}
            {error !== null && stored !== null ? " · " : null}
            {stored !== null ? (
              <span role="status" className="text-warn" title={storage ? errorDetail(storage) : undefined}>
                {stored}
              </span>
            ) : null}
          </span>
        ) : null}
      </div>
      <div className="flex-1" />
      <span className="flex-none" data-workspace-counts>
        {/* The zoom while it is not 100% (LZO-06, which replaces the notice of ZOM-05). The live
            region is always there, empty at 100%, so a screen reader announces each change; a
            plain live region, not a `status`, which the bar keeps for warnings. */}
        <span aria-live="polite" aria-atomic="true" data-zoom-notice className="text-text">
          {zoom !== ZOOM_DEFAULT ? t("statusbar.zoom", { percent: zoom }) : null}
        </span>
        {zoom !== ZOOM_DEFAULT ? " · " : null}
        {unknown ? t("scan.configUnread") : `${countsText(projects)} · ${updating ? t("statusbar.indexUpdating") : t("statusbar.indexFresh")}`}
      </span>
    </>
  );
}
