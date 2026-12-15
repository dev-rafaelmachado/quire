// A text that may hold a shortcut, with its arrows drawn as icons (AJU-04). The embedded fonts are
// latin subsets: they have ↑ and ↓ but not ← and →, which came from a system font, smaller, lower
// and stuck to the "+". The four arrows are icons of the same size; the character stays in the
// text (hidden), so it is still what a screen reader reads. The icon is 1em (its arrow about as
// tall as the font's ↑), centered where ↑ was; its own empty border keeps it apart from the "+".
import { ArrowDown, ArrowLeft, ArrowRight, ArrowUp, type LucideIcon } from "lucide-react";
import { Fragment } from "react";

const ARROWS: Readonly<Record<string, readonly [name: string, icon: LucideIcon]>> = {
  "↑": ["ArrowUp", ArrowUp],
  "↓": ["ArrowDown", ArrowDown],
  "←": ["ArrowLeft", ArrowLeft],
  "→": ["ArrowRight", ArrowRight],
};

export function KeyText({ text }: { text: string }) {
  return text.split(/([↑↓←→])/).map((part, i) => {
    const arrow = ARROWS[part];
    if (!arrow) return <Fragment key={i}>{part}</Fragment>;
    const [name, Icon] = arrow;
    return (
      <Fragment key={i}>
        <span className="sr-only">{part}</span>
        <Icon aria-hidden="true" data-key-icon={name} className="inline-block size-[1em] align-[-0.15em]" strokeWidth={2.25} />
      </Fragment>
    );
  });
}
