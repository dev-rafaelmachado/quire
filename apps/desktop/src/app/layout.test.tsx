// @vitest-environment jsdom
// Layout review of v0.3 (RL-08, RL-09, RL-19) on the whole app with a mocked IPC: the window
// never scrolls as a whole, the reading column takes the keys, and the opening header lines of
// a spec stay one per line. Then the adaptive layout of v0.4 (B7, LAY-01..LAY-07) on the Shell.
import { readdirSync, readFileSync } from "node:fs";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useEffect, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConfigView, Navigation, ProjectSummary, SpecDetail } from "../lib/ipc";

const SPEC = "# ACME-7 — Layout\n\n**Idioma:** pt-BR\n\n**Repositório:** `acme`\n**Data:** 2026-11-16\n**Status:** aprovada\n\n## Problema\n\nTexto.\n\n## Solução\n\nMais texto.\n";

const instance = {
  id: 10,
  path: "/ws/acme/.specs/features/acme-7-layout",
  repoRoot: "/ws/acme",
  branch: "main",
  kind: "checkout" as const,
  mtimeMs: 1,
  sameAsDefault: true,
  contentHash: "h",
  title: "ACME-7 — Layout",
  status: null,
  issueUrl: null,
  progress: null,
};
const projects: ProjectSummary[] = [
  {
    id: 1,
    key: "k",
    name: "acme",
    alias: null,
    preset: "exban",
    suggestedPreset: null,
    gitWarning: null,
    specs: [{ id: 5, folder: "acme-7-layout", issueKey: "ACME-7", instances: [instance], defaultIndex: 0, versionsBadge: null }],
  },
];
const detail: SpecDetail = {
  project: { id: 1, name: "acme", displayName: "acme", preset: "exban", issueUrlBase: null },
  spec: projects[0]!.specs[0]!,
  instanceIndex: 0,
  files: [],
  tabs: ["spec.md"],
  others: [],
  excluded: [],
  header: [],
  headerFiles: [],
  missingFiles: [],
  statusTone: null,
  blockers: { kind: "unknown" },
};
const config: ConfigView = {
  path: "/cfg/config.toml",
  error: null,
  scanPaths: ["/ws"],
  pollIntervalMs: 3000,
  projects: [],
  presets: ["exban"],
  theme: null,
  language: null,
  scanPathStatus: [],
  editable: true,
  rememberSeen: true,
};
const saved: Navigation = {
  recents: ["acme/acme-7"],
  lastSpec: "acme/acme-7",
  filters: { status: "open" },
  collapsed: ["beta"],
  layout: { sidebarCollapsed: false, rightCollapsed: false },
};
let navigation: Navigation = saved;
const setNavigation = vi.fn((next: unknown) => {
  navigation = next as Navigation;
});
/** Every command the UI called, in order. */
const calls: string[] = [];
const handlers: Record<string, (...a: unknown[]) => unknown> = {
  getNavigation: () => navigation,
  setNavigation: (next) => setNavigation(next),
  getConfig: () => config,
  getWatchStatus: () => ({ repos: 1, native: 1, polled: 0, pollIntervalMs: 3000, fallbacks: [], error: null }),
  listProjects: () => projects,
  getSpec: () => detail,
  readFile: (_id, file) => ({ name: file, kind: "markdown", size: SPEC.length, text: SPEC, large: false }),
  referencesAt: () => [],
  orphanTemps: () => [],
};
vi.mock("../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy(
    {},
    {
      get: (_, name: string) =>
        async (...a: unknown[]) => {
          calls.push(name);
          return handlers[name]?.(...a) ?? null;
        },
    },
  ),
  events: new Proxy({}, { get: () => ({ listen: async () => () => undefined }) }),
}));
vi.mock("../lib/markdown/highlight", () => ({ highlight: async () => null, cachedHighlight: () => undefined, canHighlight: () => false }));

const { App } = await import("../App");
const { useWorkspace } = await import("../features/workspace/store");
const { useSpecView } = await import("../features/spec-view/store");
const { pinDocument } = await import("../features/spec-view/scrollWithin");
const { Shell } = await import("./Shell");
const { L1, L2, resetColumns, settled, shortcutColumn, useColumns } = await import("./columns");

beforeEach(() => {
  resetColumns();
  navigation = saved;
  setNavigation.mockClear();
  calls.length = 0;
  window.innerWidth = 1440;
});
afterEach(cleanup);

