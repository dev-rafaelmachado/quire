import { devParam } from "../../lib/devParams";
import { GitBranch, Layers } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type RefObject } from "react";
import { t } from "../../lib/i18n";
import type { InstanceSummary, SpecDetail } from "../../lib/ipc";
import { Button, Chip, cx, tooltipProps } from "../../ui";
import { ago, displayed, shortInstancePath, versionsText, worktreeName } from "./labels";
import { popoverShift } from "./popoverPlacement";
import { scrollWithin } from "./scrollWithin";
import { guard } from "../unsaved/store";
import { useSpecView } from "./store";
import { useCompare } from "../history/compare";

type State = "open" | "diverges" | "identical";

function stateOf(instance: InstanceSummary, shown: InstanceSummary): State {
  if (instance.id === shown.id) return "open";
  return instance.contentHash === shown.contentHash ? "identical" : "diverges";
}

function InstanceOption({ instance, shown, checked, onCheck }: { instance: InstanceSummary; shown: InstanceSummary; checked: boolean; onCheck: () => void }) {
  const state = stateOf(instance, shown);
  const branch = instance.branch ?? t("specView.detached");
  return (
    <label className={cx("flex cursor-pointer gap-3 rounded-[var(--radius-md)] px-3 py-2.5", checked ? "bg-acc-bg/60" : "hover:bg-raise")}>
      <input type="radio" name="quire-instance" checked={checked} onChange={onCheck} onFocus={(e) => showOption(e.currentTarget)} className="mt-1 accent-[var(--acc)]" />
      <span className="flex min-w-0 flex-1 flex-col gap-1">
        <span className="flex items-center gap-2">
          <span className="min-w-0 font-code text-[13px] font-semibold [overflow-wrap:anywhere]">{branch}</span>
          <Chip>{instance.kind === "worktree" ? t("instances.worktree") : t("instances.checkout")}</Chip>
          <span className="flex-1" />
          {state === "open" ? <span className="text-xs font-medium text-acc">{t("instances.stateOpen")}</span> : null}
          {state === "diverges" ? <Chip tone="warn">{t("instances.stateDiverges")}</Chip> : null}
          {state === "identical" ? <Chip>{t("instances.stateIdentical")}</Chip> : null}
        </span>
        <span className="truncate font-code text-xs text-faint" {...tooltipProps(instance.path)}>
          {shortInstancePath(instance.repoRoot)}
        </span>
        <span className="text-xs text-muted">{t("instances.modified", { ago: ago(instance.mtimeMs, Date.now(), t) })}</span>
      </span>
    </label>
  );
}

/** Keeps the popover inside the window, whatever its width and zoom. Measured, not a breakpoint:
 *  where the chip ends depends on the names and the icons of the header, so a change of size in
 *  the header measures again too. The option with the focus stays in view when the list gets
 *  shorter. */
function useInWindow(popover: RefObject<HTMLDivElement | null>): CSSProperties | undefined {
  const [shift, setShift] = useState(0);
  useLayoutEffect(() => {
    const chip = popover.current?.parentElement;
    if (!chip) return;
    const place = () => {
      const el = popover.current;
      if (!el) return;
      setShift(popoverShift(chip.getBoundingClientRect().right, el.offsetWidth, window.innerWidth));
      const focused = document.activeElement;
      if (focused && el.contains(focused)) showOption(focused);
    };
    place();
    window.addEventListener("resize", place);
    const watch = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(place);
    for (const el of chip.parentElement?.children ?? []) watch?.observe(el);
    return () => {
      window.removeEventListener("resize", place);
      watch?.disconnect();
    };
  }, [popover]);
  return shift === 0 ? undefined : { right: -shift };
}

/** Scrolls the list so the whole option of `radio` shows, not only the radio. */
function showOption(radio: Element): void {
  const option = radio.closest("label");
  const list = option?.parentElement;
  if (option && list) scrollWithin(list, option, "nearest");
}

function Popover({ detail, onClose }: { detail: SpecDetail; onClose: () => void }) {
  const switchInstance = useSpecView((s) => s.switchInstance);
  const shown = displayed(detail);
  const [picked, setPicked] = useState(shown?.id ?? 0);
  const ref = useRef<HTMLDivElement>(null);
  const place = useInWindow(ref);
  useEffect(() => {
    ref.current?.querySelector<HTMLInputElement>("input:checked")?.focus();
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    const onDown = (e: MouseEvent) => {
      const el = ref.current;
      if (el && e.target instanceof Node && !el.contains(e.target) && !(e.target as Element).closest?.("[data-instance-trigger]")) onClose();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousedown", onDown);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mousedown", onDown);
    };
  }, [onClose]);
  if (!shown) return null;
  const n = detail.spec.instances.length;
  const badge = detail.spec.versionsBadge;
  const title =
    badge !== null
      ? t("instances.title", { versions: versionsText(badge, n), folder: detail.spec.folder })
      : t("instances.titleSame", { n, folder: detail.spec.folder });
  return (
    <div
      ref={ref}
      role="dialog"
      aria-label={title}
      style={place}
      // It starts 51 px down the window; 8 px stay free under it and at its sides. Without the
      // height for every copy, only the list scrolls: the title and the buttons stay in view.
      className="absolute top-[42px] right-0 z-20 flex max-h-[calc(100vh-59px)] w-[424px] max-w-[calc(100vw-16px)] flex-col gap-1 rounded-[var(--radius-xl)] border border-line bg-panel p-2 shadow-2xl"
    >
      <div className="flex-none px-3 pt-2 pb-1.5">
        <p className="m-0 text-[13px] font-semibold [overflow-wrap:anywhere]">{title}</p>
        <p className="m-0 text-xs text-muted">{t("instances.hint")}</p>
      </div>
      <div role="radiogroup" aria-label={t("instances.list")} className="flex min-h-0 flex-col gap-0.5 overflow-y-auto">
        {detail.spec.instances.map((i) => (
          <InstanceOption key={i.id} instance={i} shown={shown} checked={picked === i.id} onCheck={() => setPicked(i.id)} />
        ))}
      </div>
      <div className="mt-1 flex flex-none justify-end gap-2 border-t border-line px-2 pt-2.5 pb-1">
        <Button variant="ghost" onClick={onClose}>
          {t("instances.close")}
        </Button>
        <Button
          disabled={picked === shown.id}
          onClick={() => {
            const other = detail.spec.instances.find((i) => i.id === picked);
            onClose();
            // HIS-07: from the disk, without git; the open copy is the "before" side.
            if (other) void useCompare.getState().show(detail.spec.id, shown, other);
          }}
        >
          {t("compare.withOpen")}
        </Button>
        <Button
          disabled={picked === shown.id}
          onClick={() => {
            onClose();
            guard(() => switchInstance(picked));
          }}
        >
          {t("instances.openThis")}
        </Button>
      </div>
    </div>
  );
}

