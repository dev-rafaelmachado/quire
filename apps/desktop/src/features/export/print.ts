// PDF (EXP-05, EXP-06, TD-34; spike T7): the export is printed by the webview itself. A print
// container with the export's body goes at the end of the page; on screen it is hidden, and in
// print everything else is. The app's own fonts apply, so the PDF carries Inter and JetBrains
// Mono on every system. The file is written by the system's print dialog, never by the app.

export const PRINT_ID = "quire-print";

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
}`;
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
  box.append(style, content);
  doc.body.append(box);
  return box;
}
