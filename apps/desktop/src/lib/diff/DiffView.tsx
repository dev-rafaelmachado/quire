// The diff view as a component: `after` with the lines that differ from `before` marked.
import { useEffect, useRef } from "react";

/** With `reveal`, the view opens on the first change instead of the top of the file. */
export function DiffView({ after, before, label, reveal = false }: { after: string; before: string; label: string; reveal?: boolean }) {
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
  return <div ref={host} className="overflow-hidden rounded-[var(--radius-md)] border border-line" />;
}
