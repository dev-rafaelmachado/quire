// @vitest-environment jsdom
import { cleanup, fireEvent, render } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { tabCommand, type TabCommand, useTabShortcuts } from "./shortcuts";

afterEach(cleanup);

const key = (k: string, mods: Partial<Record<"ctrlKey" | "altKey" | "shiftKey" | "metaKey", boolean>> = {}, code = "") => ({
  key: k,
  code,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
});

describe("tab shortcuts (KBD-02, KBD-04)", () => {
  it("reads Ctrl+1…5, Ctrl+[ and Ctrl+]", () => {
    expect(tabCommand(key("1", { ctrlKey: true }, "Digit1"))).toEqual({ kind: "nth", index: 0 });
    expect(tabCommand(key("5", { ctrlKey: true }, "Digit5"))).toEqual({ kind: "nth", index: 4 });
    expect(tabCommand(key("[", { ctrlKey: true }, "BracketLeft"))).toEqual({ kind: "prev" });
    expect(tabCommand(key("]", { ctrlKey: true }, "BracketRight"))).toEqual({ kind: "next" });
    // A layout where the digit row gives symbols without Shift (AZERTY).
    expect(tabCommand(key("&", { ctrlKey: true }, "Digit1"))).toEqual({ kind: "nth", index: 0 });
  });

  it("leaves other keys and the system's combinations alone", () => {
    expect(tabCommand(key("6", { ctrlKey: true }, "Digit6"))).toBeNull();
    expect(tabCommand(key("0", { ctrlKey: true }, "Digit0"))).toBeNull();
    expect(tabCommand(key("1", {}, "Digit1"))).toBeNull();
    // AltGr arrives as Ctrl+Alt on Windows: typing `[` must not switch tabs.
    expect(tabCommand(key("[", { ctrlKey: true, altKey: true }))).toBeNull();
    expect(tabCommand(key("1", { ctrlKey: true, shiftKey: true }, "Digit1"))).toBeNull();
    expect(tabCommand(key("1", { metaKey: true }, "Digit1"))).toBeNull();
    expect(tabCommand(key("1", { ctrlKey: true, metaKey: true }, "Digit1"))).toBeNull();
  });
});

function Area({ name, run }: { name: string; run: (cmd: TabCommand) => boolean }) {
  const root = useRef<HTMLDivElement>(null);
  useTabShortcuts((n) => root.current?.contains(n) ?? false, run);
  return (
    <div ref={root}>
      <button type="button">{name}</button>
      <textarea aria-label={`${name} text`} />
    </div>
  );
}

describe("shortcut registry (KBD-02)", () => {
  it("delivers only to the active component", () => {
    const one = vi.fn(() => true);
    const two = vi.fn(() => true);
    const { getByRole } = render(
      <>
        <Area name="one" run={one} />
        <Area name="two" run={two} />
      </>,
    );
    // Nothing focused: the last one mounted.
    fireEvent.keyDown(document.body, key("2", { ctrlKey: true }, "Digit2"));
    expect(two).toHaveBeenLastCalledWith({ kind: "nth", index: 1 });
    expect(one).not.toHaveBeenCalled();
    // Focus inside the first one.
    getByRole("button", { name: "one" }).focus();
    const e = fireEvent.keyDown(getByRole("button", { name: "one" }), key("]", { ctrlKey: true }));
    expect(one).toHaveBeenLastCalledWith({ kind: "next" });
    expect(two).toHaveBeenCalledTimes(1);
    expect(e).toBe(false); // handled: default prevented
    // Focus left for the body: the one focused last keeps it.
    (document.activeElement as HTMLElement).blur();
    fireEvent.keyDown(document.body, key("1", { ctrlKey: true }, "Digit1"));
    expect(one).toHaveBeenCalledTimes(2);
  });

  it("leaves Ctrl+[ and Ctrl+] to text fields, and everything to a modal dialog", () => {
    const run = vi.fn(() => true);
    const { getByRole } = render(<Area name="one" run={run} />);
    const text = getByRole("textbox", { name: "one text" });
    text.focus();
    fireEvent.keyDown(text, key("[", { ctrlKey: true }));
    expect(run).not.toHaveBeenCalled();
    fireEvent.keyDown(text, key("2", { ctrlKey: true }, "Digit2"));
    expect(run).toHaveBeenCalledTimes(1);
    const modal = document.createElement("div");
    modal.setAttribute("aria-modal", "true");
    document.body.append(modal);
    fireEvent.keyDown(document.body, key("2", { ctrlKey: true }, "Digit2"));
    expect(run).toHaveBeenCalledTimes(1);
    modal.remove();
  });

  it("lets the key through when the component did nothing", () => {
    render(<Area name="one" run={() => false} />);
    expect(fireEvent.keyDown(document.body, key("5", { ctrlKey: true }, "Digit5"))).toBe(true);
  });
});
