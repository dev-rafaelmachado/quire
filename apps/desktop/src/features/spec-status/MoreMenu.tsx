import { ChevronDown, ChevronRight, Ellipsis, EyeOff, FileDown, History, ListChecks, Quote } from "lucide-react";
import { Fragment, useEffect, useId, useRef, useState } from "react";
import { t } from "../../lib/i18n";
import type { SpecDetail } from "../../lib/ipc";
import { tooltipProps } from "../../ui";
import { useRovingFocus } from "../../ui/roving";
import { useExport } from "../export/store";
import { useHistory } from "../history/store";
import { useReferences } from "../references/store";
import { useSeen } from "../seen/store";
import { displayed } from "../spec-view/labels";
import { useMenuPlacement } from "./placement";

type Action = "history" | "export" | "citedBy" | "unseen" | "allSeen" | "meta";

/** The metadata line's toggle, when the menu holds it. */
export interface MetaToggle {
  open: boolean;
  toggle: () => void;
}

/** "···" at the right end of the strip: Histórico, Exportar and "Citado por" (BAR-05). The same
 *  keyboard as the other menus of the app (ProjectMenu, SeenMenu): Enter or ↓ opens on the
 *  first item, ↑ on the last, the arrows move, Esc closes and gives the focus back.
 *  When the strip is too narrow to keep "Visto" and "Metadados" on its line, they come here as
 *  well (`seen`, `meta`), after a separator, so the strip keeps one line (T16 review). */
export function MoreMenu({ detail, seen = false, meta }: { detail: SpecDetail; seen?: boolean; meta?: MetaToggle | undefined }) {
  const instanceId = displayed(detail)?.id;
  const key = detail.spec.issueKey;
  const withSeen = seen && instanceId !== undefined;
  const busy = useSeen((s) => s.busy);
  const items: Action[] = [
    ...(instanceId !== undefined ? (["history"] as const) : []),
    "export",
    ...(key ? (["citedBy"] as const) : []),
    ...(withSeen ? (["unseen", "allSeen"] as const) : []),
    ...(meta ? (["meta"] as const) : []),
  ];
  const off = (action: Action) => busy && (action === "unseen" || action === "allSeen");
  const [open, setOpen] = useState(false);
  const [start, setStart] = useState<"first" | "last">("first");
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  // In the scrolling "Estado e ações" panel the menu opens over the window, not cut by it (T23).
  const placement = useMenuPlacement(open, button, list);
  const menuId = useId();
  const roving = useRovingFocus({ items, selected: null, orientation: "vertical", followFocus: false, disabled: off });
  const close = (refocus: boolean) => {
    setOpen(false);
    if (refocus) button.current?.focus();
  };
  useEffect(() => {
    if (!open) return;
    const usable = items.filter((action) => !off(action));
    const first = start === "first" ? usable[0] : usable.at(-1);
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
    // The metadata line opens or closes under the strip: the focus goes back to "···". The other
    // actions move it themselves (a panel, a dialog, or the bar that says what "Visto" did).
    close(action === "meta");
    if (action === "history" && instanceId !== undefined) void useHistory.getState().show(instanceId);
    else if (action === "export") useExport.getState().show(detail);
    else if (action === "citedBy" && key) void useReferences.getState().showUses("issueKey", key);
    else if ((action === "unseen" || action === "allSeen") && instanceId !== undefined) {
      const store = useSeen.getState();
      void (action === "unseen" ? store.unmarkSpec(instanceId) : store.markProject(instanceId));
    } else if (action === "meta") meta?.toggle();
  };
  const label = (action: Action): string => {
    switch (action) {
      case "history":
        return t("history.openLabel");
      case "export":
        return t("export.openLabel");
      case "citedBy":
        return t("references.citedBy", { key: key ?? "" });
      case "unseen":
        return t("seen.unseenSpec");
      case "allSeen":
        return t("seen.allSeen");
      case "meta":
        return meta?.open ? t("statusStrip.metaHide") : t("statusStrip.metaShow");
    }
  };
  const scope = (action: Action) =>
    action === "unseen" ? t("seen.unseenSpecScope") : action === "allSeen" ? t("seen.allSeenScope", { project: detail.project.displayName }) : null;
  const Icon = { history: History, export: FileDown, citedBy: Quote, unseen: EyeOff, allSeen: ListChecks, meta: meta?.open ? ChevronDown : ChevronRight } as const;
  // A line between the spec's own actions, "Visto" and the metadata.
  const startsGroup = (action: Action, index: number) => index > 0 && (action === "unseen" || action === "meta");
  return (
    <div ref={box} className="relative flex-none">
      <button
        ref={button}
        type="button"
        data-more-menu
        // It holds "Visto" when the strip is narrow: the "Visto" bar gives the focus back here.
        data-seen-menu={withSeen || undefined}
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
          ref={list}
          id={menuId}
          role="menu"
          aria-label={t("statusStrip.moreItems")}
          style={placement}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.preventDefault();
              e.stopPropagation();
              close(true);
            } else if (e.key === "Tab") close(false);
          }}
          className="absolute top-[calc(100%+4px)] right-0 z-20 flex w-[240px] max-w-[calc(100vw-32px)] flex-col rounded-[var(--radius-md)] border border-line-strong bg-panel p-1 shadow-xl"
        >
          {items.map((action, index) => {
            const Glyph = Icon[action];
            const note = scope(action);
            return (
              <Fragment key={action}>
                {startsGroup(action, index) ? <div role="separator" className="mx-1 my-1 h-px flex-none bg-line" /> : null}
                <button
                  type="button"
                  role="menuitem"
                  {...roving.item(action)}
                  disabled={off(action)}
                  onClick={() => run(action)}
                  className="flex min-w-0 items-center gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left text-[12.5px] text-text hover:bg-raise focus-visible:bg-raise disabled:text-line-strong"
                >
                  <Glyph aria-hidden="true" className="size-3.5 flex-none text-muted" />
                  {note ? (
                    <span className="flex min-w-0 flex-col">
                      <span className="break-words">{label(action)}</span>
                      <span className="break-words text-[12px] text-muted">{note}</span>
                    </span>
                  ) : (
                    <span className="min-w-0 break-words">{label(action)}</span>
                  )}
                </button>
              </Fragment>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}
