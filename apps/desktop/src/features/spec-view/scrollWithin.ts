/** Scrolls `container`, and only it, so `target` sits at its top (less the target's
 *  `scroll-margin-top`, as `scrollIntoView` does), in its middle, or, with "nearest", just inside
 *  the edge it was past (not at all when it is already in view).
 *
 *  `scrollIntoView` scrolls every ancestor that can scroll, the document included, even with
 *  `overflow: hidden` on html and body: a click in the outline moved the whole window and left
 *  a blank band under it (RL-08, E2E of the packaged v0.3). */
export function scrollWithin(container: HTMLElement, target: HTMLElement, block: "start" | "center" | "nearest" = "start"): void {
  const box = container.getBoundingClientRect();
  const rect = target.getBoundingClientRect();
  const offset = rect.top - (box.top + container.clientTop);
  if (block === "nearest") {
    const below = offset + rect.height - container.clientHeight;
    if (offset < 0) container.scrollTop = Math.max(0, container.scrollTop + offset);
    else if (below > 0) container.scrollTop += Math.min(offset, below);
    return;
  }
  const margin = block === "start" ? Number.parseFloat(getComputedStyle(target).scrollMarginTop) || 0 : (container.clientHeight - rect.height) / 2;
  container.scrollTop = Math.max(0, container.scrollTop + offset - margin);
}

/** Puts the document back at the top whenever something scrolls it (a focus, a future
 *  `scrollIntoView`): the window never scrolls as a whole, only its columns do (RL-08).
 *  Returns the function that removes the guard. */
export function pinDocument(): () => void {
  const onScroll = (e: Event) => {
    const t = e.target;
    if (t !== document && t !== document.documentElement && t !== document.body) return;
    if (document.documentElement.scrollTop !== 0) document.documentElement.scrollTop = 0;
    if (document.body.scrollTop !== 0) document.body.scrollTop = 0;
  };
  window.addEventListener("scroll", onScroll, { capture: true, passive: true });
  return () => window.removeEventListener("scroll", onScroll, { capture: true });
}
