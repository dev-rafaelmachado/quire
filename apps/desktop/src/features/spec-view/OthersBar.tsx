import { Link2Off, SquareArrowOutUpRight } from "lucide-react";
import { useId } from "react";
import { t } from "../../lib/i18n";
import { cx, tooltipProps } from "../../ui";
import { guard } from "../unsaved/store";
import { useSpecView } from "./store";

/** File chooser of the "outros" tab. */
export function OthersBar() {
  const detail = useSpecView((s) => s.detail);
  const file = useSpecView((s) => s.file);
  const show = useSpecView((s) => s.show);
  const hintId = useId();
  if (!detail) return null;
  if (detail.others.length === 0 && detail.excluded.length === 0) {
    // A folder with no file at all says so in the center ("specView.noFiles"); an empty bar on top
    // of it would only repeat it. Otherwise the tab can stay selected after its files went away:
    // say so instead of an empty bar.
    if (detail.tabs.length === 0) return null;
    return (
      <div role="group" aria-label={t("specView.othersFiles")} className="flex flex-none border-b border-line px-6 py-2">
        <p data-others-empty className="m-0 text-xs text-muted">
          {t("specView.othersEmpty")}
        </p>
      </div>
    );
  }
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
      {detail.excluded.map(({ name, reason }) => {
        const hint = t(reason === "outside" ? "specView.excludedOutsideHint" : "specView.excludedBrokenHint");
        // The hint was in the tooltip only, which shows on hover: the keyboard and the screen
        // reader get it as the button's description (T23).
        return (
          // A link C4a left out: clicking shows where it leads, never its content (SCU-01).
          <button
            key={name}
            type="button"
            aria-pressed={name === file}
            aria-describedby={`${hintId}-${reason}`}
            onClick={() => guard(() => show(name))}
            {...tooltipProps(hint)}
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
        );
      })}
      {/* One description per reason, shared by the buttons that have it. */}
      {(["outside", "broken"] as const)
        .filter((reason) => detail.excluded.some((e) => e.reason === reason))
        .map((reason) => (
          <span key={reason} id={`${hintId}-${reason}`} className="sr-only">
            {t(reason === "outside" ? "specView.excludedOutsideHint" : "specView.excludedBrokenHint")}
          </span>
        ))}
    </div>
  );
}
