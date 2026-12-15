import { ChevronDown } from "lucide-react";
import { type Ref, type RefObject, useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { t } from "../../lib/i18n";
import { stripHeaderMapped } from "../../lib/markdown/header";
import { Markdown } from "../../lib/markdown/Markdown";
import { Outline } from "../../lib/markdown/Outline";
import { ancestry, buildDoc, type Doc, outline, type OutlineEntry, toHast } from "../../lib/markdown/pipeline";
import { holdsJump, pickActive } from "../spec-view/activeSection";
import { scrollWithin } from "../spec-view/scrollWithin";
import type { Jump } from "../spec-view/store";

function headings(el: HTMLElement): HTMLElement[] {
  return [...el.querySelectorAll<HTMLElement>(".md-heading[id]")];
}

/** The rendered side of Dividir: the same pipeline as Ler (EDT-03), with the sections of the file
 *  in a panel over it (LED-05): a column for them would leave each side too narrow. */
export function PreviewPane({ name, text, header, scrollRef }: { name: string; text: string; header: boolean; scrollRef?: Ref<HTMLElement> }) {
  // `data-line` keeps the file's line numbers even without the header block (EDT-04).
  const doc = useMemo(() => {
    if (!header) return buildDoc(toHast(text));
    const { text: shown, mapLine } = stripHeaderMapped(text);
    return buildDoc(toHast(shown, mapLine));
  }, [text, header]);
  const entries = useMemo(() => outline(doc), [doc]);
  const [collapsed, setCollapsed] = useState<ReadonlySet<string>>(new Set());
  const toggle = (id: string) =>
    setCollapsed((c) => {
      const next = new Set(c);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  const scroller = useRef<HTMLElement | null>(null);
  const attach = useCallback(
    (el: HTMLElement | null) => {
      scroller.current = el;
      if (typeof scrollRef === "function") scrollRef(el);
      else if (scrollRef) scrollRef.current = el;
    },
    [scrollRef],
  );
  return (
    <div className="relative h-full min-h-0 min-w-0 border-l border-line">
      <section ref={attach} aria-label={t("editor.preview", { name })} className="h-full min-h-0 overflow-y-auto">
        <div className="px-8 pt-6 pb-24">
          <Markdown doc={doc} collapsed={collapsed} onToggle={toggle} />
        </div>
      </section>
      {entries.length > 0 ? <PreviewOutline doc={doc} entries={entries} scroller={scroller} expand={(ids) => setCollapsed((c) => new Set([...c].filter((id) => !ids.includes(id))))} /> : null}
    </div>
  );
}

/** "Neste arquivo" over the preview: Enter takes the preview to the section, and the editor
 *  follows it as with any scroll; Esc closes it and gives the focus back (LED-05). */
function PreviewOutline({ doc, entries, scroller, expand }: { doc: Doc; entries: readonly OutlineEntry[]; scroller: RefObject<HTMLElement | null>; expand: (ids: readonly string[]) => void }) {
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState<string | null>(null);
  /** The section asked for; a new object each time, so asking again scrolls again. */
  const [target, setTarget] = useState<{ id: string } | null>(null);
  const jump = useRef<Jump | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const panelId = useId();

  // The section on screen, followed only while the panel shows it.
  useLayoutEffect(() => {
    const el = scroller.current;
    if (!open || !el) return;
    let frame = 0;
    const update = () => {
      frame = 0;
      const boxes = headings(el).map((h) => ({ id: h.id, top: h.getBoundingClientRect().top, visible: h.getClientRects().length > 0 }));
      if (jump.current && holdsJump(jump.current, boxes, el.scrollTop)) return setActive(jump.current.id);
      jump.current = null;
      setActive(pickActive(boxes, entries.map((e) => e.id), el.getBoundingClientRect().top + 24));
    };
    const onScroll = () => {
      if (!frame) frame = requestAnimationFrame(update);
    };
    el.addEventListener("scroll", onScroll, { passive: true });
    update();
    return () => {
      el.removeEventListener("scroll", onScroll);
      if (frame) cancelAnimationFrame(frame);
    };
  }, [open, entries, scroller]);

  // After the render that opened the sections around it.
  useLayoutEffect(() => {
    const el = scroller.current;
    const heading = target && el ? headings(el).find((h) => h.id === target.id) : undefined;
    if (!el || !target || !heading) return;
    scrollWithin(el, heading, "start");
    jump.current = { id: target.id, top: el.scrollTop };
    setActive(target.id);
  }, [target, scroller]);

  useEffect(() => {
    if (!open) return;
    box.current?.querySelector<HTMLElement>('nav button[tabindex="0"]')?.focus();
    const onDown = (e: PointerEvent) => {
      if (e.target instanceof Node && !box.current?.contains(e.target)) setOpen(false);
    };
    document.addEventListener("pointerdown", onDown);
    return () => document.removeEventListener("pointerdown", onDown);
  }, [open]);

  return (
    <div
      ref={box}
      // The panel's height is half of the preview's.
      className="pointer-events-none absolute inset-0 *:pointer-events-auto"
      onKeyDown={(e) => {
        if (e.key !== "Escape" || !open) return;
        e.preventDefault();
        e.stopPropagation();
        setOpen(false);
        button.current?.focus();
      }}
    >
      <button
        ref={button}
        type="button"
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-controls={open ? panelId : undefined}
        onClick={() => setOpen((o) => !o)}
        className="absolute top-2 right-4 inline-flex h-7 items-center gap-1 rounded-[var(--radius-sm)] border border-line bg-panel px-2 text-[12px] text-muted hover:bg-raise hover:text-text aria-expanded:bg-raise"
      >
        {t("editor.previewOutline")}
        <ChevronDown aria-hidden="true" className="size-3 flex-none" />
      </button>
      {open ? (
        <div
          id={panelId}
          role="dialog"
          aria-label={t("markdown.outlineLabel")}
          className="absolute top-10 right-4 z-20 flex max-h-[50%] w-[248px] max-w-[calc(100%-32px)] flex-col rounded-[var(--radius-md)] border border-line-strong bg-panel shadow-xl"
        >
          <Outline
            entries={entries}
            active={active}
            onNavigate={(id) => {
              expand(ancestry(doc, id));
              setTarget({ id });
            }}
          />
        </div>
      ) : null}
    </div>
  );
}
