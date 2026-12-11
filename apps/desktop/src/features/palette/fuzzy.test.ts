import { describe, expect, it } from "vitest";
import { fuzzyScore, rank } from "./fuzzy";

describe("palette matching (TD-17)", () => {
  it("matches a subsequence, ignoring case and accents", () => {
    expect(fuzzyScore("acm142", "ACME-142 — Tokens")).not.toBeNull();
    expect(fuzzyScore("integ", "Integrações")).not.toBeNull();
    expect(fuzzyScore("acao", "Ação")).not.toBeNull();
    expect(fuzzyScore("xyz", "ACME-142")).toBeNull();
    expect(fuzzyScore("241", "ACME-142")).toBeNull();
  });

  it("word starts and runs beat scattered letters", () => {
    const starts = fuzzyScore("tst", "Tokens de serviço teste") ?? 0;
    const run = fuzzyScore("tok", "Tokens") ?? 0;
    const scattered = fuzzyScore("tok", "attack of robots") ?? 0;
    expect(run).toBeGreaterThan(scattered);
    expect(starts).toBeGreaterThan(0);
    // Abbreviation by initials: "lt" finds "Limite de taxa" before "volta".
    expect(fuzzyScore("ldt", "Limite de taxa") ?? 0).toBeGreaterThan(fuzzyScore("ldt", "valid data") ?? 0);
  });

  it("finds a match whenever the query is a subsequence, without jumping to a later word start", () => {
    // Regression: the "t" of "teclado" used to win over the in-word "t" and strand "alhos".
    expect(fuzzyScore("atalhos", "Atalhos de teclado")).not.toBeNull();
    expect(fuzzyScore("teclado", "Atalhos de teclado")).not.toBeNull();
    // Prefix and mid-word subsequences.
    expect(fuzzyScore("ata", "Atalhos de teclado")).not.toBeNull();
    expect(fuzzyScore("alh", "Atalhos de teclado")).not.toBeNull();
    expect(fuzzyScore("thsdcl", "Atalhos de teclado")).not.toBeNull();
    expect(fuzzyScore("ATALHOS DE", "Atalhos de teclado")).not.toBeNull();
    // Not a subsequence (order matters, and every letter must be present).
    expect(fuzzyScore("tecladoa", "Atalhos de teclado")).toBeNull();
    expect(fuzzyScore("atalhosz", "Atalhos de teclado")).toBeNull();
    expect(fuzzyScore("atalhos", "Atalho")).toBeNull();
  });

  it("still ranks the word-start, contiguous alignment above scattered ones", () => {
    // The full contiguous prefix scores as the best possible alignment of the query.
    const prefix = fuzzyScore("atalhos", "Atalhos de teclado") ?? 0;
    const scattered = fuzzyScore("atalhos", "batata colher sombras");
    expect(scattered).not.toBeNull();
    expect(prefix).toBeGreaterThan(scattered ?? 0);
    // Contiguous run at a word start beats the same letters spread inside words.
    expect(fuzzyScore("tec", "Atalhos de teclado") ?? 0).toBeGreaterThan(fuzzyScore("tec", "batata e cebola") ?? 0);
    // Initials beat an in-word run of the same letters.
    expect(fuzzyScore("adt", "Atalhos de teclado") ?? 0).toBeGreaterThan(fuzzyScore("adt", "quadtree") ?? 0);
    // Exact prefix ranks the shortcuts command above one that only contains the letters.
    const items = ["Matar alhos", "Atalhos de teclado", "Batata colher sombras"];
    const ranked = items
      .map((text) => ({ text, s: fuzzyScore("atalhos", text) }))
      .sort((a, b) => (b.s ?? -Infinity) - (a.s ?? -Infinity));
    expect(ranked.every((r) => r.s !== null)).toBe(true);
    expect(ranked[0]?.text).toBe("Atalhos de teclado");
  });

  it("orders items by the best weighted field (issue key counts more)", () => {
    const byKey = { fields: [{ text: "ACME-170", weight: 2 }, { text: "Limite de taxa por cliente", weight: 1 }] };
    const byTitle = { fields: [{ text: "BILL-40", weight: 2 }, { text: "Acme estornos 170", weight: 1 }] };
    expect(rank("acme170", byKey) ?? 0).toBeGreaterThan(rank("acme170", byTitle) ?? 0);
    expect(rank("zzz", byKey)).toBeNull();
    expect(rank("", byKey)).toBe(0);
  });
});
