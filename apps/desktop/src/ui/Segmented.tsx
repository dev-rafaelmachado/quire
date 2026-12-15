import type { ReactNode } from "react";
import { DISABLED } from "./Button";
import { cx } from "./cx";
import { type SelectResult, useRovingFocus } from "./roving";

export interface SegmentOption<V extends string> {
  value: V;
  label: string;
  /** Drawn before the label; the label stays the text (GAT-03: icon and text). */
  icon?: ReactNode;
  /** Shown as disabled (with the group's reason nearby, EDT-08). */
  disabled?: boolean;
}

interface SegmentedProps<V extends string> {
  label: string;
  options: ReadonlyArray<SegmentOption<V>>;
  value: V;
  /** May answer `false` (or a promise of it) to refuse the change; focus then goes back (KBD-03). */
  onChange: (value: V) => SelectResult;
  /** Lets the options wrap onto more lines inside the frame instead of running past a narrow
   *  column (the queue's kind filter at 960 px). */
  wrap?: boolean;
}

/** Segmented control (wireframes: "Todas / Em andamento / Concluídas", "Ler / Dividir / Editar"):
 *  a radio group with one tab stop, arrows, Home and End (KBD-01). */
export function Segmented<V extends string>({ label, options, value, onChange, wrap = false }: SegmentedProps<V>) {
  const roving = useRovingFocus<V>({
    items: options.map((o) => o.value),
    selected: value,
    disabled: (v) => options.find((o) => o.value === v)?.disabled ?? false,
    onSelect: onChange,
  });
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className={cx("flex gap-0.5 rounded-[7px] border border-line-strong bg-panel p-0.5", wrap ? "max-w-full min-w-0 flex-wrap" : "flex-none")}
    >
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="radio"
          aria-checked={o.value === value}
          disabled={o.disabled}
          {...roving.item(o.value)}
          onClick={() => void roving.select(o.value)}
          className={cx(
            "inline-flex h-6 items-center gap-1 rounded-[5px] px-2.5 text-xs font-medium whitespace-nowrap disabled:cursor-not-allowed",
            DISABLED,
            o.value === value ? "bg-raise text-text" : "text-muted hover:text-text",
          )}
        >
          {o.icon}
          {o.label}
        </button>
      ))}
    </div>
  );
}
