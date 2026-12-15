// PDF (EXP-05, EXP-06, TD-34; spike T7): the export is printed by the webview itself. A print
// container with the export's body goes at the end of the page; on screen it is hidden, and in
// print everything else is. The app's own fonts apply, so the PDF carries Inter and JetBrains
// Mono on every system. The file is written by the system's print dialog, never by the app.

import { UI_FONT } from "./build";

export const PRINT_ID = "quire-print";

/** A little less than the width of the text on an A4 page (210 mm less two margins of 14 mm, see
 *  `@page` in the export sheet), so no column is narrower on paper than it was measured. */
const MEASURE_WIDTH = "181mm";

/** The style sheet and the body of an export document. */
export function printParts(html: string): { css: string; body: string } {
  const doc = new DOMParser().parseFromString(html, "text/html");
  const css = [...doc.querySelectorAll("style")].map((s) => s.textContent ?? "").join("\n");
  // The export has no script; nothing that runs is ever carried over.
  for (const s of doc.querySelectorAll("script, style")) s.remove();
  return { css, body: doc.body.innerHTML };
}

/** The export's style sheet for print only, with the rest of the app out of the page. */
export function printCss(css: string): string {
  return `@media screen { #${PRINT_ID} { display: none !important; } }
@media print {
  html, body { height: auto !important; min-height: 0 !important; overflow: visible !important; background: #fff !important; color-scheme: light; }
  body > *:not(#${PRINT_ID}) { display: none !important; }
  #${PRINT_ID} { display: block !important; }
${css}
  .rows { margin-bottom: 12px; }
  .rows table { table-layout: fixed; margin: -1px 0 0; overflow: visible; }
  .rows > :first-child > table { margin-top: 12px; }
  .rows td, .rows th { overflow-wrap: anywhere; }
}`;
}

/** WebKit (the app on Linux and macOS) ignores `break-inside` on a table row, and cut rows between
 *  two pages (AJU-01). Chromium (Windows) obeys it, and repeats the header on each page too. */
export function cutsRows(userAgent: string): boolean {
  return /AppleWebKit/.test(userAgent) && !/Chrom(e|ium)/.test(userAgent);
}

/** The widths the browser gives each table and its columns on a page, in percent of the text. */
function measure(tables: readonly HTMLTableElement[], css: string): { table: number; columns: number[] }[] {
  const stage = document.createElement("div");
  stage.style.cssText = `position: fixed; top: 0; left: -300mm; width: ${MEASURE_WIDTH}; visibility: hidden; font: 11pt/1.6 ${UI_FONT};`;
  const root = stage.attachShadow({ mode: "open" });
  const style = document.createElement("style");
  style.textContent = `${css}\ntable { display: table; }`;
  const copies = tables.map((t) => t.cloneNode(true) as HTMLTableElement);
  root.append(style, ...copies);
  document.body.append(stage);
  const full = stage.getBoundingClientRect().width;
  const widths = copies.map((t) => {
    const cells = [...(t.rows[0]?.cells ?? [])].map((c) => c.getBoundingClientRect().width);
    const sum = cells.reduce((a, b) => a + b, 0);
    return { table: Math.min(100, (sum / full) * 100), columns: cells.map((w) => (w / sum) * 100) };
  });
  stage.remove();
  return widths;
}

function keep(doc: Document, ...children: Node[]): HTMLElement {
  const box = doc.createElement("div");
  box.className = "keep";
  box.append(...children);
  return box;
}

/** AJU-01: `break-inside` works on a block, so each row becomes a table of its own in a block, with
 *  the column widths of the original. (Straight on the table it left the gap of the old page
 *  break between two lines of a cell.) A row taller than a page is the only one that breaks. The
 *  header (and the headings kept with the table) stays with the first row; a table that fits in
 *  a page still goes whole to the next one. */
function splitRows(content: HTMLElement, css: string): void {
  const doc = content.ownerDocument;
  const tables = [...content.querySelectorAll("table")].filter((t) => (t.tBodies[0]?.rows.length ?? 0) > 1);
  if (tables.length === 0) return;
  const widths = measure(tables, css);
  tables.forEach((table, i) => {
    const size = widths[i];
    // Not laid out: the table stays as it is.
    if (!size || !(size.table > 0)) return;
    table.style.width = `${size.table}%`;
    for (const row of table.rows) [...row.cells].forEach((cell, c) => (cell.style.width = `${size.columns[c] ?? 0}%`));

    const parent = table.parentElement;
    let outer = parent?.matches(".keep") ? parent : null;
    if (!outer) {
      outer = keep(doc);
      table.replaceWith(outer);
      outer.append(table);
    }
    outer.append(keep(doc, ...outer.childNodes));
    outer.classList.add("rows");
    for (const row of [...(table.tBodies[0]?.rows ?? [])].slice(1)) {
      const one = table.cloneNode(false) as HTMLTableElement;
      one.createTBody().append(row);
      outer.append(keep(doc, one));
    }
  });
}

/** Puts the export in the print container, replacing the previous one. It stays (hidden on
 *  screen) until the next print: the system dialog prints the page when the user confirms. */
export function mountPrint(html: string, doc: Document = document): HTMLElement {
  doc.getElementById(PRINT_ID)?.remove();
  const { css, body } = printParts(html);
  const box = doc.createElement("div");
  box.id = PRINT_ID;
  const style = doc.createElement("style");
  style.textContent = printCss(css);
  const content = doc.createElement("div");
  content.innerHTML = body;
  if (cutsRows(navigator.userAgent)) splitRows(content, css);
  box.append(style, content);
  doc.body.append(box);
  return box;
}
