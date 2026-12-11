import { useEffect, useRef, useState } from "react";
import { devParam } from "../../lib/devParams";
import { scrollWithin } from "../spec-view/scrollWithin";
import { formatNumber, t } from "../../lib/i18n";
import { asCmdError, type CmdError, commands } from "../../lib/ipc";
import type { UserStateInfo } from "../../lib/ipc";
import { Button, ErrorText } from "../../ui";
import { forgetZoom } from "../../app/zoom";
import { useResume } from "../resume/store";
import { useChanged } from "../seen/changes";

/** Bytes as KB/MB with the locale's separators (1 MB = 1024 KB, as the limits are set). */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${formatNumber(bytes)} B`;
  if (bytes < 1024 * 1024) return `${formatNumber(bytes / 1024, bytes < 10 * 1024 ? 1 : 0)} KB`;
  const mb = bytes / (1024 * 1024);
  return `${formatNumber(mb, Number.isInteger(mb) ? 0 : 1)} MB`;
}

/** Name of the "seen" store as the backend reports it; the other file is the navigation. */
const SEEN_FILE = "seen.sqlite";

type Outcome = { kind: "idle" | "busy" } | { kind: "done"; message: string } | { kind: "error"; error: CmdError };

/** What Quire keeps on this computer, where, its limits, and the two "forget" actions (USR-06).
 *  The switch is part of the preferences form and saved with it; forgetting acts at once. */
export function LocalState({ rememberSeen, onRememberSeen, editable }: { rememberSeen: boolean; onRememberSeen: (on: boolean) => void; editable: boolean }) {
  const [info, setInfo] = useState<UserStateInfo | null>(null);
  const [failed, setFailed] = useState(false);
  const [outcome, setOutcome] = useState<Outcome>({ kind: "idle" });
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let live = true;
    commands
      .userStateInfo()
      .then((i) => {
        if (!live) return;
        setInfo(i);
        // `?prefs=local` (development builds) brings this section into view for screenshots, after
        // the capture script has resized the window.
        if (devParam("prefs") === "local")
          setTimeout(() => {
            const column = box.current?.closest<HTMLElement>(".overflow-y-auto");
            if (column && box.current) scrollWithin(column, box.current, "center");
          }, 4000);
      })
      .catch(() => live && setFailed(true));
    return () => {
      live = false;
    };
  }, []);

  const forget = async (which: "seen" | "state") => {
    setOutcome({ kind: "busy" });
    try {
      setInfo(which === "seen" ? await commands.forgetSeen() : await commands.forgetNavigation());
      if (which === "seen") {
        // No mark is left: nothing is "alterada" any more (A3c).
        useChanged.getState().forgetRecent();
        void useChanged.getState().load();
      } else {
        // No recent is left: the home screen says so (RES-06).
        void useResume.getState().load();
        // The zoom kept went back to 100%: so does the window (ZOM-03).
        forgetZoom();
      }
      setOutcome({ kind: "done", message: t(which === "seen" ? "prefs.forgotSeen" : "prefs.forgotState") });
    } catch (e) {
      setOutcome({ kind: "error", error: asCmdError(e) });
    }
  };

  return (
    <div ref={box} className="flex flex-col gap-3 text-[12.5px]">
      {failed ? <p className="m-0 text-warn">{t("prefs.localStateUnavailable")}</p> : null}
      {info ? (
        <>
          <p className="m-0 flex items-baseline gap-3">
            <span className="w-56 flex-none">{t("prefs.localStateWhere")}</span>
            <span className="min-w-0 truncate font-code text-xs" title={info.dir}>
              {info.dir}
            </span>
          </p>
          <dl className="m-0 flex flex-col gap-2">
            {info.files.map((f) => (
              <div key={f.name} className="rounded-[var(--radius-md)] border border-line bg-panel px-3 py-2">
                <dt className="flex gap-2 font-code text-xs">
                  {f.name} <span className="text-faint">{formatBytes(f.bytes)}</span>
                </dt>
                {f.name === SEEN_FILE ? (
                  <>
                    <dd className="m-0 mt-0.5 text-muted">{t("prefs.localStateSeen")}</dd>
                    <dd className="m-0 mt-0.5 text-muted">{t("prefs.localStateSeenCount", { marks: info.marks, bases: info.bases, size: formatBytes(info.baseBytes) })}</dd>
                  </>
                ) : (
                  <dd className="m-0 mt-0.5 text-muted">{t("prefs.localStateNavigation")}</dd>
                )}
              </div>
            ))}
          </dl>
          <p className="m-0 text-muted">{t("prefs.localStateLimits", { perFile: formatBytes(info.maxFileBytes), budget: formatBytes(info.budgetBytes) })}</p>
        </>
      ) : null}
      <label className="flex items-start gap-3">
        <input type="checkbox" checked={rememberSeen} onChange={(e) => onRememberSeen(e.target.checked)} disabled={!editable} className="mt-0.5 size-4" />
        <span>
          {t("prefs.rememberSeen")}
          <span className="block text-muted">{t("prefs.rememberSeenHint")}</span>
        </span>
      </label>
      {/* Outlined like every other action of the form: a ghost button looked like plain text until
          hovered (T23). */}
      <div className="flex flex-wrap items-center gap-2">
        <Button onClick={() => void forget("seen")} disabled={outcome.kind === "busy"}>
          {t("prefs.forgetSeen")}
        </Button>
        <Button onClick={() => void forget("state")} disabled={outcome.kind === "busy"}>
          {t("prefs.forgetState")}
        </Button>
        {outcome.kind === "done" ? (
          <span role="status" className="text-ok">
            {outcome.message}
          </span>
        ) : null}
        {outcome.kind === "error" ? (
          <span role="alert" className="text-warn">
            <ErrorText error={outcome.error} />
          </span>
        ) : null}
      </div>
    </div>
  );
}
