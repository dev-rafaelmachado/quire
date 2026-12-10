import { ArrowLeft, ArrowRight, Layers, Moon, Search, SlidersHorizontal, Sun } from "lucide-react";
import type { ReactNode } from "react";
import { t } from "../lib/i18n";
import { IconButton } from "../ui";
import { useTheme } from "./theme";

interface TopBarProps {
  /** Project and spec of the open view, if any. */
  crumbs?: { project: string; spec: string } | undefined;
  /** Instance badge (T20) and other actions. */
  actions?: ReactNode;
  onPreferences?: () => void;
  onSearch?: () => void;
  /** Back and forward (REF-07); a direction is disabled when there is nowhere to go. */
  navigation?: { canBack: boolean; canForward: boolean; onBack: () => void; onForward: () => void };
}

export function TopBar({ crumbs, actions, onPreferences, onSearch, navigation }: TopBarProps) {
  const theme = useTheme((s) => s.theme);
  const toggle = useTheme((s) => s.toggle);
  return (
    <>
      {/* 204 px: with the 28 px sidebar toggle before it, the brand ends where the sidebar does;
          below L2 the sidebar is a drawer and the brand takes only its own width. */}
      <div className="flex w-[204px] flex-none items-center gap-2 @max-[800px]:w-auto">
        <Layers aria-hidden="true" className="size-[18px] text-acc" />
        <span className="text-sm font-semibold tracking-tight">{t("app.name")}</span>
      </div>
      {navigation ? (
        <div className="flex flex-none items-center gap-0.5">
          <IconButton
            label={t("navigation.back")}
            icon={<ArrowLeft className="size-4" />}
            disabled={!navigation.canBack}
            className="disabled:opacity-40 disabled:hover:bg-transparent"
            onClick={navigation.onBack}
          />
          <IconButton
            label={t("navigation.forward")}
            icon={<ArrowRight className="size-4" />}
            disabled={!navigation.canForward}
            className="disabled:opacity-40 disabled:hover:bg-transparent"
            onClick={navigation.onForward}
          />
        </div>
      ) : null}
      {crumbs ? (
        // The breadcrumb takes the room left by the badge and the buttons, and gives it back first:
        // the project name shrinks before the spec name (RL-06).
        <nav aria-label={t("topbar.breadcrumb")} className="flex min-w-0 flex-1 items-center gap-2 whitespace-nowrap">
          <span className="min-w-0 shrink-[3] truncate text-muted" title={crumbs.project}>
            {crumbs.project}
          </span>
          <span aria-hidden="true" className="text-faint">
            /
          </span>
          <span className="min-w-0 truncate font-medium" title={crumbs.spec}>
            {crumbs.spec}
          </span>
        </nav>
      ) : (
        <div className="flex-1" />
      )}
      {actions}
      {onSearch ? <IconButton label={t("search.open")} icon={<Search className="size-4" />} onClick={onSearch} /> : null}
      <IconButton
        label={theme === "dark" ? t("topbar.themeToLight") : t("topbar.themeToDark")}
        icon={theme === "dark" ? <Sun className="size-4" /> : <Moon className="size-4" />}
        onClick={toggle}
      />
      {onPreferences ? (
        <IconButton label={t("prefs.open")} icon={<SlidersHorizontal className="size-4" />} onClick={onPreferences} />
      ) : null}
    </>
  );
}
