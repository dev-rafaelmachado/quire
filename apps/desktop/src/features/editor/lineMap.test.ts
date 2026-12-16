import { describe, expect, it } from "vitest";
import { alignLines } from "./lineMap";

const map = (from: string, to: string) => alignLines(from.split("\n"), to.split("\n"));

describe("where the lines of one text are in another (LED-03)", () => {
  it("follows lines moved by others that came in or went out", () => {
    expect(map("a\nb\nc", "a\nb\nc")).toEqual([0, 1, 2]);
    expect(map("a\nb\nc", "x\ny\na\nb\nc")).toEqual([2, 3, 4]);
    expect(map("a\nb\nc\nd", "c\nd")).toEqual([null, null, 0, 1]);
    // Two edits far apart: the lines between them keep their place.
    expect(map("a\nb\nc\nd", "x\na\nb\nc\ny\nd")).toEqual([1, 2, 3, 5]);
  });

  it("a deleted line is gone, also next to lines that look like it", () => {
    expect(map("- T1\n- T2\n- T3", "- T1\n- T3")).toEqual([0, null, 1]);
    expect(map("a\nb", "")).toEqual([null, null]);
  });

  it("a line edited in place is still that line", () => {
    expect(map("a\nb\nc", "a\nb fixed\nc")).toEqual([0, 1, 2]);
  });

  it("nothing is claimed for a text too different to compare", () => {
    const from = Array.from({ length: 3000 }, (_, i) => `from ${i}`);
    const to = Array.from({ length: 2999 }, (_, i) => `to ${i}`);
    expect(alignLines(from, to).every((l) => l === null)).toBe(true);
  });
});
