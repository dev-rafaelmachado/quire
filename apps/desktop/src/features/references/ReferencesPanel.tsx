// "Referenciado em" (REF-05) and the choice between the specs of an issue key (REF-03), in the
// right column. Rows are grouped by spec and file in the order the index returns them (spec →
// tasks → validation → lessons → others); every row leads to its place.
import { X } from "lucide-react";
import { useOverContent } from "../../app/columns";
import { InlineMd, stripMd } from "../../lib/markdown/InlineMd";
import { t } from "../../lib/i18n";
import { commands, type RefUse } from "../../lib/ipc";
import { cx, ErrorText, IconButton } from "../../ui";
import { displayed } from "../spec-view/labels";
import { useSpecView } from "../spec-view/store";
import { useNavigation } from "../navigation/store";
import { useReferences } from "./store";
import { OutcomeIcon, outcomeText, outcomeTone } from "../logs-view/outcome";

interface Group {
  key: string;
  title: string;
  project: string;
  otherProject: boolean;
  rows: RefUse[];
}

function groups(uses: readonly RefUse[]): Group[] {
  const out: Group[] = [];
  for (const u of uses) {
    const key = u.specId === null ? "state" : String(u.specId);
    let g = out.find((x) => x.key === key);
    if (!g) {
      g = {
        key,
        title: u.specId === null ? ".specs/STATE.md" : (u.issueKey ?? u.folder ?? ""),
        project: u.project,
        otherProject: u.otherProject,
        rows: [],
      };
      out.push(g);
    }
    g.rows.push(u);
  }
  return out;
}

export function ReferencesPanel() {
  const panel = useReferences((s) => s.panel);
  const uses = useReferences((s) => s.uses);
  const loading = useReferences((s) => s.loading);
  const error = useReferences((s) => s.error);
  const chain = useReferences((s) => s.chain);
  const close = useReferences((s) => s.closePanel);
  const overContent = useOverContent();
  const goTo = useNavigation((s) => s.goTo);
  if (!panel) return null;
  const title = panel.mode === "choose" ? t("references.chooseTitle", { key: panel.key }) : t("references.usesOf", { key: panel.key });
  return (
    <section aria-label={title} className="flex min-h-0 flex-col">
      <header className="flex items-center gap-2 border-b border-line px-4 py-3">
        <h2 className="m-0 flex-1 truncate text-[13px] font-semibold">{title}</h2>
        {overContent ? null : <IconButton label={t("references.close")} icon={<X className="size-4" />} onClick={close} />}
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-2 py-2">
        {panel.mode === "choose" ? (
          <ul className="m-0 list-none p-0">
            {panel.specs.map((s) => (
              <li key={s.specId}>
                <button
                  type="button"
                  className="block w-full rounded-[var(--radius-md)] px-3 py-2 text-left text-[13px] hover:bg-raise"
                  onClick={() => goTo({ specId: s.specId, instanceId: s.instanceId, file: null, line: null, anchor: null })}
                >
                  <span className="font-mono text-[12px] text-acc">{s.issueKey ?? s.folder}</span>{" "}
                  <span className="text-muted">{s.project}</span>
                  {s.otherProject ? <span className="ml-1 text-xs text-faint">· {t("references.otherProject")}</span> : null}
                </button>
              </li>
            ))}
          </ul>
        ) : loading ? (
          <p className="px-3 text-[13px] text-muted">{t("references.loading")}</p>
        ) : error ? (
          <ErrorText error={error} />
        ) : null}
        {panel.mode === "uses" && !loading && chain ? <ChainView /> : null}
        {panel.mode === "choose" || loading || error ? null : uses && uses.length === 0 ? (
          <p className="px-3 text-[13px] text-muted">{t("references.none")}</p>
        ) : (
          groups(uses ?? []).map((g) => (
            <div key={g.key} className="mb-3">
              <h3 className="m-0 px-3 pb-1 text-[11px] font-semibold tracking-[.04em] text-faint uppercase">
                {g.title}
                <span className="ml-1 font-normal normal-case">
                  · {g.project}
                  {g.otherProject ? ` · ${t("references.otherProject")}` : ""}
                </span>
              </h3>
              <ul className="m-0 list-none p-0">
                {g.rows.map((u) => (
                  <li key={`${u.file}:${u.line}`}>
                    {u.specId !== null ? (
                      <button
                        type="button"
                        className="block w-full rounded-[var(--radius-md)] px-3 py-1.5 text-left text-[12.5px] hover:bg-raise"
                        onClick={() => goTo({ specId: u.specId ?? 0, instanceId: u.instanceId, file: u.file, line: u.line, anchor: null })}
                      >
                        <span className="font-mono text-xs text-acc">
                          {u.file}:{u.line}
                        </span>
                        {u.definition ? <span className="ml-1 text-xs text-ok">· {t("references.definition")}</span> : null}
                        <span className="block truncate text-muted">{stripMd(u.text)}</span>
                      </button>
                    ) : (
                      <div className="px-3 py-1.5 text-[12.5px]">
                        <span className="font-mono text-xs text-muted">
                          {u.file}:{u.line}
                        </span>
                        {u.definition ? <span className="ml-1 text-xs text-ok">· {t("references.definition")}</span> : null}
                        <span className="block truncate text-muted">{stripMd(u.text)}</span>
                      </div>
                    )}
                  </li>
                ))}
              </ul>
              {g.key === "state" && panel.mode === "uses" ? (
                <button
                  type="button"
                  className="mx-3 mt-1 text-[12px] text-acc underline"
                  onClick={() => void commands.openInDefaultApp(panel.instanceId, ".specs/STATE.md").catch(() => undefined)}
                >
                  {t("references.openState")}
                </button>
              ) : null}
            </div>
          ))
        )}
      </div>
    </section>
  );
}

