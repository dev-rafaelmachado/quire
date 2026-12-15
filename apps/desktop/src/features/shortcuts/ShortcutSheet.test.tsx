// @vitest-environment jsdom
// The shortcut sheet (B4c): KTS-03 (`?` or the palette opens it, by area, in PT and EN, focus
// trapped, Esc gives it back, the same catalog as the tooltips) and KTS-04 (the editor keeps
// its keys: nothing of B4c acts inside CodeMirror or a text field).
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => e,
  commands: { search: async () => ({ truncated: false, terms: [], groups: [] }), getSpec: async () => null },
  events: {},
}));

const { ShortcutSheet } = await import("./ShortcutSheet");
const { installSheetKey, openSheet, useSheet } = await import("./store");
const { AREAS, CATALOG, comboText } = await import("./catalog");
const { Palette } = await import("../palette/Palette");
const { usePalette } = await import("../palette/store");
const { useWorkspace } = await import("../workspace/store");
const { createEditor } = await import("../editor/codemirror");
const { setLocale } = await import("../../lib/i18n");
const { tipOf } = await import("../../ui/tooltip.testing");

let uninstall: () => void = () => undefined;
beforeEach(() => {
  useSheet.setState({ open: false });
  usePalette.setState({ open: false, query: "", recent: [] });
  useWorkspace.setState({ projects: [], selectedSpecId: null, prefsOpen: false });
  uninstall = installSheetKey(window);
});
afterEach(() => {
  uninstall();
  cleanup();
  document.body.innerHTML = "";
  act(() => setLocale("pt-BR"));
});

function App() {
  return (
    <>
      <button type="button" data-find-field="">
        busca
      </button>
      <button type="button">acme opener</button>
      <input aria-label="acme field" />
      <ShortcutSheet />
      <Palette />
    </>
  );
}

const press = (el: Element, key: string, init: KeyboardEventInit = {}) => fireEvent.keyDown(el, { key, bubbles: true, ...init });
const sheet = () => screen.queryByRole("dialog", { name: /Atalhos de teclado|Keyboard shortcuts/ });

