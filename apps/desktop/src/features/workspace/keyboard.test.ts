import { describe, expect, it } from "vitest";
import type { ProjectSummary, SpecSummary } from "../../lib/ipc";
import { focusAfterRemoval, listEntries, type ListEntry } from "./keyboard";

const spec = (id: number): SpecSummary => ({ id, folder: `acme-${id}`, issueKey: null, instances: [], defaultIndex: 0, versionsBadge: null });
const project = (key: string, ids: number[]): ProjectSummary => ({
  id: ids[0] ?? 0,
  key,
  name: key,
  alias: null,
  preset: "generic",
  suggestedPreset: null,
  gitWarning: null,
  specs: ids.map(spec),
});

describe("listEntries (KSB-01)", () => {
  it("lists each project header, then its specs unless the project is collapsed", () => {
    const entries = listEntries([project("acme_a", [1, 2]), project("acme_b", [3])], { acme_b: true });
    expect(entries).toEqual([
      { id: "p:acme_a", parent: null },
      { id: "s:1", parent: "p:acme_a" },
      { id: "s:2", parent: "p:acme_a" },
      { id: "p:acme_b", parent: null },
    ]);
  });
});

describe("focusAfterRemoval (KSB-02)", () => {
  const before: ListEntry[] = listEntries([project("acme_a", [1, 2, 3]), project("acme_b", [4])], {});
  const without = (...gone: string[]) => new Set(before.map((e) => e.id).filter((id) => !gone.includes(id)));

  it("goes to the next visible sibling", () => {
    expect(focusAfterRemoval(before, "s:2", without("s:2"))).toBe("s:3");
  });

  it("goes to the previous sibling when the removed one was the last", () => {
    expect(focusAfterRemoval(before, "s:3", without("s:3"))).toBe("s:2");
    expect(focusAfterRemoval(before, "s:3", without("s:3", "s:2"))).toBe("s:1");
  });

  it("goes to the project when it has no spec left, and to the next project when that is gone too", () => {
    expect(focusAfterRemoval(before, "s:4", without("s:4"))).toBe("p:acme_b");
    expect(focusAfterRemoval(before, "s:4", without("s:4", "p:acme_b"))).toBe("s:3");
  });

  it("moves from a removed project to the next one, or the one before", () => {
    expect(focusAfterRemoval(before, "p:acme_a", without("p:acme_a", "s:1", "s:2", "s:3"))).toBe("p:acme_b");
    expect(focusAfterRemoval(before, "p:acme_b", without("p:acme_b", "s:4"))).toBe("p:acme_a");
  });

  it("answers null with nothing of the list left, and keeps an item that is still there", () => {
    expect(focusAfterRemoval(before, "s:2", new Set())).toBeNull();
    expect(focusAfterRemoval(before, "s:2", without())).toBe("s:2");
  });
});
