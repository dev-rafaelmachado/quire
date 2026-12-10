// References in the Ler mode (REF-04, REF-08): the hast of a file is annotated with what the
// index resolved for it. Id-like tokens and `path:line` citations become `span[data-ref]`
// (rendered as links, or as broken references), and every requirement definition gets an id
// chip `span[data-def]` on its own line (the `<!-- ID -->` comment itself is never rendered).
// Code blocks and links are left alone; inline code is wrapped only when it is a citation.
import type { Element, ElementContent, Root, RootContent, Text } from "hast";
import type { ResolvedRef } from "../../lib/ipc";
import type { Doc, Section } from "../../lib/markdown/pipeline";

const ID_LIKE = /^[A-Z][A-Z0-9]*-\d+$/;

/** HTML elements that cannot have children. */
const VOID = new Set(["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"]);

/** A `path:line` key (`src/a.rs:3`), as the core normalizes it. */
export function isPathKey(key: string): boolean {
  return /:\d+$/.test(key) && !ID_LIKE.test(key);
}

/** The reference shown for each key of a file: the first non-definition occurrence. Prose
 *  tokens that are plain text (TD-39) are left out, so they stay text. */
export function usesByKey(refs: readonly ResolvedRef[]): Map<string, ResolvedRef> {
  const out = new Map<string, ResolvedRef>();
  for (const r of refs) {
    if (r.definition || r.target.kind === "text" || out.has(r.key)) continue;
    out.set(r.key, r);
  }
  return out;
}

function escape(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/** One regex for every key that appears as text: ids with word edges, paths whole. */
function keyPattern(keys: readonly string[]): RegExp | null {
  const parts = [...keys]
    .filter((k) => ID_LIKE.test(k) || isPathKey(k))
    .sort((a, b) => b.length - a.length)
    .map((k) => (ID_LIKE.test(k) ? `(?<![A-Za-z0-9_-])${escape(k)}(?![A-Za-z0-9_])` : `(?<![\\w./\\\\-])${escape(k)}(?!\\d)`));
  return parts.length > 0 ? new RegExp(parts.join("|"), "g") : null;
}

function refSpan(key: string, children: ElementContent[]): Element {
  return { type: "element", tagName: "span", properties: { dataRef: key }, children };
}

function textOf(node: ElementContent): string {
  if (node.type === "text") return node.value;
  if (node.type === "element") return node.children.map(textOf).join("");
  return "";
}

interface Ctx {
  pattern: RegExp | null;
  paths: ReadonlySet<string>;
  defs: ReadonlyMap<number, string[]>;
  placed: Set<number>;
}

function splitText(node: Text, ctx: Ctx): ElementContent[] {
  if (!ctx.pattern) return [node];
  const out: ElementContent[] = [];
  let last = 0;
  for (const m of node.value.matchAll(ctx.pattern)) {
    const at = m.index ?? 0;
    if (at > last) out.push({ type: "text", value: node.value.slice(last, at) });
    out.push(refSpan(m[0], [{ type: "text", value: m[0] }]));
    last = at + m[0].length;
  }
  if (out.length === 0) return [node];
  if (last < node.value.length) out.push({ type: "text", value: node.value.slice(last) });
  return out;
}

function mapChildren(children: ElementContent[], ctx: Ctx): ElementContent[] {
  return children.flatMap((c) => mapNode(c, ctx));
}

function mapNode(node: ElementContent, ctx: Ctx): ElementContent[] {
  if (node.type === "text") return splitText(node, ctx);
  if (node.type !== "element") return [node];
  if (node.tagName === "pre" || node.tagName === "a") return [node];
  if (node.tagName === "code") {
    const key = textOf(node).trim().replace(/\\/g, "/");
    return ctx.paths.has(key) ? [refSpan(key, [node])] : [node];
  }
  const el: Element = { ...node, children: mapChildren(node.children, ctx) };
  // Post-order: the deepest element of a definition's line gets its chip. A void element
  // (`<hr>`, `<br>`, `<img>`…) never does: React refuses children there and the whole tab
  // went white (React #137).
  const line = node.properties["dataSrc"];
  if (typeof line === "number" && !VOID.has(node.tagName) && ctx.defs.has(line) && !ctx.placed.has(line)) {
    ctx.placed.add(line);
    for (const key of ctx.defs.get(line) ?? []) {
      el.children.push({ type: "text", value: " " }, { type: "element", tagName: "span", properties: { dataDef: key }, children: [{ type: "text", value: key }] });
    }
  }
  return [el];
}

function mapRoot(nodes: RootContent[], ctx: Ctx): RootContent[] {
  return nodes.flatMap((n) => (n.type === "doctype" ? [n] : (mapNode(n, ctx) as RootContent[])));
}

function mapSection(s: Section, ctx: Ctx): Section {
  const heading = mapNode(s.heading, ctx)[0];
  return {
    ...s,
    heading: heading && heading.type === "element" ? heading : s.heading,
    body: mapRoot(s.body, ctx),
    children: s.children.map((c) => mapSection(c, ctx)),
  };
}

/** The document with its references marked; unchanged when there are none. */
export function annotateDoc(doc: Doc, refs: readonly ResolvedRef[]): Doc {
  const uses = usesByKey(refs);
  const defs = new Map<number, string[]>();
  for (const r of refs) {
    if (!r.definition || r.target.kind !== "requirement") continue;
    defs.set(r.line, [...(defs.get(r.line) ?? []), r.key]);
  }
  if (uses.size === 0 && defs.size === 0) return doc;
  const keys = [...uses.keys()];
  const ctx: Ctx = { pattern: keyPattern(keys), paths: new Set(keys.filter(isPathKey)), defs, placed: new Set() };
  return { intro: mapRoot(doc.intro, ctx), sections: doc.sections.map((s) => mapSection(s, ctx)) };
}

/** For tests and callers that work on a plain hast root. */
export function annotateRoot(root: Root, refs: readonly ResolvedRef[]): Root {
  const doc = annotateDoc({ intro: root.children, sections: [] }, refs);
  return { ...root, children: doc.intro };
}
