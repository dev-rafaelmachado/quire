import { describe, expect, it } from "vitest";
import { breakFieldLines, stripHeader } from "./header";

describe("stripHeader", () => {
  it("removes the field block after the title", () => {
    const md = "# ACME-1 — T\n\n**Status:** ok\n**Issue:** [A](u)\n\n## Problema\n**Not:** header\n";
    expect(stripHeader(md)).toBe("# ACME-1 — T\n\n\n## Problema\n**Not:** header\n");
  });

  it("accepts the colon outside the bold and leaves other files intact", () => {
    expect(stripHeader("**Spec**: `x`\ntext")).toBe("text");
    expect(stripHeader("# T\n\nJust prose.\n")).toBe("# T\n\nJust prose.\n");
  });
});

describe("breakFieldLines (RL-19)", () => {
  it("breaks consecutive leading field lines and keeps the line count", () => {
    const md = "# T\n\n**Repositório:** `quire`\n**Data:** 2026-11-16\n**Status:** aprovada\n\n## Fontes\n**A:** x\n**B:** y\n";
    const out = breakFieldLines(md);
    expect(out).toBe("# T\n\n**Repositório:** `quire`\\\n**Data:** 2026-11-16\\\n**Status:** aprovada\n\n## Fontes\n**A:** x\n**B:** y\n");
    expect(out.split("\n")).toHaveLength(md.split("\n").length);
  });

  it("leaves a lone field, prose, fences and already broken lines alone", () => {
    expect(breakFieldLines("**Só:** um\n\nTexto **Não:** campo\n**X:** y\n")).toBe("**Só:** um\n\nTexto **Não:** campo\n**X:** y\n");
    const fenced = "```\n**A:** 1\n**B:** 2\n```\n";
    expect(breakFieldLines(fenced)).toBe(fenced);
    expect(breakFieldLines("**A:** 1  \n**B:** 2")).toBe("**A:** 1  \n**B:** 2");
  });
});
