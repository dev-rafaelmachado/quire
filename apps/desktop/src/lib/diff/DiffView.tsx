// The diff view as a component: `after` with the lines that differ from `before` marked.
import { useEffect, useRef } from "react";

export function DiffView({ after, before, label }: { after: string; before: string; label: string }) {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    let destroy: (() => void) | null = null;
    let cancelled = false;
    void import("./codemirror").then(({ createDiff }) => {
      if (!cancelled) destroy = createDiff(el, after, before, label);
    });
    return () => {
      cancelled = true;
      destroy?.();
    };
  }, [after, before, label]);
  return <div ref={host} className="overflow-hidden rounded-[var(--radius-md)] border border-line" />;
}
