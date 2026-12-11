import { Minus, Plus } from "lucide-react";
import { nextZoom, stepZoom, useZoom, ZOOM_SHORTCUTS, type ZoomStep } from "../../app/zoom";
import { t } from "../../lib/i18n";
import { Button, IconButton, tooltipProps } from "../../ui";

/** "−  120%  +  Redefinir" (ZOM-04). Applies at once, like the shortcuts: the zoom lives in the
 *  local state, not in config.toml, so "Salvar" plays no part. A button with nothing to do (at a
 *  limit, or at 100% for "Redefinir") is `aria-disabled`, not `disabled`, so the focus stays on it
 *  when a press reaches the limit. */
export function ZoomControl({ describedBy }: { describedBy?: string }) {
  const percent = useZoom((s) => s.percent);
  const idle = (step: ZoomStep) => nextZoom(percent, step) === null;
  const step = (s: ZoomStep) => () => void stepZoom(s);
  const icon = (s: "in" | "out", label: string) => {
    const Icon = s === "in" ? Plus : Minus;
    return (
      <IconButton
        label={label}
        tip={t("layout.withShortcut", { label, keys: ZOOM_SHORTCUTS[s].keys })}
        aria-keyshortcuts={ZOOM_SHORTCUTS[s].aria}
        aria-disabled={idle(s) || undefined}
        icon={<Icon aria-hidden="true" className="size-3.5" />}
        onClick={step(s)}
        className="size-6 aria-disabled:cursor-not-allowed aria-disabled:opacity-50 aria-disabled:hover:bg-transparent"
      />
    );
  };
  const resetTip = t("layout.withShortcut", { label: t("prefs.zoomResetLabel"), keys: ZOOM_SHORTCUTS.reset.keys });
  return (
    <div role="group" aria-label={t("prefs.zoom")} aria-describedby={describedBy} className="flex flex-none items-center gap-2">
      <div className="flex items-center gap-0.5 rounded-[7px] border border-line-strong bg-panel p-0.5">
        {icon("out", t("prefs.zoomOut"))}
        <span className="w-12 text-center text-xs font-medium tabular-nums">{t("prefs.zoomValue", { percent })}</span>
        {icon("in", t("prefs.zoomIn"))}
      </div>
      <Button
        variant="ghost"
        aria-label={t("prefs.zoomResetLabel")}
        aria-keyshortcuts={ZOOM_SHORTCUTS.reset.aria}
        aria-disabled={idle("reset") || undefined}
        onClick={step("reset")}
        className="aria-disabled:cursor-not-allowed aria-disabled:opacity-60"
        {...tooltipProps(resetTip)}
      >
        {t("prefs.zoomReset")}
      </Button>
    </div>
  );
}
