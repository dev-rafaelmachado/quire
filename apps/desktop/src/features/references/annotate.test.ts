import type { Element, Root } from "hast";
import { describe, expect, it } from "vitest";
import type { ResolvedRef, RefTarget } from "../../lib/ipc";
import { toHast } from "../../lib/markdown/pipeline";
import { annotateRoot, isPathKey, usesByKey } from "./annotate";

function target(kind: RefTarget["kind"], extra: Partial<RefTarget> = {}): RefTarget {
  return { kind, lines: [], specs: [], path: null, specFile: null, anchor: null, broken: null, fileLines: null, ...extra };
}
function ref(key: string, kind: RefTarget["kind"], extra: Partial<ResolvedRef> = {}, t: Partial<RefTarget> = {}): ResolvedRef {
  return { key, definition: false, line: 1, col: 0, target: target(kind, t), ...extra };
}

/** Every element of a tree, depth first. */
function elements(node: Root | Element): Element[] {
  return node.children.flatMap((c) => (c.type === "element" ? [c, ...elements(c)] : []));
}

describe("annotate (REF-04, REF-08)", () => {
  const md = [
    "# Spec",
    "",
    "1. QUANDO a ENTÃO b. <!-- TOK-01 -->",
    "2. QUANDO c ENTÃO d.",
    "",
    "Cita TOK-01, AD-009, TD-12 e `src/a.rs:3`; TOK-012 não.",
    "",
    "```",
    "TOK-01 em código",
    "```",
  ].join("\n");
  const refs = [
    ref("TOK-01", "requirement", { definition: true, line: 3 }, { lines: [3] }),
    ref("TOK-01", "requirement", { line: 6 }, { lines: [3] }),
    ref("AD-009", "broken", { line: 6 }, { broken: "missing_definition" }),
    ref("TD-12", "text", { line: 6 }),
    ref("src/a.rs:3", "file", { line: 6 }, { path: "src/a.rs", lines: [3] }),
  ];

  it("marks resolved and broken references, never plain text tokens or code", () => {
    const root = annotateRoot(toHast(md), refs);
    const marked = elements(root).filter((e) => e.tagName === "span" && "dataRef" in e.properties);
    expect(marked.map((e) => e.properties["dataRef"])).toEqual(["TOK-01", "AD-009", "src/a.rs:3"]);
    // The inline code citation is wrapped whole.
    expect(marked[2]?.children[0]).toMatchObject({ type: "element", tagName: "code" });
    // TOK-012 is another word; the code block keeps its text.
    const pre = elements(root).find((e) => e.tagName === "pre");
    expect(pre && elements(pre).some((e) => "dataRef" in e.properties)).toBe(false);
  });

  it("puts the id chip on the line of the definition", () => {
    const root = annotateRoot(toHast(md), refs);
    const chip = elements(root).find((e) => "dataDef" in e.properties);
    expect(chip?.properties["dataDef"]).toBe("TOK-01");
    const li = elements(root).find((e) => e.tagName === "li" && elements(e).includes(chip as Element));
    expect(li?.properties["dataSrc"]).toBe(3);
  });

  it("never gives a void element a chip, even when a definition's line is a rule (React #137)", () => {
    const root = annotateRoot(toHast(["# Tarefas", "", "Texto.", "", "---", "", "Mais."].join("\n")), [ref("TOK-01", "requirement", { definition: true, line: 5 }, { lines: [5] })]);
    const hr = elements(root).find((e) => e.tagName === "hr");
    expect(hr?.properties["dataSrc"]).toBe(5);
    expect(hr?.children).toEqual([]);
  });

  it("keys", () => {
    expect(isPathKey("src/a.rs:3")).toBe(true);
    expect(isPathKey("TOK-01")).toBe(false);
    expect([...usesByKey(refs).keys()]).toEqual(["TOK-01", "AD-009", "src/a.rs:3"]);
  });
});
