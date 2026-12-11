// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpecDetail } from "../../lib/ipc";
vi.mock("../../lib/ipc", () => ({ asCmdError: (e: unknown) => e, commands: {} }));

const { Tabs } = await import("./Tabs");
const { useEditor } = await import("../editor/store");
const { useUnsaved, confirmLeave } = await import("../unsaved/store");

function detail(over: Partial<SpecDetail> = {}): SpecDetail {
  return {
    project: { id: 1, name: "acme_gateway", displayName: "acme_gateway", preset: "generic", issueUrlBase: null },
    spec: {
      id: 1,
      folder: "acme-170-rate-limit",
      issueKey: "ACME-170",
      instances: [
        {
          id: 9,
          path: "/ext/acme/.specs/features/acme-170-rate-limit",
          repoRoot: "/ext/acme",
          branch: "main",
          kind: "checkout",
          mtimeMs: 1,
          sameAsDefault: true,
          contentHash: "h",
          title: null,
          status: null,
          issueUrl: null,
          progress: null,
        },
      ],
      defaultIndex: 0,
      versionsBadge: null,
    },
    instanceIndex: 0,
    files: [],
    tabs: ["spec.md", "design.md", "tasks.md", "summary.md", "validation.md", "gates.jsonl"],
    others: ["notes.md"],
    excluded: [],
    header: [],
    headerFiles: [],
    missingFiles: [],
    statusTone: "active",
    blockers: { kind: "unknown" },
    ...over,
  };
}

/** The tabs as SpecView wires them: switching goes through the unsaved guard. */
function Harness({ initial = "spec.md" }: { initial?: string }) {
  const [tab, setTab] = useState<string | null>(initial);
  return (
    <main>
      <Tabs detail={detail()} counts={{}} tab={tab} onSelect={(next) => confirmLeave(() => setTab(next))} />
      <div role="tabpanel" tabIndex={-1}>
        <button type="button">inside</button>
      </div>
    </main>
  );
}

const tab = (name: RegExp) => screen.getByRole("tab", { name });
const selected = () => screen.getAllByRole("tab").find((t) => t.getAttribute("aria-selected") === "true")?.textContent;
const ctrl = (key: string, code = "") => ({ key, code, ctrlKey: true });

beforeEach(() => {
  useEditor.setState({ dirty: false, buffer: null });
  useUnsaved.setState({ pending: null, cancelled: null, busy: false, error: null, needsMixed: false });
});
afterEach(cleanup);

function dirty() {
  useEditor.setState({
    mode: "edit",
    buffer: { instanceId: 9, name: "spec.md", savedText: "", base: "1-a", format: null, readOnly: false, locked: null },
    dirty: true,
  });
}

describe("spec tabs keyboard (KBD-01)", () => {
  it("has one tab stop and moves with arrows, Home and End, selecting as it goes", async () => {
    render(<Harness />);
    expect(screen.getAllByRole("tab").filter((t) => t.tabIndex === 0)).toEqual([tab(/^spec/)]);
    tab(/^spec/).focus();
    await act(async () => void fireEvent.keyDown(tab(/^spec/), { key: "ArrowRight" }));
    expect(document.activeElement).toBe(tab(/^design/));
    expect(selected()).toBe("design");
    await act(async () => void fireEvent.keyDown(tab(/^design/), { key: "End" }));
    expect(document.activeElement).toBe(screen.getByRole("tab", { name: "Outros arquivos (1)" }));
    expect(selected()).toContain("outros");
    await act(async () => void fireEvent.keyDown(document.activeElement as HTMLElement, { key: "ArrowRight" }));
    expect(selected()).toBe("spec");
    await act(async () => void fireEvent.keyDown(tab(/^spec/), { key: "ArrowLeft" }));
    expect(selected()).toContain("outros");
    await act(async () => void fireEvent.keyDown(document.activeElement as HTMLElement, { key: "Home" }));
    expect(selected()).toBe("spec");
    expect(screen.getAllByRole("tab").filter((t) => t.tabIndex === 0)).toEqual([tab(/^spec/)]);
  });
});

