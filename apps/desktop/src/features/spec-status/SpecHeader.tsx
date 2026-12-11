import { ChevronDown, ChevronRight } from "lucide-react";
import { useId } from "react";
import { t } from "../../lib/i18n";
import type { SpecDetail } from "../../lib/ipc";
import { tooltipProps } from "../../ui";
import { SeenMenu } from "../seen/SeenMenu";
import { displayed } from "../spec-view/labels";
import { hasMeta, MetaStrip } from "../spec-view/MetaStrip";
import { MoreMenu } from "./MoreMenu";
import { StatusStrip } from "./StatusStrip";
import { useSpecStatus } from "./store";

/** The top of the open spec: the status strip with the actions at its right end ("Visto",
 *  "Metadados" and "···"), then the header metadata on a line that can be closed (BAR-01,
 *  BAR-05). The same on every reading tab of the spec. */
export function SpecHeader({ detail }: { detail: SpecDetail }) {
  const instanceId = displayed(detail)?.id;
  const metaOpen = useSpecStatus((s) => s.metaOpen);
  const setMetaOpen = useSpecStatus((s) => s.setMetaOpen);
  const metaId = useId();
  const meta = hasMeta(detail);
  if (instanceId === undefined) return meta ? <MetaStrip detail={detail} /> : null;
  const toggle = metaOpen ? t("statusStrip.metaHide") : t("statusStrip.metaShow");
  return (
    <>
      <StatusStrip instanceId={instanceId} tabs={detail.tabs}>
        {/* "Marcar como não visto" and "Marcar tudo como visto" (SEEN-07). */}
        <SeenMenu detail={detail} />
        {meta ? (
          <button
            type="button"
            aria-expanded={metaOpen}
            aria-controls={metaOpen ? metaId : undefined}
            aria-label={toggle}
            {...tooltipProps(toggle)}
            onClick={() => setMetaOpen(!metaOpen)}
            className="inline-flex min-w-0 max-w-full items-center gap-1 text-[12px] text-muted underline hover:text-acc"
          >
            {metaOpen ? <ChevronDown aria-hidden="true" className="size-3.5 flex-none" /> : <ChevronRight aria-hidden="true" className="size-3.5 flex-none" />}
            <span className="truncate">{t("statusStrip.meta")}</span>
          </button>
        ) : null}
        <MoreMenu detail={detail} />
      </StatusStrip>
      {meta && metaOpen ? <MetaStrip detail={detail} id={metaId} /> : null}
    </>
  );
}
