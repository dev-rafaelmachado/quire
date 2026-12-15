// The problems of the open copy (LNT-04): severity as icon and word, rule, translated message
// and `file:line`, which opens the file at the line. Information is listed but never counted.
import { CircleX, Info, TriangleAlert, X } from "lucide-react";
import { useOverContent } from "../../app/columns";
import { t } from "../../lib/i18n";
import type { LintReport, Problem, Severity } from "../../lib/ipc";
import { cx, ErrorText, IconButton, tooltipProps } from "../../ui";
import { useNavigation } from "../navigation/store";
import { displayed } from "../spec-view/labels";
import { useSpecView } from "../spec-view/store";
import { problemMessage } from "./messages";
import { useProblems } from "./store";

const ORDER: Record<Severity, number> = { error: 0, warning: 1, info: 2, off: 3 };
/** Worst first, then by file and line. */
export const byImportance = (a: Problem, b: Problem) => ORDER[a.severity] - ORDER[b.severity] || a.file.localeCompare(b.file) || a.line - b.line;

/**
 * Text of each code of an ignored `config.toml` entry (LNT-03, STA-15), and of the old name of the `sdd` preset (T33):
 * those name the entry to update and never repeat the old name, even if a value came with them.
 */
const WARNING_TEXT: Record<
  string,
  "problems.unknownRule" | "problems.unknownLevel" | "problems.unknownStateKey" | "problems.invalidPhrase" | "problems.legacyPresetName" | "problems.legacyPresetTable" | "problems.legacyPresetTableIgnored"
> = {
  unknown_rule: "problems.unknownRule",
  unknown_level: "problems.unknownLevel",
  unknown_state_key: "problems.unknownStateKey",
  invalid_phrase: "problems.invalidPhrase",
  legacy_preset_name: "problems.legacyPresetName",
  legacy_preset_table: "problems.legacyPresetTable",
  legacy_preset_table_ignored: "problems.legacyPresetTableIgnored",
};

export function SeverityIcon({ severity }: { severity: Severity }) {
  if (severity === "error") return <CircleX aria-hidden="true" className="size-3.5 flex-none text-err" />;
  if (severity === "warning") return <TriangleAlert aria-hidden="true" className="size-3.5 flex-none text-warn" />;
  return <Info aria-hidden="true" className="size-3.5 flex-none text-muted" />;
}

/** Errors and warnings of a copy as a compact badge; nothing when clean (LNT-04). */
/** What the badge of a copy says ("1 erro e 0 avisos de estrutura"), or null with no problem. */
export function useProblemsLabel(instanceId: number | undefined): string | null {
  const count = useProblems((s) => (instanceId !== undefined ? s.counts[instanceId] : undefined));
  if (!count || count.errors + count.warnings === 0) return null;
  return t("problems.badge", { errors: t("problems.errors", { n: count.errors }), warnings: t("problems.warnings", { n: count.warnings }) });
}

export function ProblemBadge({ instanceId, onClick }: { instanceId: number | undefined; onClick?: () => void }) {
  const count = useProblems((s) => (instanceId !== undefined ? s.counts[instanceId] : undefined));
  const label = useProblemsLabel(instanceId);
  if (!count || label === null) return null;
  const body = (
    <>
      {count.errors > 0 ? (
        <span className="inline-flex items-center gap-0.5 text-err">
          <CircleX aria-hidden="true" className="size-3" />
          {count.errors}
        </span>
      ) : null}
      {count.warnings > 0 ? (
        <span className="inline-flex items-center gap-0.5 text-warn">
          <TriangleAlert aria-hidden="true" className="size-3" />
          {count.warnings}
        </span>
      ) : null}
    </>
  );
  const cls = "inline-flex flex-none items-center gap-1.5 font-code text-xs";
  return onClick ? (
    <button type="button" className={cx(cls, "rounded-[var(--radius-sm)] px-1 hover:bg-raise")} aria-label={label} {...tooltipProps(label)} onClick={onClick}>
      {body}
    </button>
  ) : (
    <span className={cls} aria-label={label} role="img" {...tooltipProps(label)}>
      {body}
    </span>
  );
}

/** One `config.toml` entry to review (LZO-03): where it is on a line of its own, then what to do in
 *  at most two lines. What is cut stays in the page for screen readers and in the tooltip; the
 *  scope is cut before the key, which is what the reader looks for in the file. */
function ConfigNotice({ warning: { scope, key, code, value } }: { warning: LintReport["warnings"][number] }) {
  const text = t(WARNING_TEXT[code] ?? "problems.unknownLevel", { scope, key, value: value ?? "" });
  return (
    <li {...tooltipProps(`${scope}.${key}: ${text}`)}>
      <span data-notice-where="" className="flex font-mono text-xs whitespace-nowrap text-text">
        <span className="min-w-0 truncate">{scope}</span>
        <span className="max-w-full flex-none truncate">.{key}</span>
      </span>
      <span data-notice-text="" className="line-clamp-2 [overflow-wrap:anywhere]">
        {text}
      </span>
    </li>
  );
}

export function ProblemsPanel() {
  const report = useProblems((s) => s.report);
  const error = useProblems((s) => s.error);
  const setOpen = useProblems((s) => s.setOpen);
  const overContent = useOverContent();
  const goTo = useNavigation((s) => s.goTo);
  const specId = useSpecView((s) => s.specId);
  const instanceId = useSpecView((s) => (s.detail ? (displayed(s.detail)?.id ?? null) : null));
  const problems: Problem[] = [...(report?.problems ?? [])].sort(byImportance);
  return (
    <section aria-label={t("problems.title")} className="flex min-h-0 flex-col">
      <header className="flex items-center gap-2 border-b border-line px-4 py-3">
        <h2 className="m-0 flex-1 text-[13px] font-semibold">{t("problems.title")}</h2>
        {overContent ? null : <IconButton label={t("problems.close")} icon={<X className="size-4" />} onClick={() => setOpen(false)} />}
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-2 py-2">
        {error ? <ErrorText error={error} /> : null}
        {report && problems.length === 0 ? <p className="px-3 text-[13px] text-muted">{t("problems.none")}</p> : null}
        <ul className="m-0 list-none p-0">
          {problems.map((p) => (
            <li key={`${p.rule}\u0000${p.file}\u0000${p.line}\u0000${JSON.stringify(p.params)}`}>
              <button
                type="button"
                className="flex w-full items-start gap-2 rounded-[var(--radius-md)] px-3 py-1.5 text-left text-[12.5px] hover:bg-raise"
                onClick={() => specId !== null && goTo({ specId, instanceId, file: p.file, line: p.line, anchor: null })}
              >
                <SeverityIcon severity={p.severity} />
                <span className="min-w-0 flex-1">
                  <span className="block">{problemMessage(p)}</span>
                  <span className="block font-mono text-xs text-muted">
                    {t(`problems.severity.${p.severity}` as "problems.severity.error")} · {p.rule} · {p.file}:{p.line}
                  </span>
                </span>
              </button>
            </li>
          ))}
        </ul>
        {report && report.warnings.length > 0 ? (
          <div className="mt-3 border-t border-line px-3 pt-2 text-[12px] text-muted">
            <p id="config-notices" className="m-0 pb-1 font-semibold">
              {t("problems.configIgnored")}
            </p>
            <ul aria-labelledby="config-notices" className="m-0 flex list-none flex-col gap-2 p-0">
              {report.warnings.map((w, i) => (
                <ConfigNotice key={`${w.scope}.${w.key}.${i}`} warning={w} />
              ))}
            </ul>
          </div>
        ) : null}
      </div>
    </section>
  );
}
