// @vitest-environment jsdom
import { cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const openExternal = vi.fn(async (_url: string) => null);
vi.mock("../ipc", () => ({ commands: { openExternal: (url: string) => openExternal(url) } }));

const { InlineMd, parseInline, stripMd } = await import("./InlineMd");

afterEach(cleanup);

describe("parseInline (RL-04)", () => {
  it("reads bold, italic, code and links", () => {
    expect(parseInline("Consolidar · **após a compra**")).toEqual([
      { kind: "text", text: "Consolidar · " },
      { kind: "strong", children: [{ kind: "text", text: "após a compra" }] },
    ]);
    expect(parseInline("_a_ *b* `c` [d](https://x.example)")).toEqual([
      { kind: "em", children: [{ kind: "text", text: "a" }] },
      { kind: "text", text: " " },
      { kind: "em", children: [{ kind: "text", text: "b" }] },
      { kind: "text", text: " " },
      { kind: "code", text: "c" },
      { kind: "text", text: " " },
      { kind: "link", href: "https://x.example", children: [{ kind: "text", text: "d" }] },
    ]);
  });

  it("keeps code literal and drops HTML comments", () => {
    expect(parseInline("`**x**` <!-- REF-01 -->fim")).toEqual([
      { kind: "code", text: "**x**" },
      { kind: "text", text: " fim" },
    ]);
  });

  it("leaves what is not emphasis as text", () => {
    for (const s of ["*.md e *.ts", "2 * 3 * 4", "snake_case_name", "só ** solto", "a__b__c"]) {
      expect(parseInline(s)).toEqual([{ kind: "text", text: s }]);
    }
  });
});

describe("InlineMd", () => {
  it("renders marks as elements, never as raw asterisks or HTML", () => {
    const { container } = render(<InlineMd text={"**Bloco 1** em `2026` <b>x</b>"} />);
    expect(container.querySelector("strong")?.textContent).toBe("Bloco 1");
    expect(container.querySelector("code")?.textContent).toBe("2026");
    expect(container.querySelector("b")).toBeNull();
    expect(container.textContent).toBe("Bloco 1 em 2026 <b>x</b>");
  });

  it("opens http links outside and keeps other links and the plain mode as text", () => {
    const { container, rerender } = render(<InlineMd text="[doc](https://x.example/a) e [local](javascript:alert(1))" />);
    const links = container.querySelectorAll("a");
    expect(links).toHaveLength(1);
    fireEvent.click(links[0] as HTMLAnchorElement);
    expect(openExternal).toHaveBeenCalledWith("https://x.example/a");
    rerender(<InlineMd plain text="[doc](https://x.example/a)" />);
    expect(container.querySelector("a")).toBeNull();
    expect(container.textContent).toBe("doc");
  });
});

describe("stripMd (RL-04)", () => {
  it("removes marks from search and reference snippets", () => {
    expect(stripMd("**Depende de**: T3 · `quire lint`")).toBe("Depende de: T3 · quire lint");
    expect(stripMd("- critério <!-- \u0002REF-01\u0003 -->")).toBe("- critério \u0002REF-01\u0003");
    expect(stripMd("**Requirement**: REF-01, [link](https://x.example)")).toBe("Requirement: REF-01, link");
    // A snippet that cuts a pair in half.
    expect(stripMd("ção** e *ênfase*")).toBe("ção e ênfase");
    expect(stripMd("*.md e *.ts")).toBe("*.md e *.ts");
  });
});
