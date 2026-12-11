// "O que mudou desde o visto" on screen (A3c): the "alterada" line of a spec in the list, the
// strip over a changed file with "Ver o que mudou" (CHG-01), and the view of the diff, which only
// reads: no mark moves and nothing is consumed (CHG-02).
import { CircleAlert, FileDiff, History, Loader2, X } from "lucide-react";
import { useEffect, useMemo, useRef } from "react";
import { DiffView } from "../../lib/diff/DiffView";
import { t } from "../../lib/i18n";
import { errorCause, errorText } from "../../lib/i18n/errors";
import type { CmdError, CopyChanged, FileChanged, NoDiff, SeenDiff } from "../../lib/ipc";
import { Button, IconButton, tooltipProps } from "../../ui";
import { useHistory } from "../history/store";
import { formatWhen } from "../logs-view/format";
import { ago } from "../spec-view/labels";
import { changedFiles, changedOfSpec, useChanged } from "./changes";
import { useSeen } from "./store";

/** "há 3 min", from a time in ms (or "em data desconhecida"). */
export function since(ms: number | null | undefined, now = Date.now()): string {
  return ago(ms ?? null, now, t);
}

function when(ms: number | null | undefined): string {
  return ms === null || ms === undefined ? "—" : formatWhen(new Date(ms).toISOString());
}

/** The "alterada" line of a spec row: the latest change among its copies (CHG-01). Part of the
 *  row's text, so its accessible name says it too. */
export function SpecChanged({ instanceIds }: { instanceIds: readonly number[] }) {
  const byInstance = useChanged((s) => s.byInstance);
  const copy: CopyChanged | null = changedOfSpec(byInstance, instanceIds);
  if (!copy) return null;
  const title = t("changes.rowTitle", { files: copy.files.map((f) => f.name).join(", "), seen: when(copy.seenAt) });
  return (
    <span data-changed-row className="flex items-center gap-1 text-xs text-acc" {...tooltipProps(title)}>
      <FileDiff aria-hidden="true" className="size-3 flex-none" />
      <span className="min-w-0 truncate">{t("changes.row", { ago: since(copy.changedAt) })}</span>
    </span>
  );
}

/** The files of a copy that are "alterada", by name. */
export function useChangedFiles(instanceId: number | undefined): Record<string, FileChanged> {
  const byInstance = useChanged((s) => s.byInstance);
  const recent = useChanged((s) => s.recent);
  return useMemo(() => changedFiles({ byInstance, recent }, instanceId), [byInstance, recent, instanceId]);
}

/** Over a changed file: since when, and "Ver o que mudou". Also while the pair of this visit is
 *  kept, after the mark moved to the version on screen. */
export function ChangedBar({ instanceId, file }: { instanceId: number | undefined; file: string | null }) {
  const files = useChangedFiles(instanceId);
  const pair = useSeen((s) => s.pair);
  if (instanceId === undefined || file === null) return null;
  const changed = files[file];
  const paired = pair !== null && pair.instanceId === instanceId && pair.name === file;
  if (!changed && !paired) return null;
  const text = changed?.changedAt != null ? t("changes.bar", { file, ago: since(changed.changedAt) }) : t("changes.barNoTime", { file });
  return (
    <div data-changed-bar className="flex flex-none flex-wrap items-center gap-2 border-b border-line bg-acc-bg px-6 py-1.5 text-[12.5px] text-acc">
      <FileDiff aria-hidden="true" className="size-4 flex-none" />
      <span className="min-w-0 flex-1">{text}</span>
      <Button data-changed-diff className="h-7 px-2 text-[12px]" icon={<FileDiff aria-hidden="true" className="size-3.5" />} onClick={() => void useChanged.getState().show(instanceId, file)}>
        {t("changes.show")}
      </Button>
    </div>
  );
}

const REASON: Record<NoDiff, Parameters<typeof t>[0]> = {
  unseen: "changes.reason.unseen",
  unshown: "changes.reason.unshown",
  tooLarge: "changes.reason.tooLarge",
  notText: "changes.reason.notText",
  evicted: "changes.reason.evicted",
  unknown: "changes.reason.unknown",
  currentNotText: "changes.reason.currentNotText",
  unreadable: "changes.reason.unreadable",
  gone: "changes.reason.gone",
};

/** Back to the file, with the focus on the button that opened the view. */
function closeView(): void {
  useChanged.getState().close();
  requestAnimationFrame(() => {
    const opener = document.querySelector("[data-changed-diff]");
    if (opener instanceof HTMLElement) opener.focus();
  });
}

function Empty({ children, actions }: { children: React.ReactNode; actions: React.ReactNode }) {
  return (
    <div className="flex max-w-[560px] flex-col gap-3">
      {children}
      <div className="flex flex-wrap gap-2">{actions}</div>
    </div>
  );
}

