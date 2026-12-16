// The diff view as a component: `after` with the lines that differ from `before` marked.
import { useEffect, useRef } from "react";
import type { DiffPoint } from "./codemirror";

interface DiffViewProps {
  after: string;
  before: string;
  label: string;
  /** Opens on the first change instead of the top of the file. */
  reveal?: boolean;
  /** Goes to this place, now and whenever another object arrives, even an equal one. The focus
   *  stays where it is. */
  point?: DiffPoint | null;
}

export function DiffView({ after, before, label, reveal = false, point = null }: DiffViewProps) {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    let destroy: (() => void) | null = null;
    let cancelled = false;
    void import("./codemirror").then(({ createDiff }) => {
      if (!cancelled) destroy = createDiff(el, after, before, label, reveal);
    });
    return () => {
      cancelled = true;
      destroy?.();
    };
  }, [after, before, label, reveal]);
  // After the effect above, so the view it draws is there when this one runs.
  useEffect(() => {
    const el = host.current;
    if (!el || !point) return;
    let cancelled = false;
    void import("./codemirror").then(({ goToPoint }) => {
      if (!cancelled) goToPoint(el, point);
    });
    return () => {
      cancelled = true;
    };
  }, [after, before, label, reveal, point]);
  return <div ref={host} className="overflow-hidden rounded-[var(--radius-md)] border border-line" />;
}
