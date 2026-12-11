import { TriangleAlert } from "lucide-react";
import { t } from "../../lib/i18n";
import { cx, ErrorText } from "../../ui";
import type { HitCheck } from "./store";

/** Why a search result was not opened (R4, FND-05): it is no longer in that copy, it is there
 *  more than once now, or it could not be checked. Icon and words, never colour alone. */
export function HitNotice({ notice, className }: { notice: Exclude<HitCheck, { kind: "found" }>; className?: string }) {
  return (
    <p role="alert" className={cx("m-0 flex items-start gap-2 rounded-[var(--radius-md)] bg-warn-bg px-3 py-2 text-[12.5px] text-text", className)}>
      <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 flex-none text-warn" />
      <span className="min-w-0 flex-1">
        {notice.kind === "failed" ? (
          <>
            {t("search.checkFailed")} <ErrorText error={notice.error} />
          </>
        ) : notice.kind === "ambiguous" ? (
          t("search.ambiguous")
        ) : (
          t("search.gone")
        )}
      </span>
    </p>
  );
}