function Body({ result, name, instanceId }: { result: SeenDiff; name: string; instanceId: number }) {
  const back = (
    <Button key="back" onClick={closeView}>
      {t("changes.back")}
    </Button>
  );
  switch (result.kind) {
    case "ready":
      return (
        <div className="flex flex-col gap-3">
          {result.newer ? (
            <p role="note" className="m-0 rounded-[var(--radius-md)] bg-warn-bg px-3 py-2 text-[12.5px] text-warn">
              {t("changes.newer")}
            </p>
          ) : result.fromPair ? (
            <p role="note" className="m-0 text-[12.5px] text-muted">
              {t("changes.fromPair")}
            </p>
          ) : null}
          <DiffView before={result.before} after={result.after} label={t("changes.diffLabel", { file: name })} reveal />
        </div>
      );
    case "same":
      return (
        <Empty actions={back}>
          <p role="status" className="m-0 text-[13px] text-text">
            {t("changes.same", { file: name })}
          </p>
          <p className="m-0 text-[12.5px] text-muted">{t("changes.sameHint")}</p>
        </Empty>
      );
    case "off":
      return (
        <Empty actions={back}>
          <p role="status" className="m-0 text-[13px] text-muted">
            {t("changes.off")}
          </p>
        </Empty>
      );
    case "unavailable": {
      const history = (
        <Button
          key="history"
          icon={<History aria-hidden="true" className="size-3.5" />}
          onClick={() => {
            useChanged.getState().close();
            void useHistory.getState().show(instanceId);
          }}
        >
          {t("changes.history")}
        </Button>
      );
      const changed = result.reason !== "unseen";
      return (
        <Empty actions={[back, history]}>
          <p role="status" data-no-diff={result.reason} className="m-0 text-[13px] text-text">
            {changed ? `${t("changes.unavailable", { file: name })} ` : null}
            {t(REASON[result.reason])}
          </p>
          {changed ? <p className="m-0 text-[12.5px] text-muted">{t("changes.unavailableHint")}</p> : null}
        </Empty>
      );
    }
  }
}

/** Why the comparison failed, not just its kind (T29r5). A local state failure is one sentence
 *  in the app's language, with the verb of what failed (a comparison only reads) and the state
 *  named by what it keeps, never its file; any other backend text stays English, so it is the
 *  detail under the translated message (DEB-02), shown rather than folded away. */
function Failure({ error }: { error: CmdError }) {
  const cause = errorCause(error);
  if (cause !== null) return <span className="min-w-0">{t("changes.failedBecause", { cause })}</span>;
  return (
    <span className="flex min-w-0 flex-col gap-0.5">
      <span>
        {t("changes.failed")} {errorText(error)}
      </span>
      {error.message === "" ? null : <span className="font-code text-xs break-all text-faint">{error.message}</span>}
    </span>
  );
}

/** "Ver o que mudou" of one file: the version seen against the version now (CHG-02, CHG-03), the
 *  reason when there is no diff (CHG-04), and loading, empty and error states (CHG-05). Esc or
 *  the close button go back to the file. */
export function ChangesView() {
  const view = useChanged((s) => s.view);
  const heading = useRef<HTMLHeadingElement>(null);
  const key = view ? `${view.instanceId}\u0000${view.name}` : "";
  useEffect(() => {
    if (key) heading.current?.focus();
  }, [key]);
  if (!view) return null;
  const { name, instanceId, loading, result, error } = view;
  const seenAt = result && result.kind !== "off" ? result.seenAt : null;
  return (
    <section
      aria-label={t("changes.title", { file: name })}
      data-changes-view
      className="flex min-h-0 flex-1 flex-col"
      onKeyDown={(e) => {
        if (e.key !== "Escape" || e.defaultPrevented) return;
        e.preventDefault();
        closeView();
      }}
    >
      <header className="flex items-center gap-2 border-b border-line px-4 py-2">
        <FileDiff aria-hidden="true" className="size-4 text-muted" />
        <div className="flex min-w-0 flex-1 flex-col">
          <h2 ref={heading} tabIndex={-1} className="m-0 truncate text-[13px] font-semibold focus-visible:outline-none">
            {t("changes.title", { file: name })}
          </h2>
          {result && result.kind !== "off" && result.kind !== "unavailable" ? (
            <span className="truncate text-[12px] text-muted">{seenAt != null ? t("changes.since", { when: when(seenAt) }) : t("changes.sinceUnknown")}</span>
          ) : null}
        </div>
        <IconButton label={t("changes.close")} icon={<X className="size-4" />} onClick={closeView} />
      </header>
      <div className="min-h-0 min-w-0 flex-1 overflow-y-auto px-8 py-6">
        {loading ? (
          <p role="status" className="m-0 flex items-center gap-2 text-[13px] text-muted">
            <Loader2 aria-hidden="true" className="size-4 flex-none animate-spin text-faint" />
            {t("changes.loading")}
          </p>
        ) : error ? (
          <div role="alert" className="flex flex-wrap items-center gap-2 text-[13px] text-warn">
            <CircleAlert aria-hidden="true" className="size-4 flex-none" />
            <Failure error={error} />
            <Button className="h-7 px-2 text-[12px]" onClick={() => void useChanged.getState().retry()}>
              {t("changes.retry")}
            </Button>
            <Button className="h-7 px-2 text-[12px]" onClick={closeView}>
              {t("changes.back")}
            </Button>
          </div>
        ) : result ? (
          <Body result={result} name={name} instanceId={instanceId} />
        ) : null}
      </div>
    </section>
  );
}
