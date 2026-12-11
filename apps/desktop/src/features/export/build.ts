// The HTML export (EXP-01, EXP-03, TD-33): one file built from the same hast tree as the Ler
// mode, with the light theme, inline styles, diagrams as SVG, no JavaScript and nothing
// remote. What the app adds (header, styles, anchors) carries no path of this machine: the
// builder never receives one (EXP-02); the backend checks the user's content before writing.
import type { Element, ElementContent, Properties, Root, RootContent } from "hast";
import { toHtml } from "hast-util-to-html";
import { codeOf, slug, textOf, toHast } from "../../lib/markdown/pipeline";

export interface ExportFile {
  name: string;
  text: string;
}

export interface ExportMeta {
  title: string;
  key: string | null;
  project: string;
  /** Already formatted for the reader (local date). */
  date: string;
  lang: string;
  labels: {
    exportedOn: string;
    contents: string;
    image: string;
    diagramError: string;
    /** "imagem omitida" and the reasons of C4b (SCU-03, SCU-04). */
    imageOmitted: string;
    reason: Record<OmitReason, string>;
  };
}

/** Why an image of the spec folder is left out of the export (C4b, SCU-03). */
export type OmitReason = "outside" | "broken";

/** An image the backend left out without reading its target, with the reason. */
export interface Omitted {
  omitted: OmitReason;
}

/** An image left out of the export, for the notice of the export (SCU-03). */
export interface OmittedImage {
  /** The exported Markdown file that references it. */
  file: string;
  image: string;
  reason: OmitReason;
}

/** What the builder needs from outside; injected so tests run without Shiki or Mermaid. */
export interface ExportDeps {
  /** A diagram as SVG markup. */
  mermaid: (code: string) => Promise<string>;
  /** A code block with inline styles, or null to keep it plain. */
  highlight: (code: string, lang: string) => Promise<Element | null>;
  /** An image of the spec folder as a `data:` URL, left out with the reason, or null. */
  image: (name: string) => Promise<string | Omitted | null>;
}

/** The font stacks of the app; the export embeds no font file. */
export const UI_FONT = "Inter, ui-sans-serif, system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif";
const MONO_FONT = "'JetBrains Mono', ui-monospace, 'SFMono-Regular', Menlo, Consolas, monospace";

/** The fixed style sheet of the export: the light theme of docs/design/tokens.css. */
export const EXPORT_CSS = `
:root { color-scheme: light; --text:#1f2328; --muted:#59636e; --line:#d1d9e0; --code:#f6f8fa; --acc:#0969da; }
* { box-sizing: border-box; }
body { margin: 0 auto; max-width: 880px; padding: 32px 24px 64px; font: 15px/1.6 ${UI_FONT}; color: var(--text); background: #fff; }
header.export { border-bottom: 1px solid var(--line); margin-bottom: 28px; padding-bottom: 14px; }
header.export h1 { margin: 0 0 4px; font-size: 26px; }
header.export p { margin: 0; color: var(--muted); font-size: 13px; }
header.export nav { margin-top: 10px; font-size: 13px; }
header.export nav a { margin-right: 12px; }
section.file { margin-top: 40px; }
section.file > .file-name { margin: 0 0 8px; font: 600 12px/1.4 ${MONO_FONT}; color: var(--muted); text-transform: none; }
h1, h2, h3, h4 { line-height: 1.25; } h1 { font-size: 26px; } h2 { font-size: 20px; margin-top: 30px; } h3 { font-size: 17px; }
a { color: var(--acc); }
code, pre, kbd { font-family: ${MONO_FONT}; font-size: 13px; }
:not(pre) > code { background: var(--code); padding: 1px 5px; border-radius: 4px; }
pre { background: var(--code); padding: 12px 14px; border-radius: 6px; overflow-x: auto; }
blockquote { margin: 12px 0; padding: 0 14px; border-left: 3px solid var(--line); color: var(--muted); }
table { border-collapse: collapse; margin: 12px 0; display: block; overflow-x: auto; }
th, td { border: 1px solid var(--line); padding: 6px 10px; text-align: left; vertical-align: top; }
th { background: var(--code); }
img { max-width: 100%; }
figure.mermaid { margin: 16px 0; text-align: center; }
figure.mermaid svg { max-width: 100% !important; height: auto; }
.file-ref { font-family: ${MONO_FONT}; font-size: 13px; }
code, pre, kbd, .file-ref, section.file > .file-name { font-variant-ligatures: none; }
@page { size: A4; margin: 16mm 14mm; }
@media print {
  body { max-width: none; padding: 0; font-size: 11pt; }
  section.file { break-before: page; margin-top: 0; }
  section.file:first-of-type { break-before: auto; }
  h1, h2, h3, h4 { break-after: avoid; page-break-after: avoid; }
  pre, table, figure.mermaid, blockquote, .keep { break-inside: avoid; page-break-inside: avoid; }
  /* A table longer than a page breaks between rows, never inside one (T20). */
  tr { break-inside: avoid; page-break-inside: avoid; }
  pre { white-space: pre-wrap; overflow: visible; }
  table { display: table; }
  /* WebKit can still leave a heading behind a diagram (T20): a group with a diagram is one
     unbreakable box, and a diagram never grows past a page. */
  .keep:has(> figure.mermaid) { display: inline-block; width: 100%; }
  figure.mermaid svg { max-height: 230mm; }
}
`;

