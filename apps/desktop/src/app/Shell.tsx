import { PanelLeft, PanelRight, X } from "lucide-react";
import {
  useEffect,
  useLayoutEffect,
  useRef,
  useSyncExternalStore,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode,
  type Ref,
} from "react";
import { t } from "../lib/i18n";
import { cx, hideTooltip, IconButton, TooltipLayer } from "../ui";
import { columnMode, shortcutColumn, SHORTCUTS, useColumns, type Column, type ColumnMode } from "./columns";

interface ShellProps {
  top: ReactNode;
  side: ReactNode;
  main: ReactNode;
  /** Contextual right column (outline, task detail, lessons); omitted when empty. */
  right?: ReactNode;
  /** Right column width: 248 px (outline) or 320 px (task detail). */
  rightWidth?: 248 | 320;
  /** The panel of the right column was closed by the reader (not docked by a wider window). */
  onRightClosed?: () => void;
  status: ReactNode;
  /** Modal dialogs of the app: kept outside the columns, so an open panel never makes them inert. */
  overlays?: ReactNode;
}

const SIDE_ID = "shell-side";
const RIGHT_ID = "shell-right";

function subscribeWidth(onChange: () => void): () => void {
  window.addEventListener("resize", onChange);
  return () => window.removeEventListener("resize", onChange);
}

/** `window.innerWidth`: CSS pixels, already adjusted to the zoom (UX-03). */
function useWindowWidth(): number {
  return useSyncExternalStore(subscribeWidth, () => window.innerWidth);
}

const TABBABLE = "a[href], button, input, select, textarea, [tabindex], [contenteditable=true]";

/** Controls of `root` reached by Tab, in order. */
function tabbables(root: HTMLElement): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(TABBABLE)].filter(
    (el) => el.tabIndex >= 0 && !(el instanceof HTMLButtonElement && el.disabled) && !el.closest("[hidden], [inert]"),
  );
}

/** Window layout from docs/design/README.md: 48 px top bar, 272 px sidebar, center,
 *  248 px contextual column and 28 px status bar. Below L1 the right column turns into a panel
 *  over the content and below L2 the sidebar into a drawer (B7). Every column keeps its place
 *  in the tree whatever the width, so a resize never remounts the center (LAY-04). */