// jsdom gives `import.meta.url` an http scheme: the file is read from the package root.
const css = readFileSync(`${process.cwd()}/src/index.css`, "utf8");

describe("layout review (v0.3)", () => {
  it("the document never scrolls; only columns do (RL-08)", () => {
    expect(css).toMatch(/html,\s*body\s*\{\s*overflow:\s*hidden;\s*\}/);
  });

  it("long words and URLs wrap in the reading column (RL-09)", () => {
    const md = /\n\s*\.md\s*\{([^}]*)\}/.exec(css)?.[1] ?? "";
    expect(md).toContain("overflow-wrap: break-word");
  });

  it("the reading column takes the focus, so PageDown scrolls it and not the window (RL-08)", async () => {
    useWorkspace.setState({ selectedSpecId: 5 });
    const { container } = render(<App />);
    const panel = await waitFor(() => {
      const el = container.querySelector<HTMLElement>("[role=tabpanel]");
      expect(el?.querySelector("h2")).toBeTruthy();
      return el as HTMLElement;
    });
    expect(panel.tabIndex).toBe(-1);
    await waitFor(() => expect(document.activeElement).toBe(panel));
    const page = document.scrollingElement ?? document.documentElement;
    const before = page.scrollTop;
    fireEvent.keyDown(document.activeElement as Element, { key: "PageDown" });
    expect(page.scrollTop).toBe(before);
  });

  it("no navigation inside the app scrolls the document: outline, search and references move only the reading column (RL-08)", async () => {
    // A browser's scrollIntoView scrolls every ancestor, the document included, even with
    // overflow: hidden on html and body; the fake does the same, and must never run.
    const original = Element.prototype.scrollIntoView;
    const intoView = vi.fn(() => {
      document.documentElement.scrollTop = 245;
      document.body.scrollTop = 245;
    });
    Element.prototype.scrollIntoView = intoView;
    try {
      useWorkspace.setState({ selectedSpecId: 5 });
      const { container } = render(<App />);
      const panel = await waitFor(() => {
        const el = container.querySelector<HTMLElement>("[role=tabpanel]");
        expect(el?.querySelector("h2")).toBeTruthy();
        return el as HTMLElement;
      });
      // The column starts 40 px down the window; each heading sits at a fixed place in the
      // file and moves up as the column scrolls, like a real layout.
      vi.spyOn(panel, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 40, 600, 400));
      const at = { Problema: 300, "Solução": 600 } as Record<string, number>;
      for (const h of panel.querySelectorAll<HTMLElement>(".md-heading")) {
        const y = Object.entries(at).find(([k]) => h.textContent?.includes(k))?.[1] ?? 0;
        vi.spyOn(h, "getBoundingClientRect").mockImplementation(() => new DOMRect(0, 40 + y - panel.scrollTop, 600, 24));
        vi.spyOn(h, "getClientRects").mockImplementation(() => [h.getBoundingClientRect()] as unknown as DOMRectList);
      }
      const page = () => [document.documentElement.scrollTop, document.body.scrollTop, window.scrollY];

      // A click in the outline.
      const outline = await screen.findByRole("navigation", { name: "Seções do arquivo" });
      fireEvent.click(within(outline).getByRole("button", { name: /Solução/ }));
      await waitFor(() => expect(panel.scrollTop).toBe(600));
      expect(page()).toEqual([0, 0, 0]);

      // A search result and a followed reference (a line of the file).
      panel.scrollTop = 0;
      useSpecView.getState().requestLine(14);
      await waitFor(() => expect(useSpecView.getState().pendingLine).toBe(null));
      useSpecView.getState().requestPosition({ line: 16 });
      await new Promise((r) => requestAnimationFrame(() => r(null)));
      await waitFor(() => expect(useSpecView.getState().flashLine).toBe(null));
      await new Promise((r) => requestAnimationFrame(() => r(null)));
      expect(intoView).not.toHaveBeenCalled();
      expect(page()).toEqual([0, 0, 0]);
    } finally {
      Element.prototype.scrollIntoView = original;
    }
  });

  it("whatever scrolls the document, it goes back to the top (RL-08)", () => {
    const unpin = pinDocument();
    try {
      document.documentElement.scrollTop = 245;
      document.body.scrollTop = 120;
      document.dispatchEvent(new Event("scroll"));
      expect([document.documentElement.scrollTop, document.body.scrollTop]).toEqual([0, 0]);
      // A column scrolling is left alone.
      const column = document.createElement("div");
      document.body.append(column);
      column.scrollTop = 80;
      column.dispatchEvent(new Event("scroll"));
      expect(column.scrollTop).toBe(80);
      column.remove();
    } finally {
      unpin();
    }
  });

  it("the app's code never calls scrollIntoView, which also scrolls the document (RL-08)", () => {
    const files = readdirSync(`${process.cwd()}/src`, { recursive: true, encoding: "utf8" }).filter(
      (f) => /\.(ts|tsx)$/.test(f) && !/\.test\.|test-setup|^spike/.test(f),
    );
    const callers = files.filter((f) => /\.scrollIntoView\s*\??\.?\(/.test(readFileSync(`${process.cwd()}/src/${f}`, "utf8")));
    expect(callers).toEqual([]);
  });

  it("the opening field lines stay one per line (RL-19)", async () => {
    useWorkspace.setState({ selectedSpecId: 5 });
    const { container } = render(<App />);
    const para = await waitFor(() => {
      const p = [...container.querySelectorAll(".md p")].find((x) => x.textContent?.includes("Data:"));
      expect(p).toBeTruthy();
      return p as HTMLElement;
    });
    expect(para.querySelectorAll("br")).toHaveLength(2);
  });
});

