import { AlertTriangle, ChevronDown, ChevronRight, Lock } from "lucide-react";
import { Fragment, type MouseEvent } from "react";
import { t } from "../../lib/i18n";
import type { GateRun, GatesView } from "../../lib/ipc";
import { Chip, cx, Segmented } from "../../ui";
import { formatDuration, formatWhen, shortPath } from "./format";
import { OutcomeChip, OutcomeIcon, outcomeText } from "./outcome";
import { type LevelFilter, type StatusFilter, useLogs } from "./store";
import { useHistory } from "../history/store";
import { displayed } from "../spec-view/labels";
import { useSpecView } from "../spec-view/store";

export function SkippedNotice({ file, skipped, lines }: { file: string; skipped: number; lines: readonly number[] }) {
  if (skipped === 0) return null;
  return (
    <p role="status" className="m-0 flex items-center gap-2 border-b border-line bg-warn-bg px-6 py-2 text-[12.5px] text-warn">
      <AlertTriangle aria-hidden="true" className="size-4 flex-none" />
      {t("logs.skipped", { n: skipped, file, lines: lines.join(", ") })}
    </p>
  );
}

function FailureDetail({ run }: { run: GateRun }) {
  const code = run.exit ?? "?";
  return (
    // A path or a token with no space breaks anywhere: one long line used to widen the whole table
    // past the column at 960 px (RL-14).
    <div className="mx-6 my-2 min-w-0 rounded-[var(--radius-lg)] border border-line bg-code px-3.5 py-3 font-code text-xs leading-relaxed [overflow-wrap:anywhere]">
      {run.tail.length > 0 ? (
        <pre className="m-0 whitespace-pre-wrap text-text [overflow-wrap:anywhere]">
          {run.tail.map((line, i) => (
            <span key={i} className={/fail|error|panick/i.test(line) ? "text-err" : undefined}>
              {line}
              {"\n"}
            </span>
          ))}
        </pre>
      ) : (
        <p className="m-0 text-muted">{t("logs.noTail")}</p>
      )}
      <p className="m-0 mt-1 text-faint">
        {run.cwd ? t("logs.exitCwd", { code, cwd: shortPath(run.cwd) }) : t("logs.exitOnly", { code })}
      </p>
    </div>
  );
}

/** Room for the expand arrow at the start of the "when" cell: the cell's 4 px padding plus this
 *  slot put the date at 24 px, the panel's left margin. The arrow's button takes the slot and the
 *  date, at least 24 px high; the rest of a failed row toggles it too (TSK-03). */
const ARROW_SLOT = "inline-flex h-6 w-5 flex-none items-center";