/** From the criterion to the evidence (REF-06): its tasks, its validation row and the gates of
 *  the task commits; says where the chain stops. Every link leads to its line. */
function ChainView() {
  const chain = useReferences((s) => s.chain);
  const goTo = useNavigation((s) => s.goTo);
  const specId = useSpecView((s) => s.specId);
  const instanceId = useSpecView((s) => (s.detail ? (displayed(s.detail)?.id ?? null) : null));
  if (!chain || specId === null) return null;
  const go = (file: string, line: number | null) => goTo({ specId, instanceId, file, line, anchor: null });
  const row = "block w-full rounded-[var(--radius-md)] px-3 py-1.5 text-left text-[12.5px] hover:bg-raise";
  return (
    <section aria-label={t("references.chain.title")} className="mb-4 rounded-[var(--radius-lg)] border border-line bg-panel py-2">
      <h3 className="m-0 px-3 pb-1 text-[11px] font-semibold tracking-[.04em] text-faint uppercase">{t("references.chain.title")}</h3>
      {chain.tasks.map((task) => (
        <button key={task.id} type="button" className={row} onClick={() => go("tasks.md", task.line)}>
          <span className="font-mono text-xs text-acc">{task.id}</span> <InlineMd plain text={task.title} />
          <span className={cx("ml-1 text-xs", task.done ? "text-ok" : "text-muted")}>· {t(task.done ? "references.chain.done" : "references.chain.pending")}</span>
          {task.commits.length > 0 ? <span className="ml-1 font-mono text-xs text-faint">· {task.commits.join(", ")}</span> : null}
        </button>
      ))}
      {chain.validation.map((v) => (
        <button key={v.line} type="button" className={row} onClick={() => go("validation.md", v.line)}>
          <span className="font-mono text-xs text-acc">validation.md:{v.line}</span>
          <span className="ml-1 text-xs text-muted">· {v.status}</span>
          <span className="block truncate text-muted">{v.evidence || v.result}</span>
        </button>
      ))}
      {chain.gates.map((g) => (
        <button key={g.line} type="button" className={row} onClick={() => go("gates.jsonl", null)}>
          <span className="font-mono text-xs text-acc">gates.jsonl:{g.line}</span>
          <span className={cx("ml-1 inline-flex items-center gap-1 text-xs", outcomeTone(g.run.outcome))}>
            · {g.run.level ?? ""} <OutcomeIcon outcome={g.run.outcome} className="size-3" /> {outcomeText(g.run.outcome)}
          </span>
          <span className="ml-1 font-mono text-xs text-faint">· {g.commit}</span>
        </button>
      ))}
      {chain.gap ? <p className="m-0 px-3 pt-1 text-[12px] text-muted">{t(`references.chain.gap.${chain.gap}` as "references.chain.gap.no_task")}</p> : null}
    </section>
  );
}
