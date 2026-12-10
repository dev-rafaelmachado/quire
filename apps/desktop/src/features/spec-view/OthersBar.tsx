import { t } from "../../lib/i18n";
import { cx } from "../../ui";
import { guard } from "../unsaved/store";
import { useSpecView } from "./store";

/** File chooser of the "outros" tab. */
export function OthersBar() {
  const detail = useSpecView((s) => s.detail);
  const file = useSpecView((s) => s.file);
  const show = useSpecView((s) => s.show);
  if (!detail) return null;
  return (
    <div role="group" aria-label={t("specView.othersFiles")} className="flex flex-none flex-wrap gap-1.5 border-b border-line px-6 py-2">
      {detail.others.map((name) => (
        <button
          key={name}
          type="button"
          aria-pressed={name === file}
          onClick={() => guard(() => show(name))}
          className={cx(
            "h-6 rounded-[var(--radius-md)] px-2 font-code text-xs",
            name === file ? "bg-acc-bg text-acc" : "bg-raise text-muted hover:text-text",
          )}
        >
          {name}
        </button>
      ))}
      {detail.excluded.map(({ name, reason }) => (
        <span
          key={name}
          title={t(reason === "outside" ? "specView.excludedOutsideHint" : "specView.excludedBrokenHint")}
          className="inline-flex h-6 items-center gap-1.5 rounded-[var(--radius-md)] bg-warn-bg px-2 font-code text-xs text-faint"
        >
          <span className="line-through decoration-faint/60">{name}</span>
          <span className="font-sans text-warn">{t(reason === "outside" ? "specView.excludedOutside" : "specView.excludedBroken")}</span>
        </span>
      ))}
    </div>
  );
}