/** Gate history, newest first, with level/status filters and counts (LOG-01, LOG-02). */
export function GatesPanel({ gates }: { gates: GatesView }) {
  const level = useLogs((s) => s.level);
  const status = useLogs((s) => s.status);
  const open = useLogs((s) => s.open);
  const setLevel = useLogs((s) => s.setLevel);
  const setStatus = useLogs((s) => s.setStatus);
  const toggleRun = useLogs((s) => s.toggleRun);
  const rows = gates.runs
    .map((run, index) => ({ run, index }))
    .filter(({ run }) => level === "all" || run.level === level)
    .filter(({ run }) => status === "all" || run.outcome === status);
  const c = gates.counts;
  return (
    <>
      <div role="group" aria-label={t("logs.filtersLabel")} className="flex min-h-12 flex-none flex-wrap items-center gap-3 border-b border-line px-6 py-2">
        <span className="flex items-center gap-2">
          <span className="text-xs text-muted">{t("logs.level")}</span>
          <Segmented<LevelFilter>
          label={t("logs.levelLabel")}
          value={level}
          onChange={setLevel}
          options={[
            { value: "all", label: t("logs.all") },
            { value: "fase", label: t("logs.levelFase") },
            { value: "final", label: t("logs.levelFinal") },
            { value: "e2e", label: t("logs.levelE2e") },
          ]}
        />
        </span>
        <span className="flex items-center gap-2">
          <span className="text-xs text-muted">{t("logs.status")}</span>
          <Segmented<StatusFilter>
          label={t("logs.statusLabel")}
          value={status}
          onChange={setStatus}
          options={[
            { value: "all", label: t("logs.all") },
            ...(["passed", "failed", "unknown"] as const).map((o) => ({
              value: o,
              label: outcomeText(o),
              icon: <OutcomeIcon outcome={o} className="size-3" />,
            })),
          ]}
        />
        </span>
        <div className="flex-1" />
        <span className="flex items-center gap-3">
          <span className="text-xs whitespace-nowrap text-muted">
            {t("logs.counts", { runs: t("logs.runs", { n: c.runs }), passed: t("logs.passed", { n: c.passed }), failed: t("logs.failed", { n: c.failed }), unknown: t("logs.unknown", { n: c.unknown }) })}
          </span>
          <span title={t("logs.readOnlyHint")}>
            <Chip icon={<Lock aria-hidden="true" className="size-3" />}>{t("logs.readOnly")}</Chip>
          </span>
        </span>
      </div>
      <SkippedNotice file="gates.jsonl" skipped={gates.skipped} lines={gates.skippedLines} />
      <div className="min-h-0 flex-1 overflow-auto">
        {gates.runs.length === 0 ? <p className="m-0 px-6 py-4 text-muted">{gates.missing ? t("logs.noGates") : t("logs.noRuns")}</p> : null}
        {gates.runs.length > 0 && rows.length === 0 ? <p className="m-0 px-6 py-4 text-muted">{t("logs.noMatch")}</p> : null}
        {rows.length > 0 ? (
          <table className="w-full border-collapse text-[13px]">
            <thead>
              <tr className="text-left text-[11px] font-semibold tracking-[.06em] text-faint uppercase">
                <th className="h-9 border-b border-line pl-1 font-semibold">
                  <span className="flex items-center">
                    <span aria-hidden="true" className={ARROW_SLOT} />
                    {t("logs.when")}
                  </span>
                </th>
                <th className="border-b border-line font-semibold">{t("logs.level")}</th>
                <th className="border-b border-line font-semibold">{t("logs.status")}</th>
                <th className="border-b border-line font-semibold">{t("logs.head")}</th>
                <th className="border-b border-line font-semibold">{t("logs.duration")}</th>
                <th className="border-b border-line pr-6 font-semibold">{t("logs.command")}</th>
              </tr>
            </thead>
            <tbody>
              {rows.map(({ run, index }) => {
                const fail = run.outcome === "failed";
                const expanded = fail && open.has(index);
                const when = formatWhen(run.ts);
                return (
                  <Fragment key={index}>
                    <tr
                      data-run={index}
                      // A failed run opens from anywhere in its row, not only from the arrow (TSK-03);
                      // the keyboard path is the row's own toggle button, the first stop in it.
                      onClick={fail ? (e) => onRowClick(e, () => toggleRun(index)) : undefined}
                      className={cx("h-10 border-b border-line", fail && "cursor-pointer hover:bg-raise")}
                    >
                      {/* Every row has the same arrow slot inside its own cell, so the dates
                          line up with each other and with the header at any width and zoom; the
                          arrow no longer hangs out of the cell (RL-14). */}
                      <td data-when className="pl-1 whitespace-nowrap">
                        {fail ? (
                          <button
                            type="button"
                            aria-expanded={expanded}
                            aria-label={expanded ? t("logs.collapseRun", { when }) : t("logs.expandRun", { when })}
                            onClick={() => toggleRun(index)}
                            className="flex min-h-6 items-center rounded-[var(--radius-sm)] pr-1"
                          >
                            <span data-arrow className={cx(ARROW_SLOT, "justify-center")}>
                              {expanded ? <ChevronDown aria-hidden="true" className="size-3.5 text-faint" /> : <ChevronRight aria-hidden="true" className="size-3.5 text-faint" />}
                            </span>
                            <span aria-hidden="true">{when}</span>
                          </button>
                        ) : (
                          <span className="flex min-h-6 items-center">
                            <span aria-hidden="true" className={ARROW_SLOT} />
                            {when}
                          </span>
                        )}
                      </td>
                      <td>{run.level ? <Chip>{run.level}</Chip> : null}</td>
                      <td>
                        <OutcomeChip outcome={run.outcome} status={run.status} />
                      </td>
                      <td className="font-code text-xs text-acc">
                        {run.head ? (
                          // The commit the gate ran on (HIS-04).
                          <button type="button" className="underline decoration-dotted underline-offset-2" aria-label={t("history.commitLabel", { hash: run.head.slice(0, 7) })} onClick={() => openHead(run.head ?? "")}>
                            {run.head.slice(0, 7)}
                          </button>
                        ) : (
                          "—"
                        )}
                      </td>
                      <td className="font-code text-xs whitespace-nowrap text-muted">{formatDuration(run.duration_s)}</td>
                      <td className="max-w-0 truncate pr-6 font-code text-xs" title={run.cmd ?? undefined}>
                        {run.cmd}
                      </td>
                    </tr>
                    {expanded ? (
                      <tr className="border-b border-line">
                        <td colSpan={6}>
                          <FailureDetail run={run} />
                        </td>
                      </tr>
                    ) : null}
                  </Fragment>
                );
              })}
            </tbody>
          </table>
        ) : null}
      </div>
    </>
  );
}

/** A click on a failed row toggles its output, unless it was meant for a control inside the row
 *  (the toggle itself, the commit) or ended a text selection (copying the command). */
function onRowClick(e: MouseEvent<HTMLTableRowElement>, toggle: () => void): void {
  const target = e.target as Element | null;
  if (target?.closest("button, a, input, select, textarea, summary, [role='button']")) return;
  if ((window.getSelection()?.toString() ?? "") !== "") return;
  toggle();
}

/** Opens the commit a gate ran on (HIS-04). */
function openHead(head: string): void {
  const d = useSpecView.getState().detail;
  const id = d ? displayed(d)?.id : undefined;
  if (id !== undefined && head) void useHistory.getState().openCommit(id, head);
}
