import type { ButtonHTMLAttributes, ReactNode, Ref } from "react";
import { cx } from "./cx";
import { tooltipProps } from "./Tooltip";

/** A control that is off: the colour of the control edges, which keeps at least 3:1 on every
 *  surface in both themes (FIL-02, `tokens.test.ts`). Never an opacity: over the muted text it
 *  fell to 2:1. The `aria-` form is for a control that stays in the Tab order to say why. */
export const DISABLED = "disabled:text-line-strong aria-disabled:text-line-strong";

type Variant = "outline" | "ghost";

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant;
  icon?: ReactNode;
  ref?: Ref<HTMLButtonElement>;
}

/** Text button (wireframes: 30 px, bordered panel or ghost). */
export function Button({ variant = "outline", icon, className, children, type = "button", ...rest }: ButtonProps) {
  return (
    <button
      type={type}
      className={cx(
        "inline-flex h-[30px] items-center gap-2 rounded-[var(--radius-md)] px-2.5 text-[12.5px] font-medium",
        variant === "outline" ? "border border-line bg-panel text-text hover:bg-raise" : "text-muted hover:bg-raise",
        DISABLED,
        className,
      )}
      {...rest}
    >
      {icon}
      {children}
    </button>
  );
}

interface IconButtonProps extends Omit<ButtonHTMLAttributes<HTMLButtonElement>, "aria-label" | "children"> {
  /** Required: icon-only buttons are named for assistive technology. */
  label: string;
  icon: ReactNode;
  ref?: Ref<HTMLButtonElement>;
  /** Tooltip text when it should say more than `label` (a shortcut, say). Always the app's own
   *  tooltip (`Tooltip.tsx`), never the native `title`: in WebKitGTK that one outlived the click
   *  that opened something on top (T29). */
  tip?: string;
}

/** 28 px icon-only button; `label` becomes its `aria-label` and tooltip. */
export function IconButton({ label, icon, className, type = "button", tip, ...rest }: IconButtonProps) {
  return (
    <button
      type={type}
      aria-label={label}
      className={cx(
        "inline-flex size-7 flex-none items-center justify-center rounded-[var(--radius-md)] text-muted hover:bg-raise hover:text-text",
        DISABLED,
        "disabled:hover:bg-transparent",
        className,
      )}
      {...rest}
      {...tooltipProps(tip ?? label, rest)}
    >
      {icon}
    </button>
  );
}
