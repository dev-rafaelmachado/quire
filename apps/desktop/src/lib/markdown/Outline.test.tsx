// @vitest-environment jsdom
// "Neste arquivo" (VIW-05) as one Tab stop with arrow keys (KBD-01, T29).
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Outline } from "./Outline";
import type { OutlineEntry } from "./pipeline";

afterEach(cleanup);

const ENTRIES: OutlineEntry[] = [
  { id: "problema", depth: 2, title: "Problema" },
  { id: "solucao", depth: 2, title: "Solução" },
  { id: "detalhes", depth: 3, title: "Detalhes" },
  { id: "riscos", depth: 2, title: "Riscos" },
];

function Harness({ onNavigate }: { onNavigate: (id: string) => void }) {
  const [active, setActive] = useState<string | null>("solucao");
  return (
    <>
      <button type="button">antes</button>
      <Outline
        entries={ENTRIES}
        active={active}
        onNavigate={(id) => {
          onNavigate(id);
          setActive(id);
        }}
      />
      <button type="button">depois</button>
    </>
  );
}

const items = () => screen.getAllByRole("button").filter((b) => ENTRIES.some((e) => e.title === b.textContent));
const stops = () => items().filter((b) => b.tabIndex === 0);
const key = (k: string) => fireEvent.keyDown(document.activeElement as Element, { key: k });

describe("Outline roving focus (T29)", () => {
  it("has a single Tab stop, on the visible heading", () => {
    render(<Harness onNavigate={() => undefined} />);
    expect(items()).toHaveLength(4);
    expect(stops().map((b) => b.textContent)).toEqual(["Solução"]);
    expect(screen.getByRole("button", { name: "Solução" }).getAttribute("aria-current")).toBe("location");
  });

  it("with nothing visible yet, the stop is the first heading", () => {
    render(<Outline entries={ENTRIES} active={null} onNavigate={() => undefined} />);
    expect(stops().map((b) => b.textContent)).toEqual(["Problema"]);
  });

  it("↑/↓, Home and End move the focus without navigating; Enter (click) goes to the heading", () => {
    const onNavigate = vi.fn();
    render(<Harness onNavigate={onNavigate} />);
    screen.getByRole("button", { name: "Solução" }).focus();
    key("ArrowDown");
    expect(document.activeElement?.textContent).toBe("Detalhes");
    key("ArrowDown");
    expect(document.activeElement?.textContent).toBe("Riscos");
    key("Home");
    expect(document.activeElement?.textContent).toBe("Problema");
    key("End");
    expect(document.activeElement?.textContent).toBe("Riscos");
    key("ArrowUp");
    expect(document.activeElement?.textContent).toBe("Detalhes");
    expect(onNavigate).not.toHaveBeenCalled();
    // The stop follows the focus, so Tab out and back returns here.
    expect(stops().map((b) => b.textContent)).toEqual(["Detalhes"]);
    fireEvent.click(document.activeElement as Element);
    expect(onNavigate).toHaveBeenCalledWith("detalhes");
    expect(stops().map((b) => b.textContent)).toEqual(["Detalhes"]);
  });

  it("once the focus leaves the list, entering again lands on the highlighted heading, not the last visited (T23)", () => {
    render(<Harness onNavigate={() => undefined} />);
    screen.getByRole("button", { name: "Solução" }).focus();
    key("End");
    expect(document.activeElement?.textContent).toBe("Riscos");
    // Tab out (a closed panel gives the focus back to its opener the same way).
    fireEvent.blur(document.activeElement as Element, { relatedTarget: screen.getByRole("button", { name: "depois" }) });
    screen.getByRole("button", { name: "depois" }).focus();
    expect(stops().map((b) => b.textContent)).toEqual(["Solução"]);
  });

  it("in the panel over the content, the ✕ and back keeps the place; closing it forgets it (T23)", () => {
    function Panel({ open }: { open: boolean }) {
      return (
        <>
          <button type="button">abrir</button>
          <div role={open ? "dialog" : undefined} hidden={!open}>
            <button type="button">Fechar painel</button>
            <Outline entries={ENTRIES} active="solucao" onNavigate={() => undefined} />
          </div>
        </>
      );
    }
    const { rerender } = render(<Panel open />);
    screen.getByRole("button", { name: "Solução" }).focus();
    key("End");
    const close = screen.getByRole("button", { name: "Fechar painel" });
    fireEvent.blur(document.activeElement as Element, { relatedTarget: close });
    close.focus();
    expect(stops().map((b) => b.textContent)).toEqual(["Riscos"]);
    // Back from the ✕, then the panel closes and the focus goes back to its opener.
    screen.getByRole("button", { name: "Riscos" }).focus();
    rerender(<Panel open={false} />);
    const opener = screen.getByRole("button", { name: "abrir" });
    fireEvent.blur(screen.getByRole("button", { name: "Riscos", hidden: true }), { relatedTarget: opener });
    opener.focus();
    rerender(<Panel open />);
    expect(stops().map((b) => b.textContent)).toEqual(["Solução"]);
  });
});
