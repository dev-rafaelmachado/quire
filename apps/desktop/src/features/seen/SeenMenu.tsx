import { ChevronDown, Eye } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { t } from "../../lib/i18n";
import type { SpecDetail } from "../../lib/ipc";
import { tooltipProps } from "../../ui";
import { useRovingFocus } from "../../ui/roving";
import { displayed } from "../spec-view/labels";
import { useMenuPlacement } from "../spec-status/placement";
import { useSeen } from "./store";

type Item = "unseen" | "allSeen";
const ITEMS: Item[] = ["unseen", "allSeen"];

/** "Visto" in the strip of the spec: "Marcar como não visto" (this spec, in this copy) and
 *  "Marcar tudo como visto" (every spec of the project, in this copy). Both can be undone from
 *  the bar that follows (SEEN-07). Keyboard: Enter or ↓ opens on the first item, ↑ on the last,
 *  Esc closes and gives the focus back to the button. */
export function SeenMenu({ detail }: { detail: SpecDetail }) {
  const instanceId = displayed(detail)?.id;
  const busy = useSeen((s) => s.busy);
  const [open, setOpen] = useState(false);
  const [start, setStart] = useState<"first" | "last">("first");
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  // In the scrolling "Estado e ações" panel the menu opens over the window, not cut by it (T23).
  const placement = useMenuPlacement(open, button, list);
  const menuId = useId();
  const roving = useRovingFocus({ items: ITEMS, selected: null, orientation: "vertical", followFocus: false });
  const close = (refocus: boolean) => {
    setOpen(false);
    if (refocus) button.current?.focus();
  };
  useEffect(() => {
    if (!open) return;
    roving.focus(start === "first" ? "unseen" : "allSeen");
    const onDown = (e: PointerEvent) => {
      if (e.target instanceof Node && !box.current?.contains(e.target)) setOpen(false);
    };
    document.addEventListener("pointerdown", onDown);
    return () => document.removeEventListener("pointerdown", onDown);
    // Only when it opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  if (instanceId === undefined) return null;
  const run = (item: Item) => {
    close(false);
    const seen = useSeen.getState();
    void (item === "unseen" ? seen.unmarkSpec(instanceId) : seen.markProject(instanceId));
  };
  const label = (item: Item) => (item === "unseen" ? t("seen.unseenSpec") : t("seen.allSeen"));
  const scope = (item: Item) => (item === "unseen" ? t("seen.unseenSpecScope") : t("seen.allSeenScope", { project: detail.project.displayName }));
  return (
    <div ref={box} className="relative min-w-0">
      <button
        ref={button}
        type="button"
        data-seen-menu
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-label={t("seen.menuLabel")}
        // The app's tooltip: the native one covered the menu's first item for a moment (T14).
        {...tooltipProps(t("seen.menuLabel"))}
        disabled={busy}
        onClick={() => {
          setStart("first");
          setOpen((o) => !o);
        }}
        onKeyDown={(e) => {
          if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
          e.preventDefault();
          setStart(e.key === "ArrowDown" ? "first" : "last");
          setOpen(true);
        }}
        className="inline-flex min-w-0 max-w-full items-center gap-1 text-[12px] text-muted underline hover:text-acc disabled:text-line-strong"
      >
        <Eye aria-hidden="true" className="size-3.5 flex-none" />
        <span className="truncate">{t("seen.menu")}</span>
        <ChevronDown aria-hidden="true" className="size-3 flex-none" />
      </button>
      {open ? (
        <div
          ref={list}
          id={menuId}
          role="menu"
          aria-label={t("seen.menuItems")}
          style={placement}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.preventDefault();
              e.stopPropagation();
              close(true);
            } else if (e.key === "Tab") close(false);
          }}
          className="absolute top-[calc(100%+4px)] right-0 z-20 flex w-[260px] max-w-[calc(100vw-32px)] flex-col rounded-[var(--radius-md)] border border-line-strong bg-panel p-1 shadow-xl"
        >
          {ITEMS.map((item) => (
            <button
              key={item}
              type="button"
              role="menuitem"
              {...roving.item(item)}
              onClick={() => run(item)}
              className="flex min-w-0 flex-col items-start rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left hover:bg-raise focus-visible:bg-raise"
            >
              <span className="text-[12.5px] text-text">{label(item)}</span>
              <span className="text-[12px] text-muted">{scope(item)}</span>
            </button>
          ))}
        </div>
      ) : null}
    </div>
  );
}
