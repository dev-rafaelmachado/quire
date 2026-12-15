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
    // In this score alone, initials beat an in-word run; `rank` puts the run first (AJU-05).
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

  it("what holds the term in one stretch comes before loose letters at word starts (AJU-05)", () => {
    const first = (query: string, ...texts: string[]) =>
      texts
        .map((text) => ({ text, s: rank(query, { fields: [{ text, weight: 1 }] }) ?? -Infinity }))
        .sort((a, b) => b.s - a.s)[0]?.text;
    expect(first("tema", "Tokens em massa atualizados", "Trocar o tema")).toBe("Trocar o tema");
    expect(first("erro", "Exportar relatório por região, ordenado", "Mostrar o erro")).toBe("Mostrar o erro");
    // In the middle of a word, and in a long text, too.
    expect(first("ede", "Editar documento externo", "Redefinir")).toBe("Redefinir");
    expect(first("taxa", "Testar a xícara azul", "Revisão geral dos valores de cada cliente e do limite de taxa")).toBe("Revisão geral dos valores de cada cliente e do limite de taxa");
    // Case, accents and the separators between words do not matter.
    expect(first("ACAO", "Abrir conta avulsa online", "Nova ação")).toBe("Nova ação");
    expect(first("acme 17", "Abrir conta, medir etapa 1 de 7", "Ver ACME-170")).toBe("Ver ACME-170");
    // Between two that hold it, a word start still wins.
    expect(first("tec", "Arquitetec", "Atalhos de teclado")).toBe("Atalhos de teclado");
  });

  it("loose letters in the issue key do not pass a title that holds the term (AJU-05)", () => {
    const byKey = { fields: [{ text: "T-E-M-A", weight: 2 }, { text: "Estornos", weight: 1 }] };
    const byTitle = { fields: [{ text: "BILL-40", weight: 2 }, { text: "Limites do tema", weight: 1 }] };
    expect(rank("tema", byTitle) ?? 0).toBeGreaterThan(rank("tema", byKey) ?? 0);
    // With the term in both, the key counts more, as before.
    const key = { fields: [{ text: "ACME-170", weight: 2 }] };
    const title = { fields: [{ text: "Acme 170", weight: 1 }] };
    expect(rank("acme-170", key) ?? 0).toBeGreaterThan(rank("acme-170", title) ?? 0);
  });
});