export function Shell({ top, side, main, right, rightWidth = 248, onRightClosed, status, overlays }: ShellProps) {
  const width = useWindowWidth();
  const collapsed = useColumns((s) => s.collapsed);
  const open = useColumns((s) => s.open);
  const hasRight = right !== undefined && right !== null && right !== false;
  const sideMode = columnMode("side", width, collapsed.side, open);
  const rightMode: ColumnMode = hasRight ? columnMode("right", width, collapsed.right, open) : "closed";
  const overlay: Column | null = sideMode === "overlay" ? "side" : rightMode === "overlay" ? "right" : null;

  const sideRef = useRef<HTMLDivElement>(null);
  const rightRef = useRef<HTMLDivElement>(null);
  const sideButton = useRef<HTMLButtonElement>(null);
  const rightButton = useRef<HTMLButtonElement>(null);
  /** What had the focus when a panel opened; it gets the focus back when the panel closes. */
  const opener = useRef<HTMLElement | null>(null);

  useEffect(() => {
    void useColumns.getState().load();
  }, []);

  // An opening panel closes any tooltip, shown or about to show: the header goes inert under
  // the scrim and a tooltip from it would sit over the panel (T29).
  useLayoutEffect(() => {
    if (overlay !== null) hideTooltip();
  }, [overlay]);

  // A panel whose column is docked again (wider window) or went away is no longer open.
  useEffect(() => {
    if (open !== null && open !== overlay) useColumns.getState().setOpen(null);
  }, [open, overlay]);

  /** Closes the open panel: its button, its toggle, Esc or a click on the backdrop. */
  const closePanel = () => {
    useColumns.getState().setOpen(null);
    if (overlay === "right") onRightClosed?.();
  };

  const toggle = (column: Column) => {
    const mode = column === "side" ? sideMode : rightMode;
    const box = column === "side" ? sideRef.current : rightRef.current;
    const button = column === "side" ? sideButton.current : rightButton.current;
    const { setCollapsed, setOpen, open: current } = useColumns.getState();
    if (mode === "docked" || mode === "collapsed") {
      // An explicit choice: the only thing kept (LAY-05).
      const focusInside = box?.contains(document.activeElement) ?? false;
      setCollapsed(column, mode === "docked");
      if (focusInside) button?.focus();
    } else if (mode === "overlay") {
      closePanel();
    } else {
      if (current === null) opener.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      setOpen(column);
    }
  };
  const toggleRef = useRef(toggle);
  const closeRef = useRef(closePanel);
  useLayoutEffect(() => {
    toggleRef.current = toggle;
    closeRef.current = closePanel;
  });

  // Ctrl+B and Ctrl+Shift+B (see SHORTCUTS for why not Ctrl+Alt+B).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const column = shortcutColumn(e);
      if (column === null || (column === "right" && !hasRight)) return;
      e.preventDefault();
      toggleRef.current(column);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [hasRight]);

  // Opening moves the focus into the panel; closing gives it back to whatever opened it.
  const shown = useRef<Column | null>(null);
  useLayoutEffect(() => {
    const was = shown.current;
    shown.current = overlay;
    if (overlay !== null && overlay !== was) {
      const box = overlay === "side" ? sideRef.current : rightRef.current;
      if (!box) return;
      // Opened by the app rather than by its toggle (Enter on a task, B4c): what had the focus
      // still has it here, and gets it back on close.
      const active = document.activeElement;
      if (was === null && opener.current === null && active instanceof HTMLElement && active !== document.body && !box.contains(active)) opener.current = active;
      const controls = tabbables(box);
      const first = controls.find((el) => !el.closest("[data-panel-bar]")) ?? controls[0] ?? box;
      first.focus({ preventScroll: true });
    } else if (overlay === null && was !== null) {
      const back = opener.current;
      opener.current = null;
      // A wider window docked the panel: the focus stays where the reader left it.
      const box = was === "side" ? sideRef.current : rightRef.current;
      if (box && !box.hidden && box.contains(document.activeElement)) return;
      // Opened by its shortcut with nothing focused, the opener is the body: the focus would be
      // lost with no ring anywhere, so it goes to the panel's toggle button instead.
      const visible = back !== null && back !== document.body && back.isConnected && !back.closest("[hidden], [inert]");
      if (visible) back.focus({ preventScroll: true });
      else (was === "side" ? sideButton.current : rightButton.current)?.focus({ preventScroll: true });
    }
  }, [overlay]);

  // Esc closes the panel wherever the focus is in the window: a click on the inert header leaves
  // it on the body, out of the panel's own handler. It is read in the capture phase, before any
  // other dialog acts on the key, and left alone while one of them (palette, unsaved changes,
  // a menu) is open or has the focus.
  useEffect(() => {
    if (overlay === null) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      const box = overlay === "side" ? sideRef.current : rightRef.current;
      const focused = document.activeElement;
      if (!box || (focused && box.contains(focused))) return;
      if (focused?.closest('[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]')) return;
      if ([...document.querySelectorAll('[aria-modal="true"], [role="alertdialog"]')].some((el) => el !== box)) return;
      e.preventDefault();
      closeRef.current();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [overlay]);

  /** Esc closes the panel; Tab stays inside it (the rest of the window is inert). */
  const onPanelKey = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Escape" && !e.defaultPrevented) {
      e.preventDefault();
      e.stopPropagation();
      closePanel();
      return;
    }
    if (e.key !== "Tab") return;
    const controls = tabbables(e.currentTarget);
    const first = controls[0];
    const last = controls.at(-1);
    if (!first || !last) return;
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  };

  const panelBar = (column: Column) =>
    overlay === column ? (
      <div data-panel-bar className="flex h-9 flex-none items-center justify-end border-b border-line px-2">
        <IconButton label={t("layout.closePanel")} icon={<X className="size-4" />} onClick={closePanel} />
      </div>
    ) : null;

  const background = overlay !== null;
  const sideShown = sideMode === "docked" || sideMode === "overlay";
  const rightShown = rightMode === "docked" || rightMode === "overlay";

  return (
    <div className="flex h-screen flex-col overflow-hidden bg-bg text-[13px] text-text">
      <header inert={background} className="@container flex h-12 flex-none items-center gap-3 border-b border-line bg-side pr-3 pl-4">
        <ColumnToggle column="side" mode={sideMode} controls={SIDE_ID} buttonRef={sideButton} onToggle={() => toggle("side")} />
        {top}
        {hasRight ? <ColumnToggle column="right" mode={rightMode} controls={RIGHT_ID} buttonRef={rightButton} onToggle={() => toggle("right")} /> : null}
      </header>
      <div className="relative flex min-h-0 flex-1">
        <div
          ref={sideRef}
          id={SIDE_ID}
          hidden={!sideShown}
          inert={background && overlay !== "side"}
          role={overlay === "side" ? "dialog" : undefined}
          aria-modal={overlay === "side" ? true : undefined}
          aria-label={overlay === "side" ? t("sidebar.region") : undefined}
          onKeyDown={overlay === "side" ? onPanelKey : undefined}
          className={cx(
            "w-[272px] flex-col overflow-hidden border-r border-line bg-side",
            sideShown && "flex",
            overlay === "side" ? "absolute inset-y-0 left-0 z-40 max-w-[calc(100%-48px)] shadow-2xl" : "flex-none",
          )}
        >
          {panelBar("side")}
          <nav className="flex min-h-0 flex-1 flex-col overflow-hidden">{side}</nav>
        </div>
        <main inert={background} className="flex min-w-0 flex-1 flex-col">
          {main}
        </main>
        {hasRight ? (
          <div
            ref={rightRef}
            id={RIGHT_ID}
            hidden={!rightShown}
            inert={background && overlay !== "right"}
            role={overlay === "right" ? "dialog" : undefined}
            aria-modal={overlay === "right" ? true : undefined}
            aria-label={overlay === "right" ? t("layout.rightPanel") : undefined}
            onKeyDown={overlay === "right" ? onPanelKey : undefined}
            className={cx(
              "flex-col overflow-hidden border-l border-line bg-side",
              rightShown && "flex",
              overlay === "right" ? "absolute inset-y-0 right-0 z-40 max-w-[calc(100%-48px)] shadow-2xl" : "flex-none",
            )}
            style={{ width: rightWidth }}
          >
            {panelBar("right")}
            <aside className="flex min-h-0 flex-1 flex-col overflow-hidden">{right}</aside>
          </div>
        ) : null}
      </div>
      <footer inert={background} className="@container flex h-7 flex-none items-center gap-3 border-t border-line bg-side px-4 text-xs text-muted">
        {status}
      </footer>
      {/* The backdrop covers the whole window, header and status bar included: they are inert
          under an open panel, so they dim with the rest and never look clickable. It sits in the
          root stacking context, under the panel (z-40) and the dialogs (z-50). */}
      {background ? (
        <div aria-hidden="true" data-shell-backdrop className="fixed inset-0 z-30 bg-scrim" onMouseDown={closePanel} />
      ) : null}
      {overlays}
      <TooltipLayer />
    </div>
  );
}

