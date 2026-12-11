import type { ReactNode } from "react";
import { cx } from "./cx";

export type Tone = "neutral" | "acc" | "ok" | "warn" | "err";

const TONES: Record<Tone, string> = {
  neutral: "bg-raise text-muted",
  acc: "bg-acc-bg text-acc",
  ok: "bg-ok-bg text-ok",
  warn: "bg-warn-bg text-warn",
  err: "bg-err-bg text-err",
};

interface ChipProps {
  tone?: Tone;
  mono?: boolean;
  icon?: ReactNode;
  children: ReactNode;
  className?: string;
  /** Free text that may be long (a requirement sentence, a test name): the chip wraps inside its
   *  column instead of being cut at the edge (RL-03). Ids and states stay on one line. */
  block?: boolean;
}

/** 20 px pill used for status, ids and the "N versões" badge. */
export function Chip({ tone = "neutral", mono = false, icon, children, className, block = false }: ChipProps) {
  return (
    <span
      className={cx(
        "inline-flex items-center gap-1 px-2 text-[11px] font-medium",
        block
          ? "min-h-5 max-w-full min-w-0 rounded-[var(--radius-md)] py-0.5 leading-snug whitespace-normal [overflow-wrap:anywhere]"
          : "h-5 flex-none rounded-[var(--radius-xl)] whitespace-nowrap",
        mono && "font-code",
        TONES[tone],
        className,
      )}
    >
      {icon}
      {children}
    </span>
  );
}