describe("spec tabs shortcuts (KBD-02)", () => {
  it("Ctrl+1…5 picks by position and Ctrl+[ / Ctrl+] step, the focus staying in the panel", async () => {
    render(<Harness />);
    const inside = screen.getByRole("button", { name: "inside" });
    inside.focus();
    await act(async () => void fireEvent.keyDown(inside, ctrl("3", "Digit3")));
    expect(selected()).toBe("tasks");
    expect(document.activeElement).toBe(inside);
    await act(async () => void fireEvent.keyDown(inside, ctrl("]", "BracketRight")));
    expect(selected()).toBe("summary");
    await act(async () => void fireEvent.keyDown(inside, ctrl("[", "BracketLeft")));
    await act(async () => void fireEvent.keyDown(inside, ctrl("[", "BracketLeft")));
    expect(selected()).toBe("design");
    // AltGr+[ (Ctrl+Alt on Windows) types, it does not switch (KBD-04).
    await act(async () => void fireEvent.keyDown(inside, { key: "[", ctrlKey: true, altKey: true }));
    expect(selected()).toBe("design");
  });

  it("moves the focus along when it was on a tab", async () => {
    render(<Harness />);
    tab(/^spec/).focus();
    await act(async () => void fireEvent.keyDown(tab(/^spec/), ctrl("2", "Digit2")));
    expect(document.activeElement).toBe(tab(/^design/));
  });

  it("stays off while a modal dialog is open", async () => {
    render(
      <>
        <Harness />
        <div role="dialog" aria-modal="true" />
      </>,
    );
    await act(async () => void fireEvent.keyDown(document.body, ctrl("2", "Digit2")));
    expect(selected()).toBe("spec");
  });
});

describe("cancelling a switch with unsaved text (KBD-03)", () => {
  it("from the arrows, keeps the selection and puts the focus back on the selected tab", async () => {
    dirty();
    render(<Harness />);
    tab(/^spec/).focus();
    await act(async () => void fireEvent.keyDown(tab(/^spec/), { key: "ArrowRight" }));
    expect(useUnsaved.getState().pending).not.toBeNull();
    // The dialog takes the focus while it asks.
    (document.activeElement as HTMLElement).blur();
    await act(async () => void (await useUnsaved.getState().choose("cancel")));
    expect(selected()).toBe("spec");
    expect(document.activeElement).toBe(tab(/^spec/));
    expect(screen.getAllByRole("tab").filter((t) => t.tabIndex === 0)).toEqual([tab(/^spec/)]);
  });

  it("from a shortcut, puts the focus back where it was", async () => {
    dirty();
    render(<Harness />);
    const inside = screen.getByRole("button", { name: "inside" });
    inside.focus();
    await act(async () => void fireEvent.keyDown(inside, ctrl("4", "Digit4")));
    (document.activeElement as HTMLElement).blur();
    await act(async () => void (await useUnsaved.getState().choose("cancel")));
    expect(selected()).toBe("spec");
    expect(document.activeElement).toBe(inside);
  });

  it("Descartar goes through to the new tab", async () => {
    dirty();
    render(<Harness />);
    tab(/^spec/).focus();
    await act(async () => void fireEvent.keyDown(tab(/^spec/), { key: "ArrowRight" }));
    await act(async () => void (await useUnsaved.getState().choose("discard")));
    expect(selected()).toBe("design");
  });
});

/** A 960 px window: the strip shows 400 px of 6 tabs of 120 px plus "outros" (RL-07). Each tab
 *  sits at 16 + 120 × its position, as laid out by the browser. */
function narrowStrip() {
  const scroll = new WeakMap<Element, number>();
  const tabsOf = (el: HTMLElement) => [...(el.closest("[role=tablist]")?.querySelectorAll("[data-tab]") ?? [])];
  const props: Record<string, PropertyDescriptor> = {
    clientWidth: { configurable: true, get(this: HTMLElement) { return this.getAttribute("role") === "tablist" ? 400 : 0; } },
    scrollWidth: { configurable: true, get(this: HTMLElement) { return this.getAttribute("role") === "tablist" ? 16 + 120 * tabsOf(this.firstElementChild as HTMLElement).length + 16 : 0; } },
    offsetLeft: { configurable: true, get(this: HTMLElement) { return this.dataset["tab"] !== undefined ? 16 + 120 * tabsOf(this).indexOf(this) : 0; } },
    offsetWidth: { configurable: true, get(this: HTMLElement) { return this.dataset["tab"] !== undefined ? 120 : 0; } },
    scrollLeft: {
      configurable: true,
      get(this: HTMLElement) { return scroll.get(this) ?? 0; },
      set(this: HTMLElement, v: number) { scroll.set(this, v); },
    },
  };
  const saved = Object.fromEntries(Object.keys(props).map((k) => [k, Object.getOwnPropertyDescriptor(HTMLElement.prototype, k) ?? Object.getOwnPropertyDescriptor(Element.prototype, k)]));
  Object.defineProperties(HTMLElement.prototype, props);
  return () => {
    for (const [k, d] of Object.entries(saved)) {
      if (d) Object.defineProperty(HTMLElement.prototype, k, d);
      else delete (HTMLElement.prototype as unknown as Record<string, unknown>)[k];
    }
  };
}

