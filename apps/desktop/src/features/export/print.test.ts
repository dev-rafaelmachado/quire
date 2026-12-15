// @vitest-environment jsdom
// T20 (EXP-05): the print container of the PDF export.
import { afterEach, describe, expect, it, vi } from "vitest";
import { buildExport } from "./build";
import { cutsRows, mountPrint, PRINT_ID, printCss } from "./print";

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

// AJU-01: WebKit cuts a table row between two pages whatever the CSS says, so in the print
// container each row is a block that does not break. (The pages themselves were looked at in a PDF
// of WebKitGTK; jsdom has no pages.)
describe("rows of a table in the PDF (AJU-01)", () => {
  const WEBKIT = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
  const CHROMIUM = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0";
  const labels = { exportedOn: "em", contents: "c", image: "i", diagramError: "d", imageOmitted: "o", reason: { outside: "f", broken: "q" } };
  const meta = { title: "BILL-40", key: null, project: "acme_billing", date: "d", lang: "pt-BR", labels };
  const deps = { mermaid: async () => "", highlight: async () => null, image: async () => null };
  const TEXT = "## Regras\n\n### Estornos\n\n| Id | Regra |\n|---|---|\n| R1 | um |\n| R2 | dois |\n| R3 | três |\n\nTexto.\n\n| a |\n|---|\n| x |\n| y |\n";

  afterEach(() => vi.restoreAllMocks());

  async function printed(userAgent = WEBKIT): Promise<HTMLElement> {
    vi.spyOn(navigator, "userAgent", "get").mockReturnValue(userAgent);
    // The first column takes a quarter of the 800px of the text, the others the rest.
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const first = this.matches(":is(th, td):first-child");
      const only = first && this.matches(":last-child");
      return { width: this.matches("th, td") ? (only ? 400 : first ? 200 : 600) : 800 } as DOMRect;
    });
    return mountPrint(await buildExport([{ name: "spec.md", text: TEXT }], meta, deps));
  }
  const text = (el: Element) => [...el.querySelectorAll("th, td")].map((c) => c.textContent).join(" ");

  it("each row is a block that does not break; the header and its headings stay with the first", async () => {
    const box = await printed();
    const [rules, plain] = [...box.querySelectorAll(".keep.rows")] as [HTMLElement, HTMLElement];
    const blocks = [...rules.children];
    expect(blocks.every((b) => b.matches("div.keep"))).toBe(true);
    expect(blocks.map(text)).toEqual(["Id Regra R1 um", "R2 dois", "R3 três"]);
    expect([...blocks[0]!.children].map((c) => c.tagName)).toEqual(["H2", "H3", "TABLE"]);
    // A table with no heading before it too.
    expect([...plain.children].map(text)).toEqual(["a x", "y"]);
    expect(box.querySelector("style")?.textContent).toMatch(/\.keep \{ break-inside: avoid;/);
  });

  it("the rows keep the column widths of the table they came from", async () => {
    const box = await printed();
    const tables = [...box.querySelectorAll<HTMLElement>(".rows table")];
    expect(tables.map((t) => t.style.width)).toEqual(["100%", "100%", "100%", "50%", "50%"]);
    for (const row of [...box.querySelectorAll<HTMLTableRowElement>(".rows tr")].slice(0, 4)) {
      expect([...row.cells].map((c) => c.style.width)).toEqual(["25%", "75%"]);
    }
    // What was mounted to measure is gone.
    expect(document.body.lastElementChild).toBe(box);
  });

  it("Chromium keeps rows whole by itself and repeats the header: its tables are left alone", async () => {
    const box = await printed(CHROMIUM);
    expect(box.querySelectorAll("table")).toHaveLength(2);
    expect(box.querySelector(".rows")).toBeNull();
    expect(cutsRows(CHROMIUM)).toBe(false);
    expect(cutsRows(WEBKIT)).toBe(true);
  });
});
