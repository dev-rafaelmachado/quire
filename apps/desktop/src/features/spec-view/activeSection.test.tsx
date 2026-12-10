// @vitest-environment jsdom
import { cleanup, render } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { pickActive, useActiveSection } from "./activeSection";

const outline = [{ id: "fontes" }, { id: "problema" }, { id: "objetivos" }];

describe("pickActive (VIW-05, DEB-14)", () => {
  const box = (id: string, top: number, visible = true) => ({ id, top, visible });

  it("highlights the first section at the top of the file", () => {
    expect(pickActive([box("titulo", 10), box("fontes", 120), box("problema", 400)], ["fontes", "problema"], 24)).toBe("fontes");
  });

  it("highlights the last outline heading that passed the line", () => {
    expect(pickActive([box("fontes", -500), box("problema", -20), box("objetivos", 300)], ["fontes", "problema", "objetivos"], 24)).toBe("problema");
  });

  it("ignores headings outside the outline and hidden ones", () => {
    // The h1 passed the line but is not in the outline; "problema" sits in a collapsed section.
    expect(pickActive([box("titulo", 0), box("problema", 0, false), box("objetivos", 300)], ["problema", "objetivos"], 24)).toBe("objetivos");
  });

  it("returns null without an outline", () => {
    expect(pickActive([box("titulo", 0)], [], 24)).toBeNull();
  });
});

describe("useActiveSection", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  function Probe({ onChange }: { onChange: (id: string | null) => void }) {
    const ref = useRef<HTMLDivElement>(null);
    useActiveSection(ref, outline, onChange, []);
    return (
      <div ref={ref} data-testid="scroller">
        <h1 className="md-heading" id="titulo">Título</h1>
        <h2 className="md-heading" id="fontes">Fontes</h2>
        <h2 className="md-heading" id="problema">Problema</h2>
        <h2 className="md-heading" id="objetivos">Objetivos</h2>
      </div>
    );
  }

  function layout(tops: Record<string, number>) {
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const top = this.id in tops ? (tops[this.id] ?? 0) : 0;
      return { top, bottom: top + 20, left: 0, right: 0, width: 0, height: 20, x: 0, y: top, toJSON: () => ({}) } as DOMRect;
    });
    vi.spyOn(Element.prototype, "getClientRects").mockImplementation(() => [{}] as unknown as DOMRectList);
  }

  it("measures on the first render with the scroll position restored mid-file", () => {
    layout({ titulo: -900, fontes: -700, problema: -40, objetivos: 500 });
    const onChange = vi.fn();
    render(<Probe onChange={onChange} />);
    expect(onChange).toHaveBeenLastCalledWith("problema");
  });

  it("highlights the first section with the scroll at the top", () => {
    layout({ titulo: 16, fontes: 90, problema: 400, objetivos: 900 });
    const onChange = vi.fn();
    render(<Probe onChange={onChange} />);
    expect(onChange).toHaveBeenLastCalledWith("fontes");
  });
});