describe("shortcut sheet (KTS-03)", () => {
  it("? outside a text field opens it, organized by area, with every entry of the catalog", () => {
    render(<App />);
    const opener = screen.getByRole("button", { name: "acme opener" });
    opener.focus();
    expect(press(opener, "?", { shiftKey: true })).toBe(false);
    const dialog = sheet() as HTMLElement;
    expect(dialog.getAttribute("aria-modal")).toBe("true");
    const areas = within(dialog)
      .getAllByRole("heading", { level: 3 })
      .map((h) => h.textContent);
    expect(areas).toEqual(["Geral", "Zoom", "Barra lateral", "Precisa de mim", "Tasks", "Abas da spec", "Editor", "Paleta de comandos"]);
    // The sheet renders the catalog: one line per entry, each with its keys.
    const lines = [...dialog.querySelectorAll<HTMLElement>("[data-shortcut]")];
    expect(lines.map((l) => l.dataset.shortcut)).toEqual(
      AREAS.flatMap((area) => CATALOG.filter((e) => e.area === area).map((e) => e.id)),
    );
    const keysOf = (id: string) => [...(dialog.querySelector(`[data-shortcut="${id}"]`)?.querySelectorAll("kbd") ?? [])].map((k) => k.textContent);
    // Zoom (T31), the sidebar keyboard (T20), the queue (T32) and the tasks (B4c).
    expect(keysOf("zoomIn")).toEqual(["Ctrl+=", "Ctrl++"]);
    expect(keysOf("zoomOut")).toEqual(["Ctrl+-"]);
    expect(keysOf("zoomReset")).toEqual(["Ctrl+0"]);
    expect(keysOf("sidebarMove")).toEqual(["↑", "↓"]);
    expect(keysOf("sidebarEnds")).toEqual(["Home", "End"]);
    expect(keysOf("sidebarCollapse")).toEqual(["←"]);
    expect(keysOf("sidebarExpand")).toEqual(["→"]);
    expect(keysOf("sidebarOpen")).toEqual(["Enter"]);
    expect(keysOf("queueSeen")).toEqual(["V"]);
    expect(keysOf("queueSkip")).toEqual(["P"]);
    expect(keysOf("tasksNext")).toEqual(["N"]);
    expect(keysOf("tasksToggle")).toEqual(["Espaço"]);
    expect(keysOf("tabNth")).toEqual(["Ctrl+1…5"]);
    expect(keysOf("palette")).toEqual(["Ctrl+K"]);
    expect(within(dialog.querySelector('[data-shortcut="queueSeen"]') as HTMLElement).getByText("Marcar como visto")).toBeTruthy();
  });

  it("draws the four arrows as icons of the same size, and keeps the arrow as their text", () => {
    // The embedded fonts have ↑ and ↓ but not ← and →: as characters, those two came from
    // another font, smaller and lower (T18).
    render(<App />);
    act(() => openSheet(null));
    const dialog = sheet() as HTMLElement;
    const kbds = (id: string) => [...(dialog.querySelector(`[data-shortcut="${id}"]`)?.querySelectorAll("kbd") ?? [])];
    const cases = [
      ["sidebarMove", 0, "ArrowUp", "↑"],
      ["sidebarMove", 1, "ArrowDown", "↓"],
      ["sidebarCollapse", 0, "ArrowLeft", "←"],
      ["sidebarExpand", 0, "ArrowRight", "→"],
    ] as const;
    for (const [id, at, token, arrow] of cases) {
      const kbd = kbds(id)[at] as HTMLElement;
      const icons = kbd.querySelectorAll("svg");
      expect(icons.length).toBe(1);
      const icon = icons[0] as SVGElement;
      expect(icon.dataset.keyIcon).toBe(token);
      expect(icon.getAttribute("aria-hidden")).toBe("true");
      expect(icon.getAttribute("class")).toContain("size-[1em]");
      // What is read is the arrow, in a text that is not drawn.
      const hidden = kbd.querySelector(".sr-only") as HTMLElement;
      expect(hidden.textContent).toBe(arrow);
      expect(kbd.textContent).toBe(arrow);
    }
    // Every arrow icon has the same classes (but lucide's own name), so the same size and baseline.
    const sizing = (s: Element) => [...s.classList].filter((c) => !c.startsWith("lucide-")).join(" ");
    expect(new Set([...dialog.querySelectorAll("svg[data-key-icon]")].map(sizing)).size).toBe(1);
    // A combination keeps its other keys as text.
    const back = kbds("back")[0] as HTMLElement;
    expect(back.textContent).toBe("Alt+←");
    expect(back.querySelector("svg")?.dataset.keyIcon).toBe("ArrowLeft");
    // Apart from the "+": no margin pulls the arrow over it (AJU-04).
    expect(back.querySelector("svg")?.getAttribute("class")).not.toMatch(/(^|\s)-m/);
    // Keys without an arrow have no icon.
    expect(kbds("zoomIn").map((k) => k.querySelector("svg"))).toEqual([null, null]);
  });

  it("traps Tab inside and Esc gives the focus back to what had it", () => {
    render(<App />);
    const opener = screen.getByRole("button", { name: "acme opener" });
    opener.focus();
    press(opener, "?");
    const dialog = sheet() as HTMLElement;
    const body = dialog.querySelector<HTMLElement>("[data-sheet-body]") as HTMLElement;
    const close = within(dialog).getByRole("button", { name: "Fechar os atalhos" });
    // The focus starts on the body (it scrolls with the keys).
    expect(document.activeElement).toBe(body);
    expect(press(body, "Tab")).toBe(false);
    expect(document.activeElement).toBe(close);
    expect(press(close, "Tab", { shiftKey: true })).toBe(false);
    expect(document.activeElement).toBe(body);
    // Moving forward inside is the browser's: not prevented.
    close.focus();
    expect(press(close, "Tab")).toBe(true);
    press(body, "Escape");
    expect(sheet()).toBeNull();
    expect(document.activeElement).toBe(opener);
  });

  it("the close button and a click outside close it too; with the opener gone the focus goes to the search", () => {
    render(<App />);
    const opener = screen.getByRole("button", { name: "acme opener" });
    opener.focus();
    press(opener, "?");
    const close = within(sheet() as HTMLElement).getByRole("button", { name: "Fechar os atalhos" });
    expect(tipOf(close)).toBe("Fechar os atalhos (Esc)");
    fireEvent.click(close);
    expect(document.activeElement).toBe(opener);

    // An opener that is gone by the time the sheet closes (outside React, so it can be removed).
    const gone = document.createElement("button");
    document.body.append(gone);
    gone.focus();
    press(gone, "?");
    gone.remove();
    const scrim = (sheet() as HTMLElement).parentElement as HTMLElement;
    fireEvent.mouseDown(scrim);
    expect(sheet()).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "busca" }));
  });

  it("the palette opens it, and closing gives the focus back to what had it before the palette", async () => {
    render(<App />);
    const opener = screen.getByRole("button", { name: "acme opener" });
    opener.focus();
    act(() => usePalette.getState().setOpen(true));
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "teclado" } });
    const option = await screen.findByRole("option", { name: /Atalhos de teclado/ });
    expect(option.textContent).toContain("?");
    fireEvent.mouseDown(option);
    await waitFor(() => expect(sheet()).not.toBeNull());
    expect(usePalette.getState().open).toBe(false);
    press(document.activeElement as Element, "Escape");
    expect(document.activeElement).toBe(opener);
  });

  it("is in English with the app in English", () => {
    act(() => setLocale("en"));
    render(<App />);
    act(() => openSheet(null));
    const dialog = screen.getByRole("dialog", { name: "Keyboard shortcuts" });
    expect(within(dialog).getByRole("heading", { name: "General" })).toBeTruthy();
    expect(within(dialog).getByRole("heading", { name: "Needs me" })).toBeTruthy();
    expect(within(dialog).getByText("Mark as seen")).toBeTruthy();
    expect(within(dialog).getByText("Space")).toBeTruthy();
    expect(within(dialog).getAllByText("or").length).toBeGreaterThan(0);
    expect(comboText(["Space"])).toBe("Space");
  });

  it("? takes AltGr (Ctrl+Alt) but not Ctrl or Alt alone, nor Meta", () => {
    render(<App />);
    const opener = screen.getByRole("button", { name: "acme opener" });
    for (const mods of [{ ctrlKey: true }, { altKey: true }, { metaKey: true }]) {
      expect(press(opener, "?", mods)).toBe(true);
      expect(sheet()).toBeNull();
    }
    press(opener, "?", { ctrlKey: true, altKey: true });
    expect(sheet()).not.toBeNull();
  });

  it("? under another modal dialog is not the shortcut; over a narrow window's panel it is", () => {
    render(<App />);
    const opener = screen.getByRole("button", { name: "acme opener" });
    const other = document.createElement("div");
    other.setAttribute("role", "dialog");
    other.setAttribute("aria-modal", "true");
    document.body.append(other);
    expect(press(opener, "?")).toBe(true);
    expect(sheet()).toBeNull();
    other.id = "shell-right";
    const inside = document.createElement("button");
    other.append(inside);
    press(inside, "?");
    expect(sheet()).not.toBeNull();
  });
});

describe("text fields and the editor keep their keys (KTS-04)", () => {
  it("? in a text field types", () => {
    render(<App />);
    const field = screen.getByRole("textbox", { name: "acme field" });
    field.focus();
    expect(press(field, "?")).toBe(true);
    expect(sheet()).toBeNull();
  });

  it("?, n and Space in CodeMirror reach the editor, and its own Ctrl+F still opens its search", () => {
    render(<App />);
    const host = document.createElement("div");
    document.body.append(host);
    const editor = createEditor(host, { text: "# Título\n", label: "acme editor", onDirty: () => undefined, onSave: () => undefined });
    const content = editor.view.contentDOM;
    content.focus();
    for (const key of ["?", "n", " "]) expect(press(content, key, { shiftKey: key === "?" })).toBe(true);
    expect(sheet()).toBeNull();
    // CodeMirror's binding runs (it takes the key) and nothing of the app acted on it.
    expect(press(content, "f", { ctrlKey: true })).toBe(false);
    expect(host.querySelector(".cm-search")).not.toBeNull();
    expect(sheet()).toBeNull();
    editor.view.destroy();
  });
});
