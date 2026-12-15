// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TabBoundary } from "./TabBoundary";

vi.mock("../../lib/markdown/highlight", () => ({ highlight: async () => null, cachedHighlight: () => undefined, canHighlight: () => false }));

let broken = true;
function Body() {
  if (broken) throw new Error("hr is a void element tag");
  return <p>conteúdo</p>;
}

afterEach(cleanup);

describe("a render error stays in its tab", () => {
  it("shows the failure, the file as text and a reload; the rest of the window stays up", () => {
    const spy = vi.spyOn(console, "error").mockImplementation(() => undefined);
    broken = true;
    const onReload = vi.fn();
    const { rerender } = render(
      <div>
        <nav>abas</nav>
        <TabBoundary resetKey="a" name="tasks.md" text={"# Tarefas\n\n---\n"} onReload={onReload}>
          <Body />
        </TabBoundary>
      </div>,
    );
    expect(screen.getByText("abas")).toBeTruthy();
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toContain("Esta aba não pôde ser mostrada");
    expect(alert.textContent).toContain("tasks.md");
    // Not hidden: the console has the error.
    expect(spy.mock.calls.some((c) => c.some((a) => a instanceof Error && a.message.includes("void element")))).toBe(true);

    fireEvent.click(screen.getByRole("button", { name: "Abrir como texto" }));
    expect(screen.getByText(/# Tarefas/)).toBeTruthy();

    broken = false;
    fireEvent.click(screen.getByRole("button", { name: "Recarregar" }));
    expect(onReload).toHaveBeenCalled();
    expect(screen.getByText("conteúdo")).toBeTruthy();

    // Another tab starts clean.
    broken = true;
    rerender(
      <TabBoundary resetKey="b" name="spec.md" text={null}>
        <Body />
      </TabBoundary>,
    );
    expect(screen.queryByRole("button", { name: "Abrir como texto" })).toBeNull();
    spy.mockRestore();
  });

  // AJU-03: the same card as the app's other states of a tab, in the tab and in a side panel.
  describe("looks like the rest of the app (AJU-03)", () => {
    const crash = (props: { compact?: boolean; inColumn?: boolean }) => {
      const spy = vi.spyOn(console, "error").mockImplementation(() => undefined);
      broken = true;
      const { container } = render(
        <TabBoundary resetKey="a" name="spec.md" text="# Estornos" {...props}>
          <Body />
        </TabBoundary>,
      );
      spy.mockRestore();
      return container;
    };

    it.each([
      ["tab", {}],
      ["side panel", { compact: true }],
    ])("the %s folds the technical text away, apart from the message", (_, props) => {
      crash(props);
      const alert = screen.getByRole("alert");
      const detail = alert.querySelector("details") as HTMLDetailsElement;
      expect(detail.open).toBe(false);
      expect(detail.textContent).toContain("hr is a void element tag");
      // A block of its own: `details` is not valid inside a paragraph.
      expect(detail.closest("p")).toBeNull();
    });

    it("the tone is on the icon, and the title is in the text colour", () => {
      crash({});
      const title = screen.getByRole("heading", { name: "Esta aba não pôde ser mostrada" });
      expect(title.className).not.toMatch(/text-(warn|err)/);
      expect(title.querySelector("svg")?.getAttribute("class")).toContain("text-warn");
      expect(screen.getByRole("alert").className).toContain("bg-panel");
    });

    it("adds no margins where the reading column has them", () => {
      expect(crash({}).querySelector(".px-10")).toBeTruthy();
      cleanup();
      const inside = crash({ inColumn: true });
      expect(inside.querySelector(".px-10")).toBeNull();
      fireEvent.click(screen.getByRole("button", { name: "Abrir como texto" }));
      expect(inside.querySelector(".px-10")).toBeNull();
    });
  });
});