interface ColumnToggleProps {
  column: Column;
  mode: ColumnMode;
  controls: string;
  buttonRef: Ref<HTMLButtonElement>;
  onToggle: () => void;
}

/** Collapses or shows a column; named for assistive technology, with its shortcut (LAY-07). */
function ColumnToggle({ column, mode, controls, buttonRef, onToggle }: ColumnToggleProps) {
  // Named for what a click does now: collapse a docked column, hide an open panel, show it.
  const label =
    column === "side"
      ? t(mode === "docked" ? "layout.collapseSidebar" : mode === "overlay" ? "layout.hideSidebar" : "layout.showSidebar")
      : t(mode === "docked" ? "layout.collapseRight" : mode === "overlay" ? "layout.hideRight" : "layout.showRight");
  const { keys, aria } = SHORTCUTS[column];
  const Icon = column === "side" ? PanelLeft : PanelRight;
  return (
    <IconButton
      ref={buttonRef}
      label={label}
      // The app's tooltip, not the native one: WebKitGTK showed a "Mostrar…" tooltip scheduled
      // by the hover after the click, over the panel's close button, even with the title gone
      // (T29). Ours closes on pointerdown and when the panel opens.
      tip={t("layout.withShortcut", { label, keys })}
      aria-keyshortcuts={aria}
      aria-expanded={mode === "docked" || mode === "overlay"}
      aria-controls={controls}
      icon={<Icon className="size-4" />}
      onClick={onToggle}
    />
  );
}
