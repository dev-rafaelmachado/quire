// HIS-07: how two copies are classified file by file.
import { describe, expect, it } from "vitest";
import { changedLines, classify } from "./compare";

describe("classify", () => {
  it("puts different files first, then the ones in one copy, then the equal ones", () => {
    const left = new Map<string, string | null>([
      ["spec.md", "# A\n"],
      ["tasks.md", "- [ ] T1\n- [ ] T2\n"],
      ["notes.md", "só aqui\n"],
      ["logo.png", null],
    ]);
    const right = new Map<string, string | null>([
      ["spec.md", "# A\r\n"],
      ["tasks.md", "- [x] T1\n- [ ] T2\n"],
      ["design.md", "novo\n"],
      ["logo.png", null],
    ]);
    const got = classify(left, right).map((f) => [f.name, f.state, f.changed]);
    expect(got).toEqual([
      ["tasks.md", "different", 2],
      ["design.md", "onlyRight", 0],
      ["notes.md", "onlyLeft", 0],
      ["logo.png", "binary", 0],
      // CRLF against LF is not a change.
      ["spec.md", "same", 0],
    ]);
  });

  it("counts the lines on one side only", () => {
    expect(changedLines("a\nb\nc", "a\nb\nc")).toBe(0);
    expect(changedLines("a\nb", "a\nc\nd")).toBe(3);
    expect(changedLines("x\nx", "x")).toBe(1);
  });
});
