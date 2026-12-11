import { Fragment, type ReactNode } from "react";
import { commands } from "../ipc";
import { tooltipProps } from "../../ui/Tooltip";

/** One inline piece of a single-line Markdown text (RL-04). */
export type InlineToken =
  | { kind: "text"; text: string }
  | { kind: "code"; text: string }
  | { kind: "strong"; children: InlineToken[] }
  | { kind: "em"; children: InlineToken[] }
  | { kind: "link"; href: string; children: InlineToken[] };

// Order matters: code first (its content is literal), then comments, links, bold, italic.
// Emphasis opens before a non-space and closes after one, as in CommonMark (`*.md e *.ts` is text).
const INLINE =
  /`([^`]+)`|<!--([\s\S]*?)-->|\[([^\]]+)\]\(([^)\s]+)\)|\*\*(?=\S)([\s\S]*?\S)\*\*|(?<![\p{L}\p{N}])__(?=\S)([\s\S]*?\S)__(?![\p{L}\p{N}])|\*(?=[^\s*])([^*]*?[^\s*])\*|(?<![\p{L}\p{N}_])_(?=[^\s_])([^_]*?[^\s_])_(?![\p{L}\p{N}_])/gu;

/** Parses the inline Markdown of a title, field or list item: code, bold, italic and links.
 *  Raw HTML is never produced; an HTML comment (`<!-- REF-01 -->`) is dropped. Anything else,
 *  such as an unmatched `**`, stays as text. */
export function parseInline(text: string): InlineToken[] {
  const out: InlineToken[] = [];
  let last = 0;
  const push = (t: string) => {
    if (!t) return;
    const prev = out[out.length - 1];
    if (prev?.kind === "text") prev.text += t;
    else out.push({ kind: "text", text: t });
  };
  for (const m of text.matchAll(INLINE)) {
    push(text.slice(last, m.index));
    last = m.index + m[0].length;
    if (m[1] !== undefined) out.push({ kind: "code", text: m[1] });
    else if (m[2] !== undefined) continue;
    else if (m[3] !== undefined && m[4] !== undefined) out.push({ kind: "link", href: m[4], children: parseInline(m[3]) });
    else if (m[5] !== undefined || m[6] !== undefined) out.push({ kind: "strong", children: parseInline(m[5] ?? m[6] ?? "") });
    else out.push({ kind: "em", children: parseInline(m[7] ?? m[8] ?? "") });
  }
  push(text.slice(last));
  return out;
}

/** The text a reader sees: Markdown marks removed, comment delimiters removed but their content
 *  kept (search hits inside `<!-- REF-01 -->` still show). For snippets and `title` attributes. */
export function stripMd(text: string): string {
  return text
    .replace(/<!--\s*([\s\S]*?)\s*-->/g, "$1")
    .replace(/\[([^\]]+)\]\([^)\s]+\)/g, "$1")
    .replace(/\*\*(?=\S)([\s\S]*?\S)\*\*/g, "$1")
    .replace(/(?<![\p{L}\p{N}])__(?=\S)([\s\S]*?\S)__(?![\p{L}\p{N}])/gu, "$1")
    .replace(/\*(?=[^\s*])([^*]*?[^\s*])\*/g, "$1")
    // A snippet can cut a pair in half: the leftover marks go too.
    .replace(/\*\*|`/g, "");
}

const SAFE_LINK = /^https?:\/\//i;

function render(tokens: readonly InlineToken[], plain: boolean): ReactNode {
  return tokens.map((tok, i) => {
    switch (tok.kind) {
      case "text":
        return <Fragment key={i}>{tok.text}</Fragment>;
      case "code":
        return (
          <code key={i} className="rounded-[var(--radius-sm)] bg-raise px-1 font-code text-[0.9em] [overflow-wrap:anywhere]">
            {tok.text}
          </code>
        );
      case "strong":
        return (
          <strong key={i} className="font-semibold">
            {render(tok.children, plain)}
          </strong>
        );
      case "em":
        return <em key={i}>{render(tok.children, plain)}</em>;
      case "link":
        // Inside a button (a task row) a link cannot be one; elsewhere only http(s) opens.
        if (plain || !SAFE_LINK.test(tok.href)) return <Fragment key={i}>{render(tok.children, plain)}</Fragment>;
        return (
          <a
            key={i}
            href={tok.href}
            {...tooltipProps(tok.href)}
            className="text-acc underline decoration-dotted underline-offset-2 [overflow-wrap:anywhere]"
            onClick={(e) => {
              e.preventDefault();
              void commands.openExternal(tok.href);
            }}
          >
            {render(tok.children, plain)}
          </a>
        );
    }
  });
}

/** Inline Markdown of a single line (task titles, detail fields, metadata chips), without HTML
 *  (RL-04). `plain` renders links as text, for places that are already a button. */
export function InlineMd({ text, plain = false }: { text: string; plain?: boolean }) {
  return <>{render(parseInline(text), plain)}</>;
}
