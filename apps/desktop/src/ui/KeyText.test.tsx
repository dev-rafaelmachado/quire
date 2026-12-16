// @vitest-environment jsdom
// The arrows of a shortcut (AJU-04): the embedded fonts are latin subsets without ← and →, so as
// characters those came from a system font, small and stuck to the "+".
import { act, cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { TooltipLayer, useTooltip } from "./Tooltip";

afterEach(() => {
  act(() => useTooltip.setState({ tip: null }));
  cleanup();
});

function tooltip(text: string): HTMLElement {
  render(<TooltipLayer />);
  act(() => useTooltip.setState({ tip: { text, rect: { top: 0, bottom: 20, left: 0, width: 20 } } }));
  return document.querySelector("[data-tooltip]") as HTMLElement;
}

describe("arrows in a tooltip (AJU-04)", () => {
  it.each([
    ["Voltar (Alt+←)", "ArrowLeft", "←"],
    ["Avançar (Alt+→)", "ArrowRight", "→"],
  ])("%s draws the arrow as an icon, apart from the plus", (text, name, arrow) => {
    const tip = tooltip(text);
    // The sentence is whole; only the arrow, out of the font's set, is not drawn as a character.
    expect(tip.textContent).toBe(text);
    const icons = [...tip.querySelectorAll<SVGElement>("svg[data-key-icon]")];
    expect(icons.map((i) => i.dataset.keyIcon)).toEqual([name]);
    expect(icons[0]?.getAttribute("aria-hidden")).toBe("true");
    expect(tip.querySelector(".sr-only")?.textContent).toBe(arrow);
    // Nothing pulls it over its neighbours.
    expect(icons[0]?.getAttribute("class")).not.toMatch(/(^|\s)-m/);
  });

  it("leaves a text without arrows as it is", () => {
    const tip = tooltip("Ocultar painel (Ctrl+Shift+B)");
    expect(tip.innerHTML).toBe("Ocultar painel (Ctrl+Shift+B)");
  });
});
