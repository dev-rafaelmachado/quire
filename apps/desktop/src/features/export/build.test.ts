// T19 (EXP-01..EXP-03, EXP-08): the HTML export, built from the fixtures copied to a temporary
// folder of known path. The leak test: what the export carries has no path of this machine.
import { cpSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir, userInfo } from "node:os";
import { join, resolve } from "node:path";
import { afterAll, describe, expect, it } from "vitest";
import { buildExport, type ExportDeps, type ExportMeta, type OmittedImage, sanitizeSvg, sizeSvg } from "./build";

const REPO = resolve(__dirname, "../../../../..");
const TEMPLATE = join(REPO, "fixtures/templates/acme_gateway/.specs/features/acme-142-service-tokens");
const tmp = mkdtempSync(join(tmpdir(), "quire-export-"));
const SPEC_DIR = join(tmp, "acme_gateway/.specs/features/acme-142-service-tokens");
cpSync(TEMPLATE, SPEC_DIR, { recursive: true });
afterAll(() => rmSync(tmp, { recursive: true, force: true }));

const meta: ExportMeta = {
  title: "ACME-142 — Tokens de serviço",
  key: "ACME-142",
  project: "acme_gateway",
  date: "18/11/2026",
  lang: "pt-BR",
  labels: {
    exportedOn: "Exportado em",
    contents: "Arquivos",
    image: "imagem",
    diagramError: "Diagrama inválido",
    imageOmitted: "imagem omitida",
    reason: { outside: "fora da worktree", broken: "link quebrado" },
  },
};

/** A Mermaid stand-in that tries every trick the sanitizer must remove. */
const deps: ExportDeps = {
  mermaid: async (code) =>
    `<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><style>@import url(https://evil.example/x.css); .a{fill:url(#grad)} .b{background:url(https://evil.example/i.png)}</style><script>alert(2)</script><a href="https://evil.example">x</a><text>${code.length}</text></svg>`,
  highlight: async (code) => ({
    type: "element",
    tagName: "pre",
    properties: { className: ["shiki"], style: "background-color:#fff", dataLine: 3 },
    children: [{ type: "element", tagName: "code", properties: {}, children: [{ type: "text", value: code }] }],
  }),
  image: async (name) => (name === "diagrama.png" ? "data:image/png;base64,iVBORw0KGgo=" : null),
};

function mdFiles(dir: string) {
  return readdirSync(dir)
    .filter((n) => n.endsWith(".md"))
    .sort()
    .map((name) => ({ name, text: readFileSync(join(dir, name), "utf8") }));
}

