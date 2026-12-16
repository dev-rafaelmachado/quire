/** Room kept free between the popover and the window's edges, in CSS pixels. */
export const EDGE = 8;

/** How far right of its own place the popover moves to stay in the window. Its place is
 *  right-aligned with the chip that opens it, so it goes under the window's left edge when the
 *  chip ends before the popover's width. Everything is in CSS pixels, already zoomed (ZOM-06). */
export function popoverShift(chipRight: number, width: number, windowWidth: number): number {
  const left = Math.max(EDGE, Math.min(chipRight, windowWidth - EDGE) - width);
  return left - (chipRight - width);
}
