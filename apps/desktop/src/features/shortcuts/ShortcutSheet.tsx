// The shortcut sheet (B4c, KTS-03): every entry of the catalog, by area, in the language in use.
// A modal dialog: the focus starts on its scrollable body, Tab stays inside, Esc (or the close
// button, or a click outside) closes it and gives the focus back to what had it.
import { ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Keyboard, type LucideIcon, X } from "lucide-react";
import { Fragment, type KeyboardEvent as ReactKeyboardEvent, useEffect, useId, useLayoutEffect, useRef } from "react";
import { t } from "../../lib/i18n";
import { hideTooltip, IconButton } from "../../ui";
import { byArea, type Combo, comboText, keysText, keyText, type ShortcutEntry, type ShortcutId } from "./catalog";
import { closeSheet, useSheet } from "./store";

const TABBABLE = 'button:not([disabled]), a[href], input:not([disabled]), [tabindex]:not([tabindex="-1"])';

// The embedded fonts are latin subsets: they have ↑ and ↓ but not ← and →, which came from a
// system font, smaller and lower. The sheet draws the four arrows as icons of the same size;
// the character stays in the text (hidden), so it is still what a screen reader reads. The icon
// is 1em (its arrow about as tall as the font's ↑), centered where ↑ was, and takes the width of
// one character of the code font (0.6em), so the keys keep their size.
const ARROWS: Readonly<Record<string, LucideIcon>> = { ArrowUp, ArrowDown, ArrowLeft, ArrowRight };

function Token({ token }: { token: string }) {
  const Icon = ARROWS[token];
  if (!Icon) return <>{keyText(token)}</>;
  return (
    <>
      <span className="sr-only">{keyText(token)}</span>
      <Icon aria-hidden="true" data-key-icon={token} className="-mx-[0.2em] inline-block size-[1em] align-[-0.15em]" strokeWidth={2.25} />
    </>
  );
}

function Combination({ combo }: { combo: Combo }) {
  return combo.map((token, i) => (
    <Fragment key={token}>
      {i > 0 ? "+" : null}
      <Token token={token} />
    </Fragment>
  ));
}

function Keys({ entry }: { entry: ShortcutEntry }) {
  // A run (`Ctrl+1…5`) is text; the others are drawn key by key, for the arrows.
  const combos: { text: string; combo?: Combo }[] = entry.range ? [{ text: keysText(entry.id as ShortcutId) }] : entry.combos.map((combo) => ({ text: comboText(combo), combo }));
  return (
    <>
      {combos.map(({ text, combo }, i) => (
        <Fragment key={text}>
          {i > 0 ? <span className="text-[12px] text-faint">{t("shortcuts.sheet.or")}</span> : null}
          <kbd className="rounded-[var(--radius-sm)] border border-line bg-raise px-1.5 font-code text-[11.5px] leading-5 font-medium whitespace-nowrap">
            {combo ? <Combination combo={combo} /> : text}
          </kbd>
        </Fragment>
      ))}
    </>
  );
}

export function ShortcutSheet() {
  const open = useSheet((s) => s.open);
  const dialog = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const id = useId();

  // A tooltip shown when the sheet opens would sit over it.
  useLayoutEffect(() => {
    if (open) hideTooltip();
  }, [open]);
  useEffect(() => {
    if (open) body.current?.focus({ preventScroll: true });
  }, [open]);

  if (!open) return null;

  const onKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      closeSheet();
      return;
    }
    if (e.key !== "Tab" || !dialog.current) return;
    const stops = [...dialog.current.querySelectorAll<HTMLElement>(TABBABLE)];
    const first = stops[0];
    const last = stops.at(-1);
    if (!first || !last) return;
    const at = stops.indexOf(document.activeElement as HTMLElement);
    if (e.shiftKey && at <= 0) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && (at === -1 || at === stops.length - 1)) {
      e.preventDefault();
      first.focus();
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-start justify-center bg-black/30 px-4 pt-[8vh]" onMouseDown={(e) => e.target === e.currentTarget && closeSheet()}>
      <div
        ref={dialog}
        role="dialog"
        aria-modal="true"
        aria-labelledby={`${id}-title`}
        aria-describedby={`${id}-intro`}
        data-shortcut-sheet=""
        onKeyDown={onKeyDown}
        className="flex max-h-[84vh] w-full max-w-[760px] flex-col overflow-hidden rounded-[var(--radius-lg)] border border-line bg-panel shadow-2xl"
      >
        <div className="flex flex-none items-center gap-2 border-b border-line py-2 pr-2 pl-5">
          <Keyboard aria-hidden="true" className="size-4 flex-none text-muted" />
          <h2 id={`${id}-title`} className="m-0 flex-1 text-[15px] font-semibold">
            {t("shortcuts.sheet.title")}
          </h2>
          <IconButton label={t("shortcuts.sheet.close")} tip={t("layout.withShortcut", { label: t("shortcuts.sheet.close"), keys: keysText("close") })} icon={<X className="size-4" />} onClick={closeSheet} />
        </div>
        {/* The body takes the focus first, so the arrows and Page Down scroll a long sheet. */}
        <div ref={body} tabIndex={0} aria-labelledby={`${id}-title`} role="group" data-sheet-body="" className="min-h-0 flex-1 overflow-y-auto px-5 pt-3 pb-5">
          <p id={`${id}-intro`} className="m-0 mb-4 text-[12.5px] text-muted">
            {t("shortcuts.sheet.intro")}
          </p>
          <div className="grid gap-x-8 gap-y-5 [grid-template-columns:repeat(auto-fit,minmax(300px,1fr))]">
            {byArea().map(({ area, entries }) => (
              <section key={area} aria-labelledby={`${id}-${area}`} data-shortcut-area={area}>
                <h3 id={`${id}-${area}`} className="m-0 mb-2 text-[12px] font-semibold text-muted">
                  {t(`shortcuts.area.${area}`)}
                </h3>
                <dl className="m-0 flex flex-col gap-1.5">
                  {entries.map((entry) => (
                    <div key={entry.id} data-shortcut={entry.id} className="flex items-baseline justify-between gap-3">
                      <dt className="min-w-0 text-[13px]">{t(entry.action)}</dt>
                      <dd className="m-0 flex flex-none flex-wrap items-baseline justify-end gap-1">
                        <Keys entry={entry} />
                      </dd>
                    </div>
                  ))}
                </dl>
              </section>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
