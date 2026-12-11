import { Check, ChevronDown } from "lucide-react";
import { type RefObject, useEffect, useId, useRef, useState } from "react";
import { t } from "../../lib/i18n";
import type { ProjectOption } from "../../lib/ipc";
import { cx } from "../../ui";
import { useRovingFocus } from "../../ui/roving";
import { ariaKeys } from "../shortcuts/catalog";

/** The "all projects" item; a project key is never empty. */
const ALL = "";

/** "Projeto" of the queue filters: an app-drawn menu like "Visto" (`SeenMenu`), not the native
 *  `<select>`, whose popup ignored the theme. Keyboard: Enter, Space or ↓ opens on the checked
 *  item, ↑ on the last; the arrows, Home and End move; Enter picks; Esc closes and gives the focus
 *  back to the button; `/` (QueueView) focuses the button. */
export function ProjectMenu({
  projects,
  value,
  onChange,
  buttonRef,
}: {
  projects: readonly ProjectOption[];
  /** The project filtered on, or "" for all. */
  value: string;
  onChange: (project: string) => void;
  buttonRef: RefObject<HTMLButtonElement | null>;
}) {
  const [open, setOpen] = useState(false);
  const [start, setStart] = useState<"checked" | "last">("checked");
  const box = useRef<HTMLDivElement>(null);
  const labelId = useId();
  const valueId = useId();
  const menuId = useId();
  const options = [
    { key: ALL, label: t("queue.allProjects") },
    ...projects.map((p) => ({ key: p.key, label: t("queue.projectOption", { label: p.label, n: p.count }) })),
    // A filter on a project with nothing left still shows, so it can be seen and changed.
    ...(value && !projects.some((p) => p.key === value) ? [{ key: value, label: value }] : []),
  ];
  const keys = options.map((o) => o.key);
  const current = options.find((o) => o.key === value) ?? options[0];
  const roving = useRovingFocus({ items: keys, selected: value, orientation: "vertical", loop: false, followFocus: false });
  const close = (refocus: boolean) => {
    setOpen(false);
    if (refocus) buttonRef.current?.focus();
  };
  useEffect(() => {
    if (!open) return;
    roving.focus(start === "last" ? (keys.at(-1) ?? ALL) : keys.includes(value) ? value : ALL);
    const onDown = (e: PointerEvent) => {
      if (e.target instanceof Node && !box.current?.contains(e.target)) setOpen(false);
    };
    document.addEventListener("pointerdown", onDown);
    return () => document.removeEventListener("pointerdown", onDown);
    // Only when it opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  const pick = (key: string) => {
    close(true);
    if (key !== value) onChange(key);
  };
  return (
    <div ref={box} className="relative flex min-w-0 items-center gap-2 text-xs text-muted">
      <span id={labelId}>{t("queue.project")}</span>
      <button
        ref={buttonRef}
        type="button"
        data-project-menu
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-labelledby={`${labelId} ${valueId}`}
        aria-keyshortcuts={ariaKeys("queueFilter")}
        onClick={() => {
          setStart("checked");
          setOpen((o) => !o);
        }}
        onKeyDown={(e) => {
          if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
          e.preventDefault();
          setStart(e.key === "ArrowDown" ? "checked" : "last");
          setOpen(true);
        }}
        className="inline-flex h-[30px] max-w-[260px] min-w-0 items-center gap-1.5 rounded-[var(--radius-md)] border border-line-strong bg-bg px-2.5 text-[12.5px] text-text outline-none hover:bg-raise focus-visible:border-acc"
      >
        <span id={valueId} className="min-w-0 truncate">
          {current?.label}
        </span>
        <ChevronDown aria-hidden="true" className="size-3.5 flex-none text-muted" />
      </button>
      {open ? (
        <div
          id={menuId}
          role="menu"
          aria-label={t("queue.project")}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.preventDefault();
              e.stopPropagation();
              close(true);
            } else if (e.key === "Tab") close(false);
          }}
          className="absolute top-[calc(100%+4px)] left-0 z-20 flex max-h-[320px] w-max min-w-[220px] max-w-[calc(100vw-32px)] flex-col overflow-y-auto rounded-[var(--radius-md)] border border-line-strong bg-panel p-1 shadow-xl"
        >
          {options.map((o) => {
            const checked = o.key === value;
            return (
              <button
                key={o.key}
                type="button"
                role="menuitemradio"
                aria-checked={checked}
                {...roving.item(o.key)}
                onClick={() => pick(o.key)}
                className={cx(
                  "flex min-w-0 items-center gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[12.5px] hover:bg-raise focus-visible:bg-raise",
                  checked ? "font-medium text-text" : "text-muted",
                )}
              >
                <Check aria-hidden="true" className={cx("size-3.5 flex-none text-acc", checked ? "visible" : "invisible")} />
                <span className="min-w-0 truncate">{o.label}</span>
              </button>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}