describe("tab strip overflow (RL-07)", () => {
  let restore = () => undefined as void;
  beforeEach(() => {
    restore = narrowStrip();
  });
  afterEach(() => restore());

  it("shows a '+n' button that lists the hidden tabs and opens one", async () => {
    render(<Harness />);
    const more = screen.getByRole("button", { name: "Mais 4 abas" });
    expect(more.textContent).toBe("+4");
    expect(more.getAttribute("aria-haspopup")).toBe("menu");
    expect(more.getAttribute("aria-expanded")).toBe("false");
    // 24 px target with a control border.
    expect(more.className).toContain("h-6");
    expect(more.className).toContain("min-w-6");
    expect(more.className).toContain("border-line-strong");
    fireEvent.click(more);
    const menu = screen.getByRole("menu", { name: "Abas fora da vista" });
    const items = within(menu).getAllByRole("menuitemradio");
    expect(items.map((i) => i.textContent)).toEqual(["summary", "validation", "gates", "Outros arquivos (1)"]);
    expect(document.activeElement).toBe(items[0]);
    await act(async () => void fireEvent.click(items[1] as HTMLElement));
    expect(screen.queryByRole("menu")).toBeNull();
    expect(selected()).toBe("validation");
    expect(document.activeElement).toBe(tab(/^validation/));
  });

  it("a tab that does not fit whole is left to the menu, not drawn half cut, and so is its separator", () => {
    const { container } = render(<Harness />);
    const strip = screen.getByRole("tablist");
    const tabs = [...strip.querySelectorAll<HTMLElement>("[data-tab]")];
    expect(tabs.filter((el) => el.dataset["cut"] !== undefined)).toHaveLength(4);
    for (const el of tabs) {
      const hidden = el.dataset["cut"] !== undefined;
      expect(el.className.includes("opacity-0")).toBe(hidden);
      expect(el.className.includes("pointer-events-none")).toBe(hidden);
      // Still focusable from the arrows, which bring it into view.
      if (hidden) expect(el.className).toContain("focus-visible:opacity-100");
    }
    expect(container.querySelector("[data-tabs-separator]")?.className).toContain("opacity-0");
    // The edge fade stops above the strip's bottom line instead of breaking it.
    const fades = [...(strip.parentElement?.querySelectorAll(":scope > span[aria-hidden=true]") ?? [])];
    expect(fades.length).toBeGreaterThan(0);
    for (const fade of fades) expect(fade.className).toContain("bottom-px");
  });

  it("is reachable and usable from the keyboard", async () => {
    render(<Harness />);
    const more = screen.getByRole("button", { name: "Mais 4 abas" });
    more.focus();
    fireEvent.keyDown(more, { key: "ArrowUp" });
    const items = within(screen.getByRole("menu")).getAllByRole("menuitemradio");
    expect(document.activeElement).toBe(items[3]);
    fireEvent.keyDown(items[3] as HTMLElement, { key: "ArrowDown" });
    expect(document.activeElement).toBe(items[0]);
    fireEvent.keyDown(items[0] as HTMLElement, { key: "End" });
    expect(document.activeElement).toBe(items[3]);
    fireEvent.keyDown(items[3] as HTMLElement, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(more);
    // Tab shortcuts stay off while the menu is open.
    fireEvent.keyDown(more, { key: "ArrowDown" });
    await act(async () => void fireEvent.keyDown(document.activeElement as HTMLElement, ctrl("3", "Digit3")));
    expect(selected()).toBe("spec");
    // A click outside closes it.
    fireEvent.pointerDown(document.body);
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("scrolls the selected tab into view and lists the ones it pushed out", () => {
    render(<Harness initial="gates.jsonl" />);
    const strip = screen.getByRole("tablist");
    // gates sits at 616..736: the strip scrolls so it and the fade margin fit.
    expect(strip.scrollLeft).toBe(616 + 120 + 32 - 400);
    fireEvent.click(screen.getByRole("button", { name: "Mais 4 abas" }));
    const items = within(screen.getByRole("menu")).getAllByRole("menuitemradio");
    expect(items.map((i) => i.textContent)).toEqual(["spec", "design", "tasks", "Outros arquivos (1)"]);
  });

  it("has no button when every tab fits", () => {
    restore();
    restore = () => undefined;
    render(<Harness />);
    expect(screen.queryByRole("button", { name: /Mais/ })).toBeNull();
  });
});

/** A strip whose tabs change width after the first measure, as when the web fonts come in after
 *  the fallback font laid them out (T23). Each tab is `width.px` wide; the strip shows 760 px. */
function fontStrip(width: { px: number }) {
  const scroll = new WeakMap<Element, number>();
  const tabsOf = (el: HTMLElement) => [...(el.closest("[role=tablist]")?.querySelectorAll("[data-tab]") ?? [])];
  const props: Record<string, PropertyDescriptor> = {
    clientWidth: { configurable: true, get(this: HTMLElement) { return this.getAttribute("role") === "tablist" ? 760 : 0; } },
    scrollWidth: { configurable: true, get(this: HTMLElement) { return this.getAttribute("role") === "tablist" ? Math.max(760, 16 + width.px * tabsOf(this.firstElementChild as HTMLElement).length + 16) : 0; } },
    offsetLeft: { configurable: true, get(this: HTMLElement) { return this.dataset["tab"] !== undefined ? 16 + width.px * tabsOf(this).indexOf(this) : 0; } },
    offsetWidth: { configurable: true, get(this: HTMLElement) { return this.dataset["tab"] !== undefined ? width.px : 0; } },
    scrollLeft: {
      configurable: true,
      get(this: HTMLElement) { return scroll.get(this) ?? 0; },
      set(this: HTMLElement, v: number) { scroll.set(this, v); },
    },
  };
  const saved = Object.fromEntries(Object.keys(props).map((k) => [k, Object.getOwnPropertyDescriptor(HTMLElement.prototype, k) ?? Object.getOwnPropertyDescriptor(Element.prototype, k)]));
  Object.defineProperties(HTMLElement.prototype, props);
  return () => {
    for (const [k, d] of Object.entries(saved)) {
      if (d) Object.defineProperty(HTMLElement.prototype, k, d);
      else delete (HTMLElement.prototype as unknown as Record<string, unknown>)[k];
    }
  };
}

describe("tab strip measure after load (T23)", () => {
  const width = { px: 120 };
  let restore = () => undefined as void;
  beforeEach(() => {
    // 7 tabs of 120 px do not fit in 760 px; at 100 px (the real font) they do.
    width.px = 120;
    restore = fontStrip(width);
  });
  afterEach(() => {
    restore();
    vi.unstubAllGlobals();
    delete (document as unknown as Record<string, unknown>)["fonts"];
  });

  it("measures again when the fonts are ready, so 'outros' leaves the '+n' menu", async () => {
    let ready = () => undefined as void;
    const fonts = { ready: new Promise<void>((r) => (ready = r)), addEventListener: vi.fn(), removeEventListener: vi.fn() };
    Object.defineProperty(document, "fonts", { value: fonts, configurable: true });
    render(<Harness />);
    expect(screen.getByRole("button", { name: "Mais 1 aba" })).toBeTruthy();
    width.px = 100;
    await act(async () => {
      ready();
      await fonts.ready;
    });
    expect(screen.queryByRole("button", { name: /Mais/ })).toBeNull();
    expect(screen.getByRole("tab", { name: "Outros arquivos (1)" }).dataset["cut"]).toBeUndefined();
  });

  it("watches the tabs themselves, not only the strip", () => {
    const observed: Element[] = [];
    const callbacks: (() => void)[] = [];
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(cb: () => void) {
          callbacks.push(cb);
        }
        observe(el: Element) {
          observed.push(el);
        }
        disconnect() {}
      },
    );
    render(<Harness />);
    const strip = screen.getByRole("tablist");
    for (const el of strip.querySelectorAll("[data-tab]")) expect(observed).toContain(el);
    expect(screen.getByRole("button", { name: "Mais 1 aba" })).toBeTruthy();
    // A tab narrows; the strip keeps its size, so only the tab's own observer tells.
    width.px = 100;
    act(() => {
      for (const cb of callbacks) cb();
    });
    expect(screen.queryByRole("button", { name: /Mais/ })).toBeNull();
  });
});