/** The badge gives its room up before anything else in the header: the factor is so far from the
 *  breadcrumb's 1 that the breadcrumb loses less than the engine's smallest unit. */
const YIELDS = "shrink-[999999]";

/** A name that can be cut down to `floor` characters, never below. A cut text alone still counts
 *  its whole width as the smallest size of the boxes around it; the grid track counts `floor`
 *  instead, so the badge stops shrinking exactly where its names do. */
function CutName({ name, floor, className, textClassName }: { name: string; floor: number; className: string; textClassName: string }) {
  return (
    <span style={{ "--floor": `${Math.min(floor, name.length)}ch` } as CSSProperties} className={cx("grid-cols-[minmax(var(--floor),max-content)] font-code text-xs", className)}>
      <span className={cx("min-w-0 truncate", textClassName)}>{name}</span>
    </span>
  );
}

/** Branch and worktree of the instance on screen (DUP-06) and, when the spec has more than one
 *  copy, the switcher with the "N versões" badge (DUP-03, DUP-05). */
export function InstanceBadge() {
  const detail = useSpecView((s) => s.detail);
  // `?picker` opens the switcher on first render (screenshots and demos).
  const [open, setOpen] = useState(() => devParam("picker") !== null);
  const instance = detail ? displayed(detail) : undefined;
  if (!detail || !instance) return null;
  const branch = instance.branch ?? t("specView.detached");
  const badge = detail.spec.versionsBadge;
  const copies = detail.spec.instances.length;
  const many = copies > 1;
  const content = (
    <>
      {/* One line whatever the branch length: long names are cut (the full name and the path are in
          the tooltip and in the description). The header is the container (its content box, the
          window minus 28 px), and the branch takes at most 34ch from 1200 px, 20ch from 1100 px,
          12ch below and 10ch below L2 (RL-06, T23). When the breadcrumb needs the room (LZO-07)
          the worktree name is cut first, then the branch, down to 6 and 8 characters. */}
      <GitBranch aria-hidden="true" className="size-3.5 flex-none text-muted" />
      <CutName
        name={branch}
        floor={8}
        className={detail.spec.versionsBadge ? "hidden @[1040px]:grid" : "grid"}
        textClassName="max-w-[20ch] @max-[1100px]:max-w-[12ch] @max-[800px]:max-w-[10ch] @[1200px]:max-w-[34ch]"
      />
      <CutName name={worktreeName(instance)} floor={6} className="hidden shrink-[999999] text-faint @[1200px]:grid" textClassName="max-w-[18ch]" />
      {detail.spec.versionsBadge ? (
        <Chip tone="acc" icon={<Layers aria-hidden="true" className="size-3" />}>
          {t("sidebar.versions", { n: detail.spec.versionsBadge })}
        </Chip>
      ) : null}
    </>
  );
  const box = "flex h-[30px] items-center gap-2 rounded-[var(--radius-md)] border bg-panel px-2.5 whitespace-nowrap";
  if (!many) {
    return (
      <div
        role="group"
        aria-label={t("specView.instance")}
        aria-description={t("specView.instanceTitle", { branch, path: instance.path })}
        {...tooltipProps(t("specView.instanceTitle", { branch, path: instance.path }))}
        className={cx(box, YIELDS, "border-line")}
      >
        {content}
      </div>
    );
  }
  return (
    <div className={cx("relative", YIELDS)}>
      <button
        type="button"
        data-instance-trigger
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={badge !== null ? t("instances.openVersions", { versions: versionsText(badge, copies) }) : t("instances.open", { n: copies })}
        aria-description={t("specView.instanceTitle", { branch, path: instance.path })}
        // The app's tooltip, like the rest of the header: the native one outlived the click
        // that opens the popover (T29).
        {...tooltipProps(t("specView.instanceTitle", { branch, path: instance.path }))}
        onClick={() => setOpen((v) => !v)}
        className={cx(box, open ? "border-acc" : "border-line hover:bg-raise")}
      >
        {content}
      </button>
      {open ? <Popover detail={detail} onClose={() => setOpen(false)} /> : null}
    </div>
  );
}
