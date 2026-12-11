// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { rovingIndex, rovingMove, type SelectResult, useRovingFocus } from "./roving";

afterEach(cleanup);

describe("roving moves (KBD-01, KBD-05)", () => {
  it("maps keys by orientation", () => {
    expect(rovingMove("ArrowRight", "horizontal")).toBe("next");
    expect(rovingMove("ArrowLeft", "horizontal")).toBe("prev");
    expect(rovingMove("ArrowDown", "horizontal")).toBeNull();
    expect(rovingMove("ArrowDown", "vertical")).toBe("next");
    expect(rovingMove("ArrowUp", "vertical")).toBe("prev");
    expect(rovingMove("ArrowRight", "vertical")).toBeNull();
    expect(rovingMove("Home", "vertical")).toBe("first");
    expect(rovingMove("End", "horizontal")).toBe("last");
    expect(rovingMove("a", "horizontal")).toBeNull();
  });

  it("steps, loops or stops at the ends, and skips disabled items", () => {
    expect(rovingIndex(0, "next", 3)).toBe(1);
    expect(rovingIndex(2, "next", 3)).toBe(0);
    expect(rovingIndex(0, "prev", 3)).toBe(2);
    expect(rovingIndex(2, "next", 3, { loop: false })).toBe(2);
    expect(rovingIndex(0, "prev", 3, { loop: false })).toBe(0);
    const off = (i: number) => i === 1;
    expect(rovingIndex(0, "next", 3, { disabled: off })).toBe(2);
    expect(rovingIndex(2, "prev", 3, { disabled: off })).toBe(0);
    expect(rovingIndex(1, "first", 3, { disabled: (i) => i === 0 })).toBe(1);
    expect(rovingIndex(0, "last", 3, { disabled: (i) => i === 2 })).toBe(1);
    // Nothing selected: the first step lands on an end.
    expect(rovingIndex(-1, "next", 3)).toBe(0);
    expect(rovingIndex(-1, "prev", 3)).toBe(2);
    // Nothing to reach.
    expect(rovingIndex(0, "next", 1)).toBe(0);
    expect(rovingIndex(0, "next", 3, { disabled: (i) => i !== 0 })).toBe(0);
    expect(rovingIndex(-1, "first", 0)).toBe(-1);
  });
});

const ITEMS = ["a", "b", "c", "d"] as const;
type Item = (typeof ITEMS)[number];

function Group({ initial = "a", follow = true, refuse = false, disabled = [] as Item[] }) {
  const [value, setValue] = useState<Item>(initial as Item);
  const onSelect = (v: Item): SelectResult => {
    if (refuse) return Promise.resolve(false);
    setValue(v);
  };
  const roving = useRovingFocus<Item>({ items: ITEMS, selected: value, followFocus: follow, onSelect, disabled: (v) => disabled.includes(v) });
  return (
    <div role="tablist">
      {ITEMS.map((v) => (
        <button key={v} type="button" role="tab" aria-selected={v === value} disabled={disabled.includes(v)} {...roving.item(v)}>
          {v}
        </button>
      ))}
    </div>
  );
}

const tab = (name: string) => screen.getByRole("tab", { name });
const stops = () => screen.getAllByRole("tab").filter((t) => t.tabIndex === 0).map((t) => t.textContent);

describe("useRovingFocus (KBD-01, KBD-03)", () => {
  it("keeps one tab stop, on the selection, and selection follows focus", async () => {
    render(<Group initial="b" />);
    expect(stops()).toEqual(["b"]);
    tab("b").focus();
    await act(async () => void fireEvent.keyDown(tab("b"), { key: "ArrowRight" }));
    expect(document.activeElement).toBe(tab("c"));
    expect(tab("c").getAttribute("aria-selected")).toBe("true");
    expect(stops()).toEqual(["c"]);
    await act(async () => void fireEvent.keyDown(tab("c"), { key: "End" }));
    expect(document.activeElement).toBe(tab("d"));
    await act(async () => void fireEvent.keyDown(tab("d"), { key: "ArrowRight" }));
    expect(document.activeElement).toBe(tab("a"));
    await act(async () => void fireEvent.keyDown(tab("a"), { key: "End" }));
    await act(async () => void fireEvent.keyDown(tab("d"), { key: "Home" }));
    expect(tab("a").getAttribute("aria-selected")).toBe("true");
    expect(stops()).toEqual(["a"]);
  });

  it("ignores keys with modifiers and skips disabled items", async () => {
    render(<Group disabled={["b"]} />);
    tab("a").focus();
    await act(async () => void fireEvent.keyDown(tab("a"), { key: "ArrowRight", ctrlKey: true }));
    expect(document.activeElement).toBe(tab("a"));
    await act(async () => void fireEvent.keyDown(tab("a"), { key: "ArrowRight" }));
    expect(document.activeElement).toBe(tab("c"));
  });

  it("puts focus back on the selection when the selection is refused", async () => {
    render(<Group refuse />);
    tab("a").focus();
    await act(async () => void fireEvent.keyDown(tab("a"), { key: "ArrowRight" }));
    expect(tab("a").getAttribute("aria-selected")).toBe("true");
    expect(tab("b").getAttribute("aria-selected")).toBe("false");
    expect(document.activeElement).toBe(tab("a"));
    expect(stops()).toEqual(["a"]);
  });

  it("only moves the focus in a menu, and the stop follows it", async () => {
    render(<Group follow={false} />);
    tab("a").focus();
    await act(async () => void fireEvent.keyDown(tab("a"), { key: "ArrowRight" }));
    expect(document.activeElement).toBe(tab("b"));
    expect(tab("a").getAttribute("aria-selected")).toBe("true");
    expect(stops()).toEqual(["b"]);
  });
});
