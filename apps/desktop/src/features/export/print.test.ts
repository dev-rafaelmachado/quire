// @vitest-environment jsdom
// T20 (EXP-05): the print container of the PDF export.
import { afterEach, describe, expect, it } from "vitest";
import { mountPrint, PRINT_ID, printCss } from "./print";

const EXPORT = `<!doctype html><html><head><style>body { color: #1f2328; } @media print { pre { break-inside: avoid; } }</style></head><body><header class="export"><h1>ACME-142</h1></header><main><section class="file" id="spec-md"><p>Texto</p></section></main><script>alert(1)</script></body></html>`;

afterEach(() => document.getElementById(PRINT_ID)?.remove());

describe("print container", () => {
  it("holds the export body with its sheet scoped to print, and replaces the previous one", () => {
    document.body.innerHTML = '<div id="root">app</div>';
    const box = mountPrint(EXPORT);
    expect(box.parentElement).toBe(document.body);
    expect(box.querySelector("header.export h1")?.textContent).toBe("ACME-142");
    expect(box.querySelector("#spec-md p")?.textContent).toBe("Texto");
    expect(box.querySelector("script")).toBeNull();
    const css = box.querySelector("style")?.textContent ?? "";
    expect(css).toContain(`@media screen { #${PRINT_ID} { display: none !important; } }`);
    expect(css).toContain(`body > *:not(#${PRINT_ID}) { display: none !important; }`);
    expect(css).toContain("@media print { pre { break-inside: avoid; } }");
    mountPrint(EXPORT.replace("ACME-142", "ACME-170"));
    expect(document.querySelectorAll(`#${PRINT_ID}`)).toHaveLength(1);
    expect(document.querySelector(`#${PRINT_ID} h1`)?.textContent).toBe("ACME-170");
    expect(document.getElementById("root")?.textContent).toBe("app");
  });

  it("the whole export sheet applies only in print", () => {
    const css = printCss(":root { --text: #000; }");
    expect(css.indexOf(":root { --text: #000; }")).toBeGreaterThan(css.indexOf("@media print {"));
    expect(css.trimEnd().endsWith("}")).toBe(true);
  });
});
