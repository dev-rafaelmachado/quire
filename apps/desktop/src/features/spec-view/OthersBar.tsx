import { Link2Off, SquareArrowOutUpRight } from "lucide-react";
import { t } from "../../lib/i18n";
import { cx, tooltipProps } from "../../ui";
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
        // A link C4a left out: clicking shows where it leads, never its content (SCU-01).
        <button
          key={name}
          type="button"
          aria-pressed={name === file}
          onClick={() => guard(() => show(name))}
          {...tooltipProps(t(reason === "outside" ? "specView.excludedOutsideHint" : "specView.excludedBrokenHint"))}
          className={cx(
            "inline-flex h-6 items-center gap-1.5 rounded-[var(--radius-md)] px-2 font-code text-xs",
            name === file ? "bg-acc-bg text-acc" : "bg-warn-bg text-muted hover:text-text",
          )}
        >
          {reason === "outside" ? (
            <SquareArrowOutUpRight aria-hidden="true" className="size-3 flex-none text-warn" />
          ) : (
            <Link2Off aria-hidden="true" className="size-3 flex-none text-warn" />
          )}
          <span>{name}</span>
          <span className="font-sans text-warn">{t(reason === "outside" ? "specView.excludedOutside" : "specView.excludedBroken")}</span>
        </button>
      ))}
    </div>
  );
}
