// @vitest-environment jsdom
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { ChipList } from "../../ui/ChipList";
import { NoteBadge } from "./state";
import { tipOf } from "../../ui/tooltip.testing";

afterEach(cleanup);

const SRC = join(__dirname, "..", "..");

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return name === "spike" || name === "i18n" ? [] : files(path);
    return /\.tsx?$/.test(name) && !/\.test\.tsx?$/.test(name) && !path.endsWith("bindings.ts") ? [path] : [];
  });
}

describe("state of notes and status (STA-12, STA-16)", () => {
  it("tones a note by the category the core gave it and keeps the original text", () => {
    const cases = [
      ["blocked", "bloqueada", "bg-warn-bg"],
      ["review", "espera pessoa", "bg-acc-bg"],
      ["ci", "espera máquina", "bg-raise"],
      ["other", "informativa", "bg-raise"],
    ] as const;
    for (const [category, label, tone] of cases) {
      const note = `Nota sintética ${category}`;
      render(<NoteBadge note={note} category={category} />);
      const text = screen.getByText(note);
      expect(text.closest("span.inline-flex")?.className).toContain(tone);
      expect(tipOf(text)).toBe(`${label}: ${note}`);
      expect(screen.getByText(`Nota (${label}):`)).toBeTruthy();
      cleanup();
    }
  });

  it("no interface file reads status or note words with its own pattern", () => {
    const own = /\/[^/\n]*(conclu|aprovad|bloque|revis|aguard)[^/\n]*\/[gimsuy]*\.(test|exec)\(/i;
    const offenders = files(SRC).filter((f) => own.test(readFileSync(f, "utf8")));
    expect(offenders).toEqual([]);
  });
});

describe("review note against requirement chip (ERR-02 exception)", () => {
  it("both are blue, and differ by icon and word", () => {
    render(
      <>
        <NoteBadge note="aguardando revisão do autor" category="review" />
        <ChipList items={["TOK-01"]} label="Requisitos: TOK-01" />
      </>,
    );
    const note = screen.getByText("aguardando revisão do autor").closest("span.inline-flex");
    const req = screen.getAllByText("TOK-01")[0]?.closest("span.inline-flex");
    expect(note?.className).toContain("bg-acc-bg");
    expect(req?.className).toContain("bg-acc-bg");
    expect(note?.querySelector("svg")).toBeTruthy();
    expect(req?.querySelector("svg")).toBeNull();
  });
});
