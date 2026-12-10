import { ExternalLink, FileDown, History } from "lucide-react";
import { t } from "../../lib/i18n";
import { commands, type SpecDetail } from "../../lib/ipc";
import { Chip } from "../../ui";
import { STATUS } from "./state";
import { useReferences } from "../references/store";
import { displayed, issueUrl } from "./labels";
import { ProblemBadge } from "../problems/ProblemsPanel";
import { useProblems } from "../problems/store";
import { useHistory } from "../history/store";
import { useExport } from "../export/store";
import { InlineMd } from "../../lib/markdown/InlineMd";

/** Header fields as chips and the issue link (VIW-07). */
export function MetaStrip({ detail }: { detail: SpecDetail }) {
  const url = issueUrl(detail);
  const key = detail.spec.issueKey;
  const fields = detail.header.filter((f) => !["status", "issue"].includes(f.key.toLowerCase()));
  const status = detail.header.find((f) => f.key.toLowerCase() === "status");
  const parts = status ? status.text.split(/\s+·\s+/).filter(Boolean) : [];
  const instanceId = displayed(detail)?.id;
  return (
    <div aria-label={t("specView.metaLabel")} role="group" className="flex min-h-12 flex-none flex-wrap items-center gap-2.5 border-b border-line px-6 py-2">
      {parts.map((p, i) => {
        // Only the first segment has a tone, and it comes from the core (STA-16).
        const tone = i === 0 ? (detail.statusTone ?? "unrecognized") : null;
        const look = tone ? STATUS[tone] : null;
        const toneText = tone ? t(`specView.statusTone.${tone}` as "specView.statusTone.done") : "";
        return (
          // Free text in a header (a long status, `**Design:** ...`) wraps inside the strip with its
          // marks rendered, instead of running past the edge with raw asterisks (RL-04, RL-05).
          <Chip key={p} block tone={look?.tone ?? "neutral"} icon={look?.icon}>
            {tone ? <span className="sr-only">{t("specView.statusOf", { tone: toneText })}: </span> : null}
            <span>
              <InlineMd text={p} />
            </span>
            {tone === "unrecognized" ? <span className="text-faint"> · {toneText}</span> : null}
          </Chip>
        );
      })}
      {fields.map((f) => (
        <Chip key={f.key} block>
          <span>
            <InlineMd text={t("specView.field", { key: f.key, value: f.text })} />
          </span>
        </Chip>
      ))}
      {url ? (
        <a
          href={url}
          onClick={(e) => {
            e.preventDefault();
            void commands.openExternal(url);
          }}
          aria-label={t("specView.openIssue", { key: key ?? url })}
          className="inline-flex items-center gap-1 font-code text-acc hover:underline"
        >
          {key ?? url}
          <ExternalLink aria-hidden="true" className="size-3" />
        </a>
      ) : null}
      {/* The actions stay together at the right end; on a narrow strip they wrap as one group. */}
      <span className="ml-auto flex flex-none flex-wrap items-center gap-2.5">
      <ProblemBadge
        instanceId={instanceId}
        onClick={() => {
          useReferences.getState().closePanel();
          useProblems.getState().setOpen(true);
        }}
      />
      {instanceId !== undefined ? (
        // The commits that touched the spec folder (HIS-01).
        <button
          type="button"
          className="inline-flex items-center gap-1 text-[12px] text-muted underline hover:text-acc"
          aria-label={t("history.openLabel")}
          onClick={() => void useHistory.getState().show(instanceId)}
        >
          <History aria-hidden="true" className="size-3.5" />
          {t("history.open")}
        </button>
      ) : null}
      <button
        type="button"
        className="inline-flex items-center gap-1 text-[12px] text-muted underline hover:text-acc"
        aria-label={t("export.openLabel")}
        onClick={() => useExport.getState().show(detail)}
      >
        <FileDown aria-hidden="true" className="size-3.5" />
        {t("export.open")}
      </button>
      {key ? (
        // Other specs that cite this one (REF-05).
        <button
          type="button"
          className="text-[12px] text-muted underline hover:text-acc"
          onClick={() => void useReferences.getState().showUses("issueKey", key)}
        >
          {t("references.citedBy", { key })}
        </button>
      ) : null}
      </span>
    </div>
  );
}
