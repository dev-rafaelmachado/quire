import { ChevronDown, ChevronRight, ClipboardCopy } from "lucide-react";
import { useId, useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { SHORT_HEIGHT, useWindowHeight } from "../../app/viewport";
import { t } from "../../lib/i18n";
import type { SpecDetail } from "../../lib/ipc";
import { IconButton, tooltipProps } from "../../ui";
import { useCopyContext } from "../copy-context/store";
import { SeenMenu } from "../seen/SeenMenu";
import { displayed } from "../spec-view/labels";
import { hasMeta, MetaStrip } from "../spec-view/MetaStrip";
import { MoreMenu } from "./MoreMenu";
import { StatusStrip } from "./StatusStrip";
import { useSpecStatus } from "./store";

/** When the strip has no layout to measure (hidden under "Estado e ações", or in a test), it is
 *  about as wide as the window: below this width the actions go into "···". */
export const ACTIONS_FOLD_FALLBACK = 720;

const px = (value: string) => Number.parseFloat(value) || 0;

/** Width of `elements` laid out in one row of `container`, with its column gap. */
function rowWidth(container: Element, elements: Element[]): number {
  if (elements.length === 0) return 0;
  const gap = px(getComputedStyle(container).columnGap);
  return elements.reduce((sum, el) => sum + el.getBoundingClientRect().width, 0) + gap * (elements.length - 1);
}

/** Width of an item of the strip without the next task's title, the part that gives way first.
 *  The gate and the problems count whole, with any text cut by an ellipsis: they give way only
 *  after "Visto" and "Metadados" go into "···" (T23). */
function floorWidth(item: Element): number {
  const title = item.querySelector("[data-next-title]");
  if (title) return item.getBoundingClientRect().width - title.getBoundingClientRect().width;
  let cut = 0;
  for (const text of item.querySelectorAll(".truncate")) cut += Math.max(0, text.scrollWidth - text.clientWidth);
  return item.getBoundingClientRect().width + cut;
}

/** Whether "Visto" and "Metadados" go into "···": only when, next to the items of the strip,
 *  they would not fit on its line (at 640 px they used to wrap to a line of their own, T16
 *  review). The decision compares the items with the natural width of the actions, measured
 *  while they are inline, so it never depends on its own result and never flips back and forth.
 *  The items count without the next task's title: the title gives way before the actions fold
 *  (T16 review, round 2), so a longer or shorter title never moves them in or out of "···".
 *  The gate and the problems count with their whole text: they are cut only once the actions
 *  are in "···", which the strip's CSS keeps on the line down to about 400 px (T23).
 *  The items keep their height either way (BAR-03). */
function useFoldedActions(enabled: boolean) {
  const ref = useRef<HTMLDivElement>(null);
  const [folded, setFolded] = useState(false);
  const current = useRef(false);
  const natural = useRef(0);
  useLayoutEffect(() => {
    const actions = ref.current;
    const strip = actions?.closest<HTMLElement>("[data-status-strip]");
    if (!enabled || !actions || !strip) return;
    const decide = (): boolean => {
      if (strip.clientWidth === 0) return window.innerWidth < ACTIONS_FOLD_FALLBACK;
      const row = actions.parentElement ?? actions;
      if (!current.current) natural.current = Math.max(natural.current, rowWidth(row, [...actions.children]));
      const box = getComputedStyle(strip);
      const room = strip.clientWidth - px(box.paddingLeft) - px(box.paddingRight);
      const items = [...strip.children].filter((el) => el.hasAttribute("data-status-item"));
      const gap = px(box.columnGap);
      const used = items.reduce((sum, el) => sum + floorWidth(el) + gap, 0) + natural.current;
      return used > room + 0.5;
    };
    const apply = (sync: boolean) => {
      const next = decide();
      if (next === current.current) return;
      current.current = next;
      const focused = document.activeElement;
      const hadFocus = focused !== null && actions.contains(focused);
      if (sync) flushSync(() => setFolded(next));
      else setFolded(next);
      // "Visto" or "Metadados" had the focus and moved into "···" (or back): it stays on "···".
      if (hadFocus && focused && !focused.isConnected) actions.querySelector<HTMLElement>("[data-more-menu]")?.focus({ preventScroll: true });
    };
    apply(false);
    const later = () => apply(true);
    const resize = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(later);
    resize?.observe(strip);
    // An item that loads or changes its text changes the room left on the line.
    const mutation = new MutationObserver(later);
    mutation.observe(strip, { childList: true, subtree: true, characterData: true });
    window.addEventListener("resize", later);
    return () => {
      resize?.disconnect();
      mutation.disconnect();
      window.removeEventListener("resize", later);
    };
  }, [enabled]);
  return { ref, folded };
}

/** The top of the open spec: the status strip with the actions at its right end ("Visto",
 *  "Metadados" and "···"), then the header metadata on a line that can be closed (BAR-01,
 *  BAR-05). The same on every reading tab of the spec. In a narrow strip "Visto" and
 *  "Metadados" go into "···"; in a short window the metadata line starts closed. */
export function SpecHeader({ detail }: { detail: SpecDetail }) {
  const instanceId = displayed(detail)?.id;
  const choice = useSpecStatus((s) => s.metaChoice);
  // In a short window the metadata line starts closed; the reader's choice in the session wins.
  const short = useWindowHeight() < SHORT_HEIGHT;
  const metaOpen = choice ?? !short;
  const setMetaOpen = useSpecStatus((s) => s.setMetaOpen);
  const metaId = useId();
  const meta = hasMeta(detail);
  const { ref, folded } = useFoldedActions(instanceId !== undefined);
  if (instanceId === undefined) return meta ? <MetaStrip detail={detail} /> : null;
  const toggle = metaOpen ? t("statusStrip.metaHide") : t("statusStrip.metaShow");
  return (
    <>
      <StatusStrip instanceId={instanceId} tabs={detail.tabs}>
        {/* `contents`: the actions stay items of the strip's own row; this box is only measured. */}
        <div ref={ref} data-strip-actions={folded ? "folded" : "inline"} className="contents">
          {/* "Marcar como não visto" and "Marcar tudo como visto" (SEEN-07). */}
          {folded ? null : <SeenMenu key="seen" detail={detail} />}
          {meta && !folded ? (
            <button
              key="meta"
              type="button"
              aria-expanded={metaOpen}
              aria-controls={metaOpen ? metaId : undefined}
              aria-label={toggle}
              {...tooltipProps(toggle)}
              onClick={() => setMetaOpen(!metaOpen)}
              className="inline-flex min-w-0 max-w-full items-center gap-1 text-[12px] text-muted underline hover:text-acc"
            >
              {metaOpen ? <ChevronDown aria-hidden="true" className="size-3.5 flex-none" /> : <ChevronRight aria-hidden="true" className="size-3.5 flex-none" />}
              <span className="truncate">{t("statusStrip.meta")}</span>
            </button>
          ) : null}
          {/* The preview of the spec's context (SKI-44): icon only, so it never folds the strip. */}
          <IconButton
            key="copy"
            data-copy-context="spec"
            label={t("copyContext.openSpec")}
            icon={<ClipboardCopy aria-hidden="true" className="size-4" />}
            onClick={() => useCopyContext.getState().show({ instanceId, target: { kind: "spec" }, name: detail.spec.issueKey ?? detail.spec.folder })}
          />
          <MoreMenu key="more" detail={detail} seen={folded} meta={folded && meta ? { open: metaOpen, toggle: () => setMetaOpen(!metaOpen) } : undefined} />
        </div>
      </StatusStrip>
      {meta && metaOpen ? <MetaStrip detail={detail} id={metaId} /> : null}
    </>
  );
}
