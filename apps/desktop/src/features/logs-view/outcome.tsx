import { Check, HelpCircle, X } from "lucide-react";
import { t } from "../../lib/i18n";
import type { GateOutcome } from "../../lib/ipc";
import { Chip, cx } from "../../ui";

// The result of a gate comes from the core (C2, GAT-01). The interface has no rule of its own
// (GAT-04): it only names, colours and draws the outcome the core computed.

export function outcomeText(outcome: GateOutcome): string {
  return t(`logs.outcome.${outcome}`);
}

const TONE = { passed: "text-ok", failed: "text-warn", unknown: "text-muted" } as const;

export function outcomeTone(outcome: GateOutcome): string {
  return TONE[outcome];
}

/** A distinct shape per outcome, so it reads without colour (GAT-03). */
export function OutcomeIcon({ outcome, label, className }: { outcome: GateOutcome; label?: string; className?: string }) {
  const Icon = outcome === "passed" ? Check : outcome === "failed" ? X : HelpCircle;
  const a11y = label ? { role: "img", "aria-label": label } : { "aria-hidden": true as const };
  return <Icon {...a11y} className={cx("flex-none", TONE[outcome], className)} />;
}

/** Icon and text of an outcome; the raw `status`, when it differs, is the tooltip. */
export function OutcomeChip({ outcome, status }: { outcome: GateOutcome; status?: string | null }) {
  const text = outcomeText(outcome);
  const raw = status?.trim();
  return (
    <span title={raw && raw.toLowerCase() !== text.toLowerCase() ? `status: ${raw}` : undefined}>
      <Chip tone={outcome === "passed" ? "ok" : outcome === "failed" ? "warn" : "neutral"} icon={<OutcomeIcon outcome={outcome} className="size-3" />}>
        {text}
      </Chip>
    </span>
  );
}
