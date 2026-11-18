// T7 spike (disposable, v0.3): the export HTML of TD-33 built from the same hast tree as the
// Ler mode, with Shiki inline styles and Mermaid as inline SVG, in the real WebKitGTK.
import type { Element, ElementContent, Root, RootContent } from "hast";
import { toHtml } from "hast-util-to-html";
import mermaid from "mermaid";
import { codeToHast } from "shiki";
import { codeOf, toHast } from "../lib/markdown/pipeline";
import { buildExport, type ExportDeps, UI_FONT } from "../features/export/build";
import { highlightLight } from "../lib/markdown/highlight";
import { renderMermaidForExport } from "../lib/markdown/mermaid";
import { generateMarkdown } from "../spike/generate";

const params = new URLSearchParams(location.search);
const fontBase = params.get("fonts"); // file:// folder of the embedded fonts, for the app-fonts variant

const CSS = `
:root { color-scheme: light; --text:#1f2328; --muted:#59636e; --line:#d1d9e0; --code:#f6f8fa; --acc:#0969da; }
body { margin: 0 auto; max-width: 860px; padding: 32px 24px; font: 15px/1.6 'Inter', system-ui, sans-serif; color: var(--text); background: #fff; }
header.export { border-bottom: 1px solid var(--line); margin-bottom: 24px; padding-bottom: 12px; color: var(--muted); font-size: 13px; }
h1, h2, h3 { line-height: 1.25; } h1 { font-size: 28px; } h2 { font-size: 21px; margin-top: 32px; } h3 { font-size: 17px; }
a { color: var(--acc); }
code, pre { font-family: 'JetBrains Mono', ui-monospace, monospace; font-size: 13px; }
pre { background: var(--code); padding: 12px 14px; border-radius: 6px; overflow-x: auto; }
table { border-collapse: collapse; margin: 12px 0; } th, td { border: 1px solid var(--line); padding: 6px 10px; text-align: left; vertical-align: top; }
figure.mermaid { margin: 16px 0; text-align: center; } figure.mermaid svg { max-width: 100%; height: auto; }
@page { size: A4; margin: 16mm 14mm; }
@media print {
  body { max-width: none; padding: 0; font-size: 11pt; }
  h1, h2, h3, h4 { break-after: avoid; page-break-after: avoid; }
  pre, table, figure.mermaid, blockquote, .keep { break-inside: avoid; page-break-inside: avoid; }
  pre { white-space: pre-wrap; overflow: visible; }
}`;

function fontFaces(base: string): string {
  const face = (family: string, file: string) =>
    `@font-face { font-family: '${family}'; font-weight: 100 900; src: url('${base}/${file}') format('woff2'); }`;
  return [
    face("Inter", "inter-latin-wght-normal.woff2"),
    face("Inter", "inter-latin-ext-wght-normal.woff2"),
    face("JetBrains Mono", "jetbrains-mono-latin-wght-normal.woff2"),
    face("JetBrains Mono", "jetbrains-mono-latin-ext-wght-normal.woff2"),
  ].join("\n");
}

async function report(data: unknown): Promise<void> {
  await fetch("/__spike/report", { method: "POST", body: JSON.stringify(data) });
}
async function save(name: string, body: string): Promise<void> {
  await fetch(`/__spike/file?name=${encodeURIComponent(name)}`, { method: "POST", body });
}

let seq = 0;