const el = (tagName: string, properties: Properties, children: ElementContent[]): Element => ({ type: "element", tagName, properties, children });
const text = (value: string): ElementContent => ({ type: "text", value });

/** `spec.md` -> `spec-md`: the anchor of a file and the prefix of its ids. */
export function fileAnchor(name: string): string {
  return slug(name);
}

/** Removes what is not for the reader or could reach out: internal `data-*` attributes, event
 *  handlers and inline scripts in links. */
function clean(node: Root | Element): void {
  if (node.type === "element") {
    const props: Properties = {};
    for (const [k, v] of Object.entries(node.properties ?? {})) {
      if (/^data[A-Z]/.test(k) || /^on/i.test(k)) continue;
      props[k] = v;
    }
    node.properties = props;
  }
  for (const child of node.children) if (child.type === "element") clean(child);
}

/** Heading ids, unique in the file, as the Ler mode and `quire_core::refs::heading_anchors`. */
function headingIds(root: Root, prefix: string): void {
  const used = new Map<string, number>();
  const visit = (node: Root | Element) => {
    for (const child of node.children) {
      if (child.type !== "element") continue;
      if (/^h[1-6]$/.test(child.tagName)) {
        const base = slug(textOf(child).trim());
        const n = used.get(base) ?? 0;
        used.set(base, n + 1);
        child.properties = { ...child.properties, id: `${prefix}--${n === 0 ? base : `${base}-${n}`}` };
      } else {
        // GFM footnotes and their back links: prefixed so files never collide.
        const id = child.properties?.id;
        if (typeof id === "string") child.properties = { ...child.properties, id: `${prefix}--${id}` };
        visit(child);
      }
    }
  };
  visit(root);
}

/** EXP-03: links to an exported file become internal anchors; to another file, text with the
 *  file name only; http(s) stays a link; anything else becomes text. Remote images become
 *  text; images of the spec folder are embedded. */
