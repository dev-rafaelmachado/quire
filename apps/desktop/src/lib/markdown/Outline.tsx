import { t } from "../i18n";
import { cx } from "../../ui";
import { useRovingFocus } from "../../ui/roving";
import type { OutlineEntry } from "./pipeline";

interface OutlineProps {
  entries: readonly OutlineEntry[];
  active: string | null;
  onNavigate: (id: string) => void;
}

/** "Neste arquivo": headings of the file, the visible one highlighted (VIW-05). One Tab stop for
 *  the whole list, on the visible heading; ↑/↓, Home and End move between headings and Enter goes
 *  to one (KBD-01), so a long file does not cost a Tab per heading. The stop remembers where the
 *  arrows left the focus only while the focus stays in the list or in its panel (the panel's ✕
 *  and back); once it leaves, as when the panel closes, the next entry, the panel reopened
 *  included, lands on the highlighted heading again, not on the last one visited (T23). */
export function Outline({ entries, active, onNavigate }: OutlineProps) {
  const ids = entries.map((e) => e.id);
  const roving = useRovingFocus<string>({ items: ids, selected: active, orientation: "vertical", followFocus: false });
  return (
    <nav
      aria-label={t("markdown.outlineLabel")}
      className="flex min-h-0 flex-col gap-px overflow-y-auto px-2 pt-3.5 pb-2"
      onBlur={(e) => {
        // The panel over the content is a dialog that also holds its ✕: moving there and back
        // keeps the place. Docked, the list is the whole column.
        const scope = e.currentTarget.closest('[role="dialog"]') ?? e.currentTarget;
        if (!(e.relatedTarget instanceof Node && scope.contains(e.relatedTarget))) roving.forget();
      }}
    >
      <h2 className="m-0 px-3 pb-2 text-[11px] font-semibold tracking-[.06em] text-faint uppercase">{t("markdown.outline")}</h2>
      {entries.map((e) => (
        <button
          key={e.id}
          type="button"
          aria-current={e.id === active ? "location" : undefined}
          {...roving.item(e.id)}
          onClick={() => onNavigate(e.id)}
          className={cx(
            "block w-full truncate rounded-[var(--radius-md)] py-[5px] pr-3 text-left text-[12.5px]",
            e.depth >= 3 ? "pl-7" : "pl-3.5",
            e.id === active ? "bg-acc-bg font-semibold text-acc" : "text-muted hover:bg-raise hover:text-text",
          )}
        >
          {e.title}
        </button>
      ))}
    </nav>
  );
}