// ---------------------------------------------------------------------------------------------
// B7: adaptive layout.

/** Resizes the window the way the browser does: a new `innerWidth` and a `resize` event. */
function resize(width: number) {
  act(() => {
    window.innerWidth = width;
    window.dispatchEvent(new Event("resize"));
  });
}

const TABBABLE = "a[href], button, input, select, textarea, [tabindex]";

/** Tab as a browser does it: the page sees the key first; if it did not take it, the focus moves
 *  to the next control in document order, skipping hidden and inert parts. */
function tab(shift = false) {
  const from = document.activeElement as HTMLElement;
  if (!fireEvent.keyDown(from, { key: "Tab", shiftKey: shift })) return;
  const all = [...document.querySelectorAll<HTMLElement>(TABBABLE)].filter(
    (el) => el.tabIndex >= 0 && !(el instanceof HTMLButtonElement && el.disabled) && !el.closest("[hidden], [inert]"),
  );
  const at = all.indexOf(from);
  all[(at + (shift ? -1 : 1) + all.length) % all.length]?.focus();
}

function press(key: string, mods: { ctrl?: boolean; shift?: boolean; alt?: boolean } = {}) {
  fireEvent.keyDown(document.activeElement ?? document.body, { key, ctrlKey: mods.ctrl ?? false, shiftKey: mods.shift ?? false, altKey: mods.alt ?? false });
}

let mounts = 0;
/** Stands for the editor: text kept only in the component, lost if it remounts. */
function FakeEditor() {
  const [text, setText] = useState("");
  useEffect(() => {
    mounts += 1;
  }, []);
  return <textarea aria-label="acme editor" value={text} onChange={(e) => setText(e.target.value)} />;
}

function renderShell({ right = true }: { right?: boolean } = {}) {
  return render(
    <Shell
      top={<button type="button">acme top</button>}
      side={
        <>
          <input aria-label="acme filter" />
          <button type="button">acme-1</button>
        </>
      }
      main={<FakeEditor />}
      right={
        right ? (
          <>
            <button type="button">Seção A</button>
            <button type="button">Seção B</button>
          </>
        ) : undefined
      }
      status={<span>acme status</span>}
    />,
  );
}

const sideBox = () => document.getElementById("shell-side") as HTMLElement;
const rightBox = () => document.getElementById("shell-right") as HTMLElement;

