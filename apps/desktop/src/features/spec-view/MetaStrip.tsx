import { ExternalLink } from "lucide-react";
import { t } from "../../lib/i18n";
import { commands, type SpecDetail } from "../../lib/ipc";
import { Chip } from "../../ui";
import { STATUS } from "./state";
import { issueUrl } from "./labels";
import { InlineMd } from "../../lib/markdown/InlineMd";

function metaOf(detail: SpecDetail) {
  const fields = detail.header.filter((f) => !["status", "issue"].includes(f.key.toLowerCase()));
  const status = detail.header.find((f) => f.key.toLowerCase() === "status");
  const parts = status ? status.text.split(/\s+·\s+/).filter(Boolean) : [];
  return { fields, parts, url: issueUrl(detail) };
}

/** Whether the header has anything to show in the metadata line. */
export function hasMeta(detail: SpecDetail): boolean {
  const { fields, parts, url } = metaOf(detail);
  return fields.length + parts.length > 0 || url !== null;
}

/** Header fields as chips and the issue link (VIW-07), on the secondary line under the status
 *  strip; the strip's "Metadados" toggle opens and closes it (BAR-05). */
export function MetaStrip({ detail, id }: { detail: SpecDetail; id?: string }) {
  const { fields, parts, url } = metaOf(detail);
  const key = detail.spec.issueKey;
  return (
    <div id={id} aria-label={t("specView.metaLabel")} role="group" className="flex min-h-10 flex-none flex-wrap items-center gap-2.5 border-b border-line px-6 py-2">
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
    </div>
  );
}