async function rewrite(parent: Root | Element, at: Place, exported: ReadonlySet<string>, meta: ExportMeta, deps: ExportDeps): Promise<void> {
  const { prefix } = at;
  for (let i = 0; i < parent.children.length; i++) {
    const node = parent.children[i] as RootContent | ElementContent;
    if (node.type !== "element") continue;
    if (node.tagName === "a") {
      const href = String(node.properties?.href ?? "");
      if (/^https?:\/\//i.test(href)) {
        node.properties = { href, rel: ["noopener", "noreferrer"] };
      } else if (href.startsWith("#")) {
        node.properties = { href: `#${prefix}--${href.slice(1)}` };
      } else {
        const [rawPath = "", anchor] = href.split("#");
        const path = decodeURIComponent(rawPath).replace(/^\.\//, "");
        if (path && !path.includes("/") && !path.includes("\\") && exported.has(path)) {
          const target = fileAnchor(path);
          node.properties = { href: anchor ? `#${target}--${slug(anchor)}` : `#${target}` };
        } else {
          const label = textOf(node).trim();
          const base = path.split(/[\\/]/).pop() ?? "";
          const children: ElementContent[] = [...node.children];
          if (base && label !== base && !/^[a-z][a-z0-9+.-]*:/i.test(path)) children.push(text(` (${base})`));
          parent.children[i] = el("span", { className: ["file-ref"] }, children);
          continue;
        }
      }
    } else if (node.tagName === "img") {
      const src = String(node.properties?.src ?? "");
      const alt = String(node.properties?.alt ?? "");
      const local = src.replace(/^\.\//, "");
      const data = !/^[a-z][a-z0-9+.-]*:/i.test(src) && local && !local.includes("/") && !local.includes("\\") ? await deps.image(decodeURIComponent(local)) : null;
      const name = src.split(/[\\/]/).pop() ?? "";
      const what = `${alt || name}${alt && name ? ` (${name})` : ""}`;
      if (typeof data === "string") {
        node.properties = { src: data, alt };
      } else if (data) {
        // SCU-03: a link out of the worktree (or a broken one) is left out, with the reason.
        const image = decodeURIComponent(local);
        if (!at.omitted.some((o) => o.file === at.file && o.image === image)) at.omitted.push({ file: at.file, image, reason: data.omitted });
        parent.children[i] = el("span", { className: ["file-ref"] }, [text(`[${meta.labels.imageOmitted}: ${what} — ${meta.labels.reason[data.omitted]}]`)]);
      } else {
        parent.children[i] = el("span", { className: ["file-ref"] }, [text(`[${meta.labels.image}: ${what}]`)]);
      }
      continue;
    } else if (node.tagName === "pre") {
      const code = codeOf(node);
      if (code?.lang === "mermaid") {
        try {
          const svg = sizeSvg(sanitizeSvg(await deps.mermaid(code.code)));
          parent.children[i] = el("figure", { className: ["mermaid"] }, [{ type: "raw", value: svg } as unknown as ElementContent]);
        } catch (e) {
          parent.children[i] = el("pre", {}, [text(`${meta.labels.diagramError}: ${e instanceof Error ? e.message : String(e)}\n\n${code.code}`)]);
        }
        continue;
      }
      if (code) {
        const pre = await deps.highlight(code.code, code.lang).catch(() => null);
        if (pre) {
          clean(pre);
          parent.children[i] = pre;
        }
        continue;
      }
    }
    await rewrite(node, at, exported, meta, deps);
  }
}

/** Where `rewrite` is: the file and its anchor prefix, and the images left out so far. */
interface Place {
  file: string;
  prefix: string;
  omitted: OmittedImage[];
}

/** Mermaid's SVG with anything that could run or reach out removed (strict mode already does
 *  most of it): scripts, event handlers, `@import`, remote `url()` and remote links. */
export function sanitizeSvg(svg: string): string {
  return svg
    .replace(/<script[\s\S]*?<\/script>/gi, "")
    .replace(/\son[a-z]+\s*=\s*("[^"]*"|'[^']*')/gi, "")
    .replace(/@import[^;]*;/gi, "")
    .replace(/url\(\s*(['"]?)(?:https?:)?\/\/[^)]*\)/gi, "none")
    .replace(/\s(?:xlink:)?href\s*=\s*("|')(?:https?:)?\/\/[^"']*\1/gi, "");
}

/** Gives a diagram its size from the `viewBox` (`width`/`height` attributes; CSS still caps it
 *  at the column width). Mermaid writes `width="100%"` and no height, and WebKit then decides
 *  page breaks before it knows how tall the diagram is, leaving its heading behind (T20). */
export function sizeSvg(svg: string): string {
  const box = /<svg\b[^>]*\bviewBox="\s*[-\d.]+[\s,]+[-\d.]+[\s,]+([\d.]+)[\s,]+([\d.]+)\s*"/.exec(svg);
  if (!box) return svg;
  const [, w, h] = box;
  return svg.replace(/<svg\b[^>]*>/, (open) =>
    open
      .replace(/\s(width|height)="[^"]*"/g, "")
      .replace(/^<svg/, `<svg width="${Math.ceil(Number(w))}" height="${Math.ceil(Number(h))}"`),
  );
}

/** WebKit ignores `break-after: avoid`: each heading is kept with the block after it (T7), and
 *  a run of headings (an h2 right before its first h3) with the block after the last one, so
 *  no heading is left alone at the foot of a page (E2E of v0.3, T20). */
function keepHeadings(parent: Root | Element): void {
  const out: (RootContent | ElementContent)[] = [];
  const kids = parent.children as (RootContent | ElementContent)[];
  const isHeading = (n: RootContent | ElementContent | undefined) => n?.type === "element" && /^h[1-6]$/.test(n.tagName);
  for (let i = 0; i < kids.length; i++) {
    const node = kids[i];
    if (!node) continue;
    if (isHeading(node)) {
      const group: ElementContent[] = [node as ElementContent];
      let j = i + 1;
      while (j < kids.length && (kids[j]?.type === "text" || isHeading(kids[j]))) {
        if (isHeading(kids[j])) group.push(kids[j] as ElementContent);
        j++;
      }
      const next = kids[j];
      if (next && next.type === "element") {
        out.push(el("div", { className: ["keep"] }, [...group, next as ElementContent]));
        i = j;
        continue;
      }
    }
    if (node.type === "element" && node.tagName !== "figure") keepHeadings(node);
    out.push(node);
  }
  parent.children = out as never;
}

/** The whole export as one HTML document. Images left out of it are added to `omitted`, for
 *  the notice of the export (SCU-03). */
export async function buildExport(files: readonly ExportFile[], meta: ExportMeta, deps: ExportDeps, omitted: OmittedImage[] = []): Promise<string> {
  const exported = new Set(files.map((f) => f.name));
  const sections: ElementContent[] = [];
  for (const f of files) {
    const prefix = fileAnchor(f.name);
    const tree = toHast(f.text);
    clean(tree);
    headingIds(tree, prefix);
    await rewrite(tree, { file: f.name, prefix, omitted }, exported, meta, deps);
    keepHeadings(tree);
    sections.push(
      el("section", { className: ["file"], id: prefix }, [el("p", { className: ["file-name"] }, [text(f.name)]), ...(tree.children as ElementContent[])]),
    );
  }
  const heading = meta.key && !meta.title.includes(meta.key) ? `${meta.key} — ${meta.title}` : meta.title;
  const facts = [meta.key, meta.project, `${meta.labels.exportedOn} ${meta.date}`].filter(Boolean).join(" · ");
  const nav: ElementContent[] =
    files.length > 1 ? [el("nav", { ariaLabel: meta.labels.contents }, files.map((f) => el("a", { href: `#${fileAnchor(f.name)}` }, [text(f.name)])))] : [];
  const doc: Root = {
    type: "root",
    children: [
      { type: "doctype" },
      el("html", { lang: meta.lang }, [
        el("head", {}, [
          el("meta", { charSet: "utf-8" }, []),
          el("meta", { name: "viewport", content: "width=device-width, initial-scale=1" }, []),
          el("meta", { name: "generator", content: "Quire" }, []),
          el("title", {}, [text(heading)]),
          el("style", {}, [text(EXPORT_CSS)]),
        ]),
        el("body", {}, [
          el("header", { className: ["export"] }, [el("h1", {}, [text(heading)]), el("p", {}, [text(facts)]), ...nav]),
          el("main", {}, sections),
        ]),
      ]),
    ],
  };
  return toHtml(doc, { allowDangerousHtml: true });
}