describe("adaptive layout (B7)", () => {
  it("documents the two limits in CSS pixels (LAY-01)", () => {
    expect([L1, L2]).toEqual([1100, 800]);
  });

  it.each([
    [1099, false],
    [1100, true],
    [1101, true],
  ])("L1 at %i px: right column docked = %s (LAY-01)", (width, docked) => {
    window.innerWidth = width;
    renderShell();
    expect(rightBox().hidden).toBe(!docked);
    expect(screen.queryByRole("button", { name: "Seção A" }) !== null).toBe(docked);
    expect(screen.getByRole("button", { name: docked ? "Recolher painel de contexto" : "Mostrar painel de contexto" })).toHaveProperty("ariaExpanded", String(docked));
    // L1 alone leaves the sidebar docked.
    expect(sideBox().hidden).toBe(false);
  });

  it.each([
    [799, false],
    [800, true],
    [801, true],
  ])("L2 at %i px: sidebar docked = %s (LAY-01)", (width, docked) => {
    window.innerWidth = width;
    renderShell();
    expect(sideBox().hidden).toBe(!docked);
    expect(screen.queryByRole("textbox", { name: "acme filter" }) !== null).toBe(docked);
    expect(screen.getByRole("button", { name: docked ? "Recolher barra lateral" : "Mostrar barra lateral" })).toBeTruthy();
    // Below L1 too: the right column is a closed panel.
    expect(rightBox().hidden).toBe(true);
  });

  it("follows the window as it is resized, with no second division by the zoom", () => {
    renderShell();
    expect([sideBox().hidden, rightBox().hidden]).toEqual([false, false]);
    resize(1099);
    expect([sideBox().hidden, rightBox().hidden]).toEqual([false, true]);
    resize(799);
    expect([sideBox().hidden, rightBox().hidden]).toEqual([true, true]);
    resize(1100);
    expect([sideBox().hidden, rightBox().hidden]).toEqual([false, false]);
  });

  it("at 960x600 in 150% (640 px) the panel opens by keyboard, reaches its last control, closes with Esc and gives the focus back (LAY-02)", () => {
    window.innerWidth = 640;
    renderShell();
    const opener = screen.getByRole("button", { name: "acme top" });
    opener.focus();
    press("B", { ctrl: true, shift: true });
    const dialog = screen.getByRole("dialog", { name: "Painel de contexto" });
    expect(dialog.getAttribute("aria-modal")).toBe("true");
    expect(document.activeElement).toBe(within(dialog).getByRole("button", { name: "Seção A" }));
    tab();
    expect(document.activeElement).toBe(within(dialog).getByRole("button", { name: "Seção B" }));
    // The last control wraps to the first one of the panel, never to the inert window behind.
    tab();
    expect(document.activeElement).toBe(within(dialog).getByRole("button", { name: "Fechar painel" }));
    tab(true);
    expect(document.activeElement).toBe(within(dialog).getByRole("button", { name: "Seção B" }));
    press("Escape");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);
  });

  it("the toggle buttons open the panels too, and Esc gives the focus back to the button (LAY-02)", () => {
    window.innerWidth = 640;
    renderShell();
    const toggle = screen.getByRole("button", { name: "Mostrar barra lateral" });
    toggle.focus();
    fireEvent.click(toggle);
    const drawer = screen.getByRole("dialog", { name: "Projetos e specs" });
    expect(document.activeElement).toBe(within(drawer).getByRole("textbox", { name: "acme filter" }));
    tab();
    expect(document.activeElement).toBe(within(drawer).getByRole("button", { name: "acme-1" }));
    press("Escape");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(toggle);

    // The close button and the backdrop close it as well.
    fireEvent.click(screen.getByRole("button", { name: "Mostrar painel de contexto" }));
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Fechar painel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    press("b", { ctrl: true });
    fireEvent.mouseDown(document.querySelector("[data-shell-backdrop]") as Element);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("Esc closes the panel and the drawer even when the focus left them, e.g. after a click on the inert header (LAY-02)", () => {
    window.innerWidth = 640;
    renderShell();
    for (const open of [() => press("B", { ctrl: true, shift: true }), () => press("b", { ctrl: true })]) {
      open();
      expect(screen.getByRole("dialog")).toBeTruthy();
      (document.activeElement as HTMLElement | null)?.blur();
      expect(document.activeElement).toBe(document.body);
      press("Escape");
      expect(screen.queryByRole("dialog")).toBeNull();
    }
  });

  it("Esc outside the panel is left to another open dialog (LAY-02)", () => {
    window.innerWidth = 640;
    renderShell();
    press("B", { ctrl: true, shift: true });
    const other = document.createElement("div");
    other.setAttribute("role", "dialog");
    other.setAttribute("aria-modal", "true");
    const input = document.createElement("input");
    other.append(input);
    document.body.append(other);
    input.focus();
    press("Escape");
    expect(screen.getByRole("dialog", { name: "Painel de contexto" })).toBeTruthy();
    other.remove();
  });

  it("a closed panel is out of the navigation and the accessibility tree; an open one makes the rest inert (LAY-03)", () => {
    window.innerWidth = 640;
    renderShell();
    expect(rightBox().hidden).toBe(true);
    expect(sideBox().hidden).toBe(true);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByRole("button", { name: "Seção A" })).toBeNull();
    expect(screen.queryByRole("textbox", { name: "acme filter" })).toBeNull();

    const header = document.querySelector("header") as HTMLElement;
    const main = document.querySelector("main") as HTMLElement;
    const footer = document.querySelector("footer") as HTMLElement;
    expect([header, main, footer].some((el) => el.hasAttribute("inert"))).toBe(false);

    press("B", { ctrl: true, shift: true });
    const dialog = screen.getByRole("dialog");
    expect([header, main, footer, sideBox()].map((el) => el.hasAttribute("inert"))).toEqual([true, true, true, true]);
    expect(dialog.hasAttribute("inert")).toBe(false);
    // Tabbing around the panel never leaves it.
    for (let i = 0; i < 6; i += 1) {
      tab();
      expect(dialog.contains(document.activeElement)).toBe(true);
    }
    press("Escape");
    expect([header, main, footer, sideBox()].some((el) => el.hasAttribute("inert"))).toBe(false);
    expect(rightBox().hidden).toBe(true);
  });

  it("a resize while editing keeps the unsaved text and the cursor in memory, without saving anything (LAY-04)", () => {
    mounts = 0;
    renderShell();
    const editor = screen.getByRole("textbox", { name: "acme editor" }) as HTMLTextAreaElement;
    fireEvent.change(editor, { target: { value: "texto não salvo da acme" } });
    editor.focus();
    editor.setSelectionRange(6, 9);
    calls.length = 0;
    for (const width of [1099, 799, 640, 3440, 1100, 800]) {
      resize(width);
      const now = screen.getByRole("textbox", { name: "acme editor" }) as HTMLTextAreaElement;
      expect(now).toBe(editor);
      expect(now.value).toBe("texto não salvo da acme");
      expect([now.selectionStart, now.selectionEnd]).toEqual([6, 9]);
    }
    expect(mounts).toBe(1);
    expect(document.activeElement).toBe(editor);
    // No save, no draft, no preference: the resize called nothing on the backend.
    expect(calls).toEqual([]);
  });

  it("the editor survives a panel opening and closing over it (LAY-04)", () => {
    mounts = 0;
    window.innerWidth = 640;
    renderShell();
    const editor = screen.getByRole("textbox", { name: "acme editor" }) as HTMLTextAreaElement;
    fireEvent.change(editor, { target: { value: "rascunho acme" } });
    press("b", { ctrl: true });
    press("Escape");
    expect(screen.getByRole("textbox", { name: "acme editor" })).toBe(editor);
    expect(editor.value).toBe("rascunho acme");
    expect(mounts).toBe(1);
  });

  it("only an explicit collapse is kept; a narrow window never writes the preference (LAY-05)", async () => {
    window.innerWidth = 640;
    renderShell();
    // Narrow window, panels opened and closed: nothing written.
    press("b", { ctrl: true });
    press("Escape");
    press("B", { ctrl: true, shift: true });
    press("Escape");
    resize(1440);
    resize(799);
    resize(1440);
    await settled();
    expect(setNavigation).not.toHaveBeenCalled();

    // An explicit click on collapse is written, keeping the rest of navigation.json.
    fireEvent.click(screen.getByRole("button", { name: "Recolher barra lateral" }));
    expect(sideBox().hidden).toBe(true);
    await settled();
    expect(setNavigation).toHaveBeenCalledTimes(1);
    expect(setNavigation).toHaveBeenLastCalledWith({ ...saved, layout: { sidebarCollapsed: true, rightCollapsed: false } });

    // Narrow again: the drawer opens and closes without touching the choice.
    resize(700);
    press("b", { ctrl: true });
    expect(screen.getByRole("dialog", { name: "Projetos e specs" })).toBeTruthy();
    press("Escape");
    resize(1440);
    expect(sideBox().hidden).toBe(true);
    await settled();
    expect(setNavigation).toHaveBeenCalledTimes(1);

    // The shortcut is an explicit choice too: showing it again is written.
    press("b", { ctrl: true });
    expect(sideBox().hidden).toBe(false);
    await settled();
    expect(setNavigation).toHaveBeenCalledTimes(2);
    expect(navigation.layout).toEqual({ sidebarCollapsed: false, rightCollapsed: false });
  });

  it("the saved choice is applied on start (LAY-05)", async () => {
    navigation = { ...saved, layout: { sidebarCollapsed: false, rightCollapsed: true } };
    renderShell();
    await waitFor(() => expect(rightBox().hidden).toBe(true));
    expect(sideBox().hidden).toBe(false);
    expect(screen.getByRole("button", { name: "Mostrar painel de contexto" })).toBeTruthy();
    expect(useColumns.getState().collapsed).toEqual({ side: false, right: true });
    expect(setNavigation).not.toHaveBeenCalled();
  });

  it("the collapse buttons have an aria-label and show their shortcut (LAY-07)", () => {
    renderShell();
    const side = screen.getByRole("button", { name: "Recolher barra lateral" });
    expect(side.getAttribute("title")).toBe("Recolher barra lateral (Ctrl+B)");
    expect(side.getAttribute("aria-keyshortcuts")).toBe("Control+B");
    expect(side.getAttribute("aria-controls")).toBe("shell-side");
    const right = screen.getByRole("button", { name: "Recolher painel de contexto" });
    expect(right.getAttribute("title")).toBe("Recolher painel de contexto (Ctrl+Shift+B)");
    expect(right.getAttribute("aria-keyshortcuts")).toBe("Control+Shift+B");
  });

  it("Ctrl+Alt+B is not a shortcut: AltGr arrives as Ctrl+Alt on Windows and types characters", () => {
    expect(shortcutColumn({ key: "b", ctrlKey: true, metaKey: false, altKey: false, shiftKey: false })).toBe("side");
    expect(shortcutColumn({ key: "B", ctrlKey: true, metaKey: false, altKey: false, shiftKey: true })).toBe("right");
    expect(shortcutColumn({ key: "b", ctrlKey: true, metaKey: false, altKey: true, shiftKey: false })).toBeNull();
    expect(shortcutColumn({ key: "b", ctrlKey: false, metaKey: false, altKey: false, shiftKey: false })).toBeNull();
    renderShell();
    press("b", { ctrl: true, alt: true });
    expect(sideBox().hidden).toBe(false);
    expect(setNavigation).not.toHaveBeenCalled();
  });

  it("with no right column there is no right toggle and its shortcut does nothing", () => {
    window.innerWidth = 640;
    renderShell({ right: false });
    expect(screen.queryByRole("button", { name: "Mostrar painel de contexto" })).toBeNull();
    press("B", { ctrl: true, shift: true });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("at 3440 px the reading content is centered with maximum widths (LAY-06)", async () => {
    window.innerWidth = 3440;
    useWorkspace.setState({ selectedSpecId: 5 });
    const { container } = render(<App />);
    const reading = await waitFor(() => {
      const el = container.querySelector<HTMLElement>("[role=tabpanel] [data-reading]");
      expect(el?.querySelector(".md")).toBeTruthy();
      return el as HTMLElement;
    });
    expect(reading.className).toContain("mx-auto");
    expect(reading.className).toContain("max-w-[1040px]");
    expect(reading.className).toContain("[&_.md]:mx-auto");
    expect(/\n\s*\.md\s*\{[^}]*max-width:\s*736px/.test(css)).toBe(true);
    // The three columns stay docked.
    expect([sideBox().hidden, rightBox().hidden]).toEqual([false, false]);
  });

  it("a spec picked in the drawer closes it (B7)", async () => {
    window.innerWidth = 640;
    useWorkspace.setState({ selectedSpecId: null });
    render(<App />);
    await screen.findByRole("button", { name: "Mostrar barra lateral" });
    press("b", { ctrl: true });
    const drawer = screen.getByRole("dialog", { name: "Projetos e specs" });
    fireEvent.click(await within(drawer).findByText("ACME-7"));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Projetos e specs" })).toBeNull());
    expect(useColumns.getState().open).toBeNull();
  });
});

describe("adaptive layout (B7), docking an open panel", () => {
  it("a panel open when the window widens docks with the focus where it was", () => {
    window.innerWidth = 1000;
    renderShell();
    press("B", { ctrl: true, shift: true });
    const section = screen.getByRole("button", { name: "Seção A" });
    expect(document.activeElement).toBe(section);
    resize(1200);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(rightBox().hidden).toBe(false);
    expect(document.activeElement).toBe(section);
    expect(useColumns.getState().open).toBeNull();
    expect(setNavigation).not.toHaveBeenCalled();
  });
});