/** WebKit ignores break-after: avoid; keep each heading with the block after it instead. */
function keepHeadings(parent: Root | Element): void {
  const out: (RootContent | ElementContent)[] = [];
  const kids = parent.children as (RootContent | ElementContent)[];
  for (let i = 0; i < kids.length; i++) {
    const node = kids[i];
    if (!node) continue;
    if (node.type === "element" && /^h[1-6]$/.test(node.tagName)) {
      let j = i + 1;
      while (j < kids.length && kids[j]?.type === "text") j++;
      const next = kids[j];
      if (next && next.type === "element" && !/^h[1-6]$/.test(next.tagName)) {
        out.push({ type: "element", tagName: "div", properties: { className: ["keep"] }, children: [node, next] as ElementContent[] });
        i = j;
        continue;
      }
    }
    if (node.type === "element") keepHeadings(node);
    out.push(node);
  }
  parent.children = out as never;
}
async function build(md: string, htmlLabels: boolean, fonts: string | null, keep = false) {
  const t0 = performance.now();
  const tree = toHast(md) as Root;
  const tParse = performance.now();
  mermaid.initialize({
    startOnLoad: false,
    theme: "default",
    securityLevel: "strict",
    layout: "dagre",
    htmlLabels,
    flowchart: { htmlLabels },
  });
  let tHighlight = 0;
  let tMermaid = 0;
  let diagrams = 0;
  let mermaidErrors = 0;
  const visit = async (parent: Root | Element) => {
    for (let i = 0; i < parent.children.length; i++) {
      const node = parent.children[i] as RootContent | ElementContent;
      if (node.type !== "element") continue;
      const code = node.tagName === "pre" ? codeOf(node) : null;
      if (code && code.lang === "mermaid") {
        const t = performance.now();
        try {
          const { svg } = await mermaid.render(`export-mmd-${seq++}`, code.code);
          diagrams++;
          parent.children[i] = {
            type: "element",
            tagName: "figure",
            properties: { className: ["mermaid"] },
            children: [{ type: "raw", value: svg } as unknown as ElementContent],
          };
        } catch (e) {
          mermaidErrors++;
          parent.children[i] = { type: "element", tagName: "pre", properties: {}, children: [{ type: "text", value: `Mermaid: ${String(e)}` }] };
        }
        tMermaid += performance.now() - t;
      } else if (code) {
        const t = performance.now();
        try {
          const hast = await codeToHast(code.code, { lang: code.lang || "text", theme: "github-light" });
          const pre = hast.children.find((c) => c.type === "element");
          if (pre) parent.children[i] = pre as Element;
        } catch {
          // Unknown language: keep the plain block.
        }
        tHighlight += performance.now() - t;
      } else {
        await visit(node);
      }
    }
  };
  await visit(tree);
  if (keep) keepHeadings(tree);
  const tTransform = performance.now();
  const body = toHtml(tree, { allowDangerousHtml: true });
  const html = `<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><title>ACME-1452 — export</title><style>${fonts ? fontFaces(fonts) : ""}${CSS}</style></head><body><header class="export">ACME-1452 · acme_gateway · exportado em 2026-11-17</header>${body}</body></html>`;
  const tEnd = performance.now();
  return {
    html,
    metrics: {
      htmlLabels,
      fonts: Boolean(fonts),
      bytes: new TextEncoder().encode(html).length,
      parseMs: Math.round(tParse - t0),
      highlightMs: Math.round(tHighlight),
      mermaidMs: Math.round(tMermaid),
      serializeMs: Math.round(tEnd - tTransform),
      totalMs: Math.round(tEnd - t0),
      diagrams,
      mermaidErrors,
      foreignObject: (html.match(/<foreignObject/g) ?? []).length,
      scripts: (html.match(/<script/gi) ?? []).length,
      remote: (html.match(/(?:src|href)="https?:/g) ?? []).length,
    },
  };
}

/** T19: the final builder of the app (features/export), with the app's Shiki and Mermaid. */
async function final(md: string) {
  const deps: ExportDeps = {
    mermaid: (code) => renderMermaidForExport(code, UI_FONT),
    highlight: (code, lang) => highlightLight(code, lang),
    image: async () => null,
  };
  const meta = {
    title: "ACME-1452 — export",
    key: "ACME-1452",
    project: "acme_gateway",
    date: "18/11/2026",
    lang: "pt-BR",
    labels: { exportedOn: "Exportado em", contents: "Arquivos", image: "imagem", diagramError: "Diagrama inválido" },
  };
  for (const name of ["export-final-cold.html", "export-final.html"]) {
    const t0 = performance.now();
    const html = await buildExport([{ name: "spec.md", text: md }], meta, deps);
    const totalMs = Math.round(performance.now() - t0);
    await report({
      name,
      mdBytes: md.length,
      bytes: new TextEncoder().encode(html).length,
      totalMs,
      diagrams: (html.match(/<figure class="mermaid">/g) ?? []).length,
      foreignObject: (html.match(/<foreignObject/g) ?? []).length,
      scripts: (html.match(/<script/gi) ?? []).length,
      remote: (html.match(/(?:src|href)="https?:/g) ?? []).length,
    });
    await save(name, html);
  }
  await report({ done: true });
}

async function main() {
  const md = generateMarkdown(1);
  if (params.has("final")) {
    await final(md);
    return;
  }
  const status = document.getElementById("status");
  const runs: [string, boolean, string | null][] = [
    ["export-warmup.html", false, null],
    ["export.html", false, null],
    ["export-htmllabels.html", true, null],
    ["export-appfonts.html", false, fontBase],
    ["export-keep.html", false, fontBase],
  ];
  for (const [name, labels, fonts] of runs) {
    const { html, metrics } = await build(md, labels, fonts, name === "export-keep.html");
    await report({ name, mdBytes: md.length, ...metrics });
    await save(name, html);
  }
  await report({ done: true });
  if (status) status.textContent = "pronto";
}

void main();
