import { useLayoutEffect, useRef, useState } from "react";
import { Chip, type Tone } from "./Chip";
import { tooltipProps } from "./Tooltip";

const GAP = 4;
const MORE = 30; // room kept for the "+N" chip

/** How many chips of these widths fit in `available`, keeping room for "+N" when some are left
 *  out (or, with `more`, always). At least one is hidden behind "+N" before none fits at all. */
export function chipsThatFit(widths: readonly number[], available: number, more = false): number {
  let used = 0;
  for (let i = 0; i < widths.length; i++) {
    const w = (widths[i] ?? 0) + (i > 0 ? GAP : 0);
    const reserve = more || i < widths.length - 1 ? MORE + GAP : 0;
    if (used + w + reserve > available) return i;
    used += w;
  }
  return widths.length;
}

interface ChipListProps {
  items: readonly string[];
  tone?: Tone;
  mono?: boolean;
  /** Read in full by screen readers and shown on hover (DEB-04). */
  label: string;
  /** Items longer than this never become a chip: a sentence counts only in "+N" (RL-01). */
  maxChars?: number;
}

/** Share of the row the chips may take: a quarter in a narrow row, 40% otherwise (RL-01). */
export function chipShare(row: number): number {
  return Math.floor(row * (row < 400 ? 0.25 : 0.4));
}

/** A row of chips that gives way in narrow containers: shows the chips that fit and a "+N"
 *  chip for the rest, never painting past its box (DEB-04). It is as wide as the chips it shows,
 *  at most a share of the row, so the title next to it keeps the room (RL-01). */
export function ChipList({ items, tone = "acc", mono = true, label, maxChars }: ChipListProps) {
  const box = useRef<HTMLSpanElement>(null);
  const ruler = useRef<HTMLSpanElement>(null);
  const short = maxChars === undefined ? items : items.filter((r) => maxChars >= r.length);
  const long = items.length - short.length;
  const [fit, setFit] = useState(short.length);

  useLayoutEffect(() => {
    const row = box.current?.parentElement;
    const measure = () => {
      const kids = ruler.current ? [...ruler.current.children].map((c) => (c as HTMLElement).offsetWidth) : [];
      const width = row?.clientWidth ?? 0;
      // Measured against the row, not the box: the box only holds what is shown, so no room is
      // reserved for chips that end up hidden. No layout (tests): every chip is shown.
      setFit(width > 0 ? chipsThatFit(kids, chipShare(width), long > 0) : short.length);
    };
    measure();
    if (!row || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(measure);
    ro.observe(row);
    return () => ro.disconnect();
    // `short` follows `items` and `maxChars`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [items, maxChars]);

  if (items.length === 0) return null;
  const hidden = short.length - Math.min(fit, short.length) + long;
  return (
    <span ref={box} {...tooltipProps(label)} className="relative flex max-w-[40%] min-w-0 flex-none gap-1 overflow-hidden">
      <span className="sr-only">{label}</span>
      <span ref={ruler} aria-hidden="true" className="invisible absolute top-0 left-0 flex gap-1 whitespace-nowrap">
        {short.map((r) => (
          <Chip key={r} tone={tone} mono={mono}>
            {r}
          </Chip>
        ))}
      </span>
      <span aria-hidden="true" className="flex gap-1">
        {short.slice(0, fit).map((r) => (
          <Chip key={r} tone={tone} mono={mono}>
            {r}
          </Chip>
        ))}
        {hidden > 0 ? (
          <Chip tone="neutral" mono>
            +{hidden}
          </Chip>
        ) : null}
      </span>
    </span>
  );
}
