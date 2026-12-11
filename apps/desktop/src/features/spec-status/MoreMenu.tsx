import { Ellipsis, FileDown, History, Quote } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { t } from "../../lib/i18n";
import type { SpecDetail } from "../../lib/ipc";
import { tooltipProps } from "../../ui";
import { useRovingFocus } from "../../ui/roving";
import { useExport } from "../export/store";
import { useHistory } from "../history/store";
import { useReferences } from "../references/store";
import { displayed } from "../spec-view/labels";

type Action = "history" | "export" | "citedBy";

/** "···" at the right end of the strip: Histórico, Exportar and "Citado por" (BAR-05). The same
 *  keyboard as the other menus of the app (ProjectMenu, SeenMenu): Enter or ↓ opens on the
 *  first item, ↑ on the last, the arrows move, Esc closes and gives the focus back. */
export function MoreMenu({ detail }: { detail: SpecDetail }) {
  const instanceId = displayed(detail)?.id;
  const key = detail.spec.issueKey;
  const items: Action[] = [...(instanceId !== undefined ? (["history"] as const) : []), "export", ...(key ? (["citedBy"] as const) : [])];
  const [open, setOpen] = useState(false);
  const [start, setStart] = useState<"first" | "last">("first");
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const menuId = useId();
  const roving = useRovingFocus({ items, selected: null, orientation: "vertical", followFocus: false });
  const close = (refocus: boolean) => {
    setOpen(false);
    if (refocus) button.current?.focus();
  };
  useEffect(() => {
    if (!open) return;
    const first = start === "first" ? items[0] : items.at(-1);
    if (first) roving.focus(first);
    const onDown = (e: PointerEvent) => {
      if (e.target instanceof Node && !box.current?.contains(e.target)) setOpen(false);
    };
    document.addEventListener("pointerdown", onDown);
    return () => document.removeEventListener("pointerdown", onDown);
    // Only when it opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  const run = (action: Action) => {
    close(false);
    if (action === "history" && instanceId !== undefined) void useHistory.getState().show(instanceId);
    else if (action === "export") useExport.getState().show(detail);
    else if (action === "citedBy" && key) void useReferences.getState().showUses("issueKey", key);
  };
  const label = (action: Action) =>
    action === "history" ? t("history.openLabel") : action === "export" ? t("export.openLabel") : t("references.citedBy", { key: key ?? "" });
  const Icon = { history: History, export: FileDown, citedBy: Quote } as const;
  return (
    <div ref={box} className="relative flex-none">
      <button
        ref={button}
        type="button"
        data-more-menu
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-label={t("statusStrip.more")}
        {...tooltipProps(t("statusStrip.more"))}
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
        className="inline-flex size-7 items-center justify-center rounded-[var(--radius-sm)] text-muted hover:bg-raise hover:text-text aria-expanded:bg-raise"
      >
        <Ellipsis aria-hidden="true" className="size-4" />
      </button>
      {open ? (
        <div
          id={menuId}
          role="menu"
          aria-label={t("statusStrip.moreItems")}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.preventDefault();
              e.stopPropagation();
              close(true);
            } else if (e.key === "Tab") close(false);
          }}
          className="absolute top-[calc(100%+4px)] right-0 z-20 flex w-[240px] max-w-[calc(100vw-32px)] flex-col rounded-[var(--radius-md)] border border-line-strong bg-panel p-1 shadow-xl"
        >
          {items.map((action) => {
            const Glyph = Icon[action];
            return (
              <button
                key={action}
                type="button"
                role="menuitem"
                {...roving.item(action)}
                onClick={() => run(action)}
                className="flex min-w-0 items-center gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[12.5px] text-text hover:bg-raise focus-visible:bg-raise"
              >
                <Glyph aria-hidden="true" className="size-3.5 flex-none text-muted" />
                <span className="min-w-0 break-words">{label(action)}</span>
              </button>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}
