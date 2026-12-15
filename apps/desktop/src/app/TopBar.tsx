import { ArrowLeft, ArrowRight, Layers, Moon, Search, SlidersHorizontal, Sun } from "lucide-react";
import type { CSSProperties, ReactNode } from "react";
import { ariaKeys, keysText, keyText, shortcut } from "../features/shortcuts/catalog";
import { t } from "../lib/i18n";
import { IconButton, tooltipProps } from "../ui";
import { useTheme } from "./theme";

interface TopBarProps {
  /** Project and spec of the open view, if any. */
  crumbs?: { project: string; spec: string } | undefined;
  /** Instance badge (T20) and other actions. */
  actions?: ReactNode;
  onPreferences?: () => void;
  /** The search field (B2): opens the palette, which finds specs, commands and text. */
  onFind?: () => void;
  /** Back and forward (REF-07); a direction is disabled when there is nowhere to go. */
  navigation?: { canBack: boolean; canForward: boolean; onBack: () => void; onForward: () => void };
}

export function TopBar({ crumbs, actions, onPreferences, onFind, navigation }: TopBarProps) {
  const theme = useTheme((s) => s.theme);
  const toggle = useTheme((s) => s.toggle);
  return (
    <>
      {/* 204 px: with the 28 px sidebar toggle before it, the brand ends where the sidebar does.
          Below 1100 px of header it takes only its own width: the empty part goes to the
          breadcrumb, which needs it there (LZO-07). */}
      <div className="flex w-[204px] flex-none items-center gap-2 @max-[1100px]:w-auto">
        <Layers aria-hidden="true" className="size-[18px] text-acc" />
        {/* Below L2 the wordmark leaves its room to the breadcrumb; the icon stays. */}
        <span className="text-sm font-semibold tracking-tight @max-[800px]:sr-only">{t("app.name")}</span>
      </div>
      {navigation ? (
        <div className="flex flex-none items-center gap-0.5">
          <IconButton
            label={t("navigation.back", { keys: keysText("back") })}
            tip={t("navigation.back", { keys: keysText("back") })}
            aria-keyshortcuts={ariaKeys("back")}
            icon={<ArrowLeft className="size-4" />}
            disabled={!navigation.canBack}
            className="disabled:opacity-40 disabled:hover:bg-transparent"
            onClick={navigation.onBack}
          />
          <IconButton
            label={t("navigation.forward", { keys: keysText("forward") })}
            tip={t("navigation.forward", { keys: keysText("forward") })}
            aria-keyshortcuts={ariaKeys("forward")}
            icon={<ArrowRight className="size-4" />}
            disabled={!navigation.canForward}
            className="disabled:opacity-40 disabled:hover:bg-transparent"
            onClick={navigation.onForward}
          />
        </div>
      ) : null}
      {crumbs ? (
        // The breadcrumb asks for its natural width (`flex-auto`) and the instance badge shrinks
        // before it, so a long branch never eats the project (LZO-07); see `InstanceBadge`.
        // Inside it the spec name has priority (RL-06, T23): it never shrinks (`flex-none`) and
        // the project gives its width up first, down to `--crumb-lead`: 8 characters plus the
        // separator (22 px). With a shrink factor here instead (999 against 1) the spec still
        // lost a fraction of a pixel next to a visible project, enough to show the ellipsis at
        // 960 px and 100%. Below L2 (640 px CSS at 960 px and 150% zoom) the project collapses
        // altogether, still read by screen readers and kept in the spec's tooltip. Tooltips here
        // are the app's own, like the rest of the header.
        <nav
          aria-label={t("topbar.breadcrumb")}
          style={{ "--crumb-lead": `calc(${Math.min(8, crumbs.project.length)}ch + 22px)` } as CSSProperties}
          className="flex min-w-0 flex-auto items-center whitespace-nowrap"
        >
          <span data-crumb-lead className="flex min-w-0 items-center overflow-hidden">
            <span data-crumb="project" className="min-w-0 truncate text-muted @max-[800px]:sr-only" {...tooltipProps(crumbs.project)}>
              {crumbs.project}
            </span>
            <span aria-hidden="true" className="flex-none px-2 text-faint @max-[800px]:hidden">
              /
            </span>
          </span>
          <span
            data-crumb="spec"
            className="max-w-[calc(100%-var(--crumb-lead))] flex-none truncate font-medium @max-[800px]:max-w-full"
            {...tooltipProps(`${crumbs.project} / ${crumbs.spec}`)}
          >
            {crumbs.spec}
          </span>
        </nav>
      ) : (
        <div className="flex-1" />
      )}
      {actions}
      {onFind ? <FindField onFind={onFind} /> : null}
      <IconButton
        label={theme === "dark" ? t("topbar.themeToLight") : t("topbar.themeToDark")}
        tip={theme === "dark" ? t("topbar.themeToLight") : t("topbar.themeToDark")}
        icon={theme === "dark" ? <Sun className="size-4" /> : <Moon className="size-4" />}
        onClick={toggle}
      />
      {onPreferences ? (
        <IconButton label={t("prefs.open")} tip={t("prefs.open")} icon={<SlidersHorizontal className="size-4" />} onClick={onPreferences} />
      ) : null}
    </>
  );
}

/** The single search of the top bar (B2, FND-01): looks like a field and opens the palette
 *  (Ctrl+K), where specs, commands and the content are found. The full-screen search stays on
 *  Ctrl+Shift+F and in the palette. Narrow is the header's own width (it is the container), not
 *  the window's: at 150% zoom a 960 px window is 640 px CSS. It takes 18% of the header from
 *  1100 px (its content box, the window minus 28 px) and 14% below, never under 140 px, so the
 *  spec name keeps its room at 960 px and 100% (T23); below L2 (800 px) it is an icon, still
 *  named and with the app's tooltip. The shortcut shows from 1100 px too, where the field is wide
 *  enough for it and the placeholder; below, it is in the tooltip. */
function FindField({ onFind }: { onFind: () => void }) {
  return (
    <button
      type="button"
      data-find-field=""
      aria-label={t("topbar.find")}
      aria-haspopup="dialog"
      aria-keyshortcuts={ariaKeys("palette")}
      onClick={onFind}
      {...tooltipProps(t("topbar.findTip", { keys: keysText("palette") }))}
      className="inline-flex h-7 w-[clamp(140px,18cqw,280px)] flex-none @max-[1100px]:w-[clamp(140px,14cqw,280px)] items-center gap-2 rounded-[var(--radius-md)] border border-line bg-panel px-2 text-[12.5px] text-faint hover:border-line-strong hover:text-muted @max-[800px]:w-7 @max-[800px]:justify-center @max-[800px]:border-transparent @max-[800px]:bg-transparent @max-[800px]:px-0 @max-[800px]:text-muted @max-[800px]:hover:bg-raise @max-[800px]:hover:text-text"
    >
      <Search aria-hidden="true" className="size-4 flex-none" />
      <span data-find-text="" className="min-w-0 flex-1 truncate text-left @max-[800px]:hidden">
        {t("topbar.findPlaceholder")}
      </span>
      <kbd data-find-keys="" className="hidden flex-none rounded-[var(--radius-sm)] border border-line px-1 font-code text-[11px] leading-4 font-medium @[1100px]:inline @max-[800px]:hidden">
        {shortcut("palette").combos[0]?.map(keyText).join(" ")}
      </kbd>
    </button>
  );
}