describe("HTML export", () => {
  it("carries no path, user or home of this machine (EXP-02)", async () => {
    const html = await buildExport(mdFiles(SPEC_DIR), meta, deps);
    const forbidden = [tmp, SPEC_DIR, homedir(), REPO, process.cwd()];
    const user = userInfo().username;
    for (const f of forbidden) {
      expect(html.includes(f), f).toBe(false);
      expect(html.includes(f.replace(/\//g, "\\")), f).toBe(false);
    }
    if (user.length >= 3) expect(new RegExp(`\\b${user}\\b`).test(html)).toBe(false);
    expect(html).toContain("<title>ACME-142 — Tokens de serviço</title>");
    expect(html).toContain("ACME-142 · acme_gateway · Exportado em 18/11/2026");
  });

  it("has no script, handler, remote resource or external import (EXP-01)", async () => {
    const files = [
      ...mdFiles(SPEC_DIR),
      {
        name: "extra.md",
        text: [
          "# Extra",
          "",
          "<script>alert(1)</script>",
          "",
          '<img src="x" onerror="alert(1)">',
          "",
          "![remota](https://cdn.example/a.png) ![local](./diagrama.png) ![fora](../outra/b.png)",
          "",
          "```mermaid",
          "graph TD; A-->B",
          "```",
          "",
          "```rust",
          "fn main() {}",
          "```",
          "",
        ].join("\n"),
      },
    ];
    const html = await buildExport(files, meta, deps);
    expect(html).not.toMatch(/<script/i);
    expect(html).not.toMatch(/\son[a-z]+\s*=/i);
    expect(html).not.toMatch(/@import/i);
    expect(html).not.toMatch(/url\(\s*['"]?(?!#)/i);
    expect(html).not.toMatch(/\sdata-(line|src)=/);
    // Every src is embedded; every href is internal or an http(s) link of the content.
    const srcs = [...html.matchAll(/\ssrc="([^"]*)"/g)].map((m) => m[1]);
    expect(srcs).toEqual(["data:image/png;base64,iVBORw0KGgo="]);
    const hrefs = [...html.matchAll(/\shref="([^"]*)"/g)].map((m) => m[1] ?? "");
    const remote = hrefs.filter((h) => !h.startsWith("#"));
    expect(remote.every((h) => h === "https://tracker.example/browse/ACME-142"), remote.join(" ")).toBe(true);
    expect(html).toContain("[imagem: remota (a.png)]");
    expect(html).toContain("[imagem: fora (b.png)]");
    expect(html).toContain('<figure class="mermaid"><svg');
    expect(html).toContain('class="shiki"');
  });

  it("leaves external and broken images out with the reason and lists them (SCU-03, SCU-04)", async () => {
    const asked: string[] = [];
    const withLinks: ExportDeps = {
      ...deps,
      image: async (name) => {
        asked.push(name);
        if (name === "diagrama-externo.png") return { omitted: "outside" };
        if (name === "imagem-quebrada.png") return { omitted: "broken" };
        return deps.image(name);
      },
    };
    const omitted: OmittedImage[] = [];
    const html = await buildExport(
      [
        { name: "spec.md", text: "# Spec\n\n![Fluxo](diagrama-externo.png)\n\n![](imagem-quebrada.png)\n\n![Interno](diagrama.png)\n\n![Fluxo](diagrama-externo.png)\n" },
        { name: "design.md", text: "# Design\n\n![Fluxo](diagrama-externo.png)\n" },
      ],
      meta,
      withLinks,
      omitted,
    );
    expect(html).toContain("[imagem omitida: Fluxo (diagrama-externo.png) — fora da worktree]");
    expect(html).toContain("[imagem omitida: imagem-quebrada.png — link quebrado]");
    expect(html).toContain('src="data:image/png;base64,iVBORw0KGgo="');
    expect(omitted).toEqual([
      { file: "spec.md", image: "diagrama-externo.png", reason: "outside" },
      { file: "spec.md", image: "imagem-quebrada.png", reason: "broken" },
      { file: "design.md", image: "diagrama-externo.png", reason: "outside" },
    ]);
    expect(asked).toContain("diagrama-externo.png");
  });

  it("rewrites links: exported files become anchors, others the file name, http stays (EXP-03)", async () => {
    const html = await buildExport(
      [
        { name: "spec.md", text: "# Spec\n\n## Histórias\n\nVeja [o design](design.md#decisoes), [a seção](#historias), [notas](./notes.md), [código](../../src/catalog.rs), [site](https://example.org/x) e [mail](mailto:a@b.c).\n" },
        { name: "design.md", text: "# Design\n\n## Decisões\n\nTexto.\n" },
      ],
      meta,
      deps,
    );
    expect(html).toContain('<a href="#design-md--decisoes">o design</a>');
    expect(html).toContain('<a href="#spec-md--historias">a seção</a>');
    expect(html).toContain('<h2 id="design-md--decisoes">Decisões</h2>');
    expect(html).toContain('<span class="file-ref">notas (notes.md)</span>');
    expect(html).toContain('<span class="file-ref">código (catalog.rs)</span>');
    expect(html).not.toContain("../../src");
    expect(html).toContain('<a href="https://example.org/x" rel="noopener noreferrer">site</a>');
    expect(html).toContain('<span class="file-ref">mail</span>');
    // Two files: a table of contents, and each file in its own section.
    expect(html).toContain('<nav aria-label="Arquivos"><a href="#spec-md">spec.md</a><a href="#design-md">design.md</a></nav>');
    expect(html).toContain('<section class="file" id="design-md">');
  });

  it("keeps a run of headings with the block after the last one, and table rows whole (T20)", async () => {
    const text = "## Components\n\n### Parser\n\nTexto do parser.\n\n## Tabela\n\n| a | b |\n| - | - |\n| 1 | 2 |\n";
    const html = await buildExport([{ name: "design.md", text }], meta, deps);
    const keeps = [...html.matchAll(/<div class="keep">([\s\S]*?)<\/div>/g)].map((m) => m[1] ?? "");
    // The h2 does not stay alone at the foot of a page: it travels with the h3 and its text.
    expect(keeps[0]).toMatch(/<h2[^>]*>Components<\/h2>\s*<h3[^>]*>Parser<\/h3>\s*<p>Texto do parser.<\/p>/);
    expect(keeps[1]).toMatch(/<h2[^>]*>Tabela<\/h2>\s*<table>/);
    expect(html).toContain("tr { break-inside: avoid; page-break-inside: avoid; }");
  });

  it("removes what could run or reach out from a diagram", () => {
    const svg = sanitizeSvg('<svg onload="x()"><style>@import url("//a.b/c.css"); .k{fill:url(#g)}</style><a xlink:href="https://a.b">l</a><script>1</script></svg>');
    expect(svg).toBe('<svg><style> .k{fill:url(#g)}</style><a>l</a></svg>');
  });

  it("gives a diagram its size from the viewBox", () => {
    const svg = '<svg id="m" width="100%" xmlns="http://www.w3.org/2000/svg" style="max-width: 236.4px;" viewBox="0 0 236.3671875 567"><g/></svg>';
    expect(sizeSvg(svg)).toBe('<svg width="237" height="567" id="m" xmlns="http://www.w3.org/2000/svg" style="max-width: 236.4px;" viewBox="0 0 236.3671875 567"><g/></svg>');
    expect(sizeSvg("<svg><g/></svg>")).toBe("<svg><g/></svg>");
  });

  // T30 (EXP-02): the serializer writes `&` as `&#x26;`, so the HTML never holds a root like
  // `/srv/Equipe & Produto` literally, though the reader sees it whole. This export of the real
  // builder is kept as a file; `export_view.rs` checks that `export_check` finds the root in it.
  it("keeps a synthetic export with an escaped root for the leak check (T30)", async () => {
    const root = "/srv/Equipe & Produto";
    const html = await buildExport(
      [
        {
          name: "spec.md",
          text: [
            "# Spec sintética",
            "",
            `Raiz do repositório: ${root}/.specs`,
            "",
            "Trecho com formatação: /srv/Equipe & **Produto**/docs",
            "",
            "Abra o [painel](https://intranet.example/abrir?raiz=/srv/Equipe%20%26%20Produto).",
            "",
            "```sh",
            `cd "${root}"`,
            "```",
            "",
          ].join("\n"),
        },
      ],
      meta,
      deps,
    );
    expect(html).not.toContain(root);
    expect(html).toContain("/srv/Equipe &#x26; Produto");
    const snap = join(__dirname, "leak-export.snapshot.html");
    if (process.env.QUIRE_UPDATE_SNAPSHOTS) writeFileSync(snap, html);
    expect(html).toBe(readFileSync(snap, "utf8").replace(/\r\n/g, "\n"));
  });
});
