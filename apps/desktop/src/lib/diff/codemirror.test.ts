// @vitest-environment jsdom
// SKI-55 (DIF-03): where an item of the summary is in the line diff. jsdom has no layout: the
// scroll itself is checked in the app.
import { unifiedMergeView } from "@codemirror/merge";
import { EditorState } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { createDiff, goToPoint, locate } from "./codemirror";

const state = (before: string, after: string) => EditorState.create({ doc: after, extensions: [unifiedMergeView({ original: before, mergeControls: false })] });
const lineAt = (s: EditorState, pos: number) => s.doc.lineAt(pos).number;

const BEFORE = "# CSV\n\n- CSV-01 um\n- CSV-02 dois\n\nmeio\n\n- CSV-05 cinco\n- CSV-06 seis\n\nfim\n";
const AFTER = "# CSV\n\nnota nova\n\n- CSV-01 um\n- CSV-02 dois, outro\n\nmeio\n\nfim\n";

describe("place of a requirement in the diff", () => {
  it("is its own line when the requirement is in the chosen copy", () => {
    const s = state(BEFORE, AFTER);
    expect(locate(s, { after: 6 })).toEqual({ pos: s.doc.line(6).from, deleted: null });
  });

  it("is a line of the deleted block when it was removed", () => {
    const s = state(BEFORE, AFTER);
    const first = locate(s, { before: 8 });
    const second = locate(s, { before: 9 });
    // Both in the same block, drawn above what comes after "meio".
    expect(second.pos).toBe(first.pos);
    expect(second.deleted).toBe((first.deleted ?? -1) + 1);
    expect(lineAt(s, first.pos)).toBeGreaterThanOrEqual(8);
  });

  it("follows the lines above it when the line is in both", () => {
    const s = state(BEFORE, AFTER);
    const place = locate(s, { before: 6 });
    expect(place.deleted).toBeNull();
    expect(s.doc.lineAt(place.pos).text).toBe("meio");
  });

  it.each([
    ["CRLF before", BEFORE.replaceAll("\n", "\r\n"), AFTER],
    ["CRLF after", BEFORE, AFTER.replaceAll("\n", "\r\n")],
    ["CRLF on both", BEFORE.replaceAll("\n", "\r\n"), AFTER.replaceAll("\n", "\r\n")],
  ])("counts the lines the same way with %s", (_, before, after) => {
    const s = state(before, after);
    const plain = state(BEFORE, AFTER);
    for (const point of [{ after: 6 }, { before: 8 }, { before: 9 }]) expect(locate(s, point)).toEqual(locate(plain, point));
  });

  it("stops at the ends of the files, when one changed after the summary was read", () => {
    const s = state(BEFORE, AFTER);
    expect(locate(s, { after: 999 }).pos).toBe(s.doc.length);
    expect(() => locate(s, { before: 999 })).not.toThrow();
    expect(() => locate(state("", "a\n"), { before: 1 })).not.toThrow();
    expect(() => locate(state("a\n", ""), { before: 1 })).not.toThrow();
  });

  it("leaves the focus where it is, and does nothing without a diff", () => {
    const host = document.createElement("div");
    const button = document.createElement("button");
    document.body.append(host, button);
    button.focus();
    expect(() => goToPoint(host, { after: 2 })).not.toThrow();
    const destroy = createDiff(host, AFTER, BEFORE, "Diferenças");
    goToPoint(host, { before: 8 });
    expect(document.activeElement).toBe(button);
    destroy();
    host.remove();
    button.remove();
  });
});
