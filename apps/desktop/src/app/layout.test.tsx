// @vitest-environment jsdom
// Layout review of v0.3 (RL-08, RL-09, RL-19) on the whole app with a mocked IPC: the window
// never scrolls as a whole, the reading column takes the keys, and the opening header lines of
// a spec stay one per line. Then the adaptive layout of v0.4 (B7, LAY-01..LAY-07) on the Shell.
import { readdirSync, readFileSync } from "node:fs";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useEffect, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConfigView, Navigation, NavigationPatch, ProjectSummary, SpecDetail } from "../lib/ipc";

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
    preset: "sdd",
    suggestedPreset: null,
    gitWarning: null,
    specs: [{ id: 5, folder: "acme-7-layout", issueKey: "ACME-7", instances: [instance], defaultIndex: 0, versionsBadge: null }],
  },
];
const detail: SpecDetail = {
  project: { id: 1, name: "acme", displayName: "acme", preset: "sdd", issueUrlBase: null },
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
  presets: ["sdd"],
  theme: null,
  language: null,
  scanPathStatus: [],
  editable: true,
  rememberSeen: true,
  onOpen: "home",
  recents: 8,
};
const saved: Navigation = {
  recents: [{ project: "/home/dev/acme/.git", spec: "acme-7", copy: "/home/dev/acme/.specs/features/acme-7", file: null, at: 1 }],
  filters: { "sidebar.status": "open" },
  collapsed: ["/home/dev/beta/.git"],
  palette: [],
  layout: { sidebarCollapsed: false, rightCollapsed: false },
  zoom: 100,
};
let navigation: Navigation = saved;
/** The backend applies a patch over what it keeps (the recents are never in one). */
const updateNavigation = vi.fn((patch: NavigationPatch) => {
  navigation = {
    ...navigation,
    ...(patch.filters ? { filters: patch.filters } : {}),
    ...(patch.collapsed ? { collapsed: patch.collapsed } : {}),
    ...(patch.palette ? { palette: patch.palette } : {}),
    ...(patch.layout ? { layout: { sidebarCollapsed: patch.layout.sidebarCollapsed ?? false, rightCollapsed: patch.layout.rightCollapsed ?? false } } : {}),
  };
});
/** Every command the UI called, in order. */
const calls: string[] = [];
const handlers: Record<string, (...a: unknown[]) => unknown> = {
  getNavigation: () => navigation,
  updateNavigation: (patch) => updateNavigation(patch as NavigationPatch),
  getConfig: () => config,
  getWatchStatus: () => ({ repos: 1, native: 1, polled: 0, pollIntervalMs: 3000, fallbacks: [], refused: [], error: null }),
  listProjects: () => projects,
  getSpec: () => detail,
  readFile: (_id, file) => ({ name: file, kind: "markdown", size: SPEC.length, text: SPEC, large: false }),
  referencesAt: () => [],
  orphanTemps: () => [],
  openForEdit: (_id, name) => ({
    name,
    text: SPEC,
    format: { bom: false, eol: "lf", mixed: false, finalNewline: true },
    fingerprint: "h",
    locked: null,
    readOnly: false,
  }),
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
const { TopBar } = await import("./TopBar");
const { InstanceBadge } = await import("../features/spec-view/InstanceBadge");
const { hideTooltip, TIP_DELAY, TooltipLayer } = await import("../ui");
const { hover, tipOf } = await import("../ui/tooltip.testing");
const zoomModule = await import("./zoom");
const { useSpecStatus } = await import("../features/spec-status/store");
const { CONTROLS_PANEL } = await import("../features/spec-view/SpecView");
const { useProblems } = await import("../features/problems/store");
const { useReferences } = await import("../features/references/store");
const { useTasks } = await import("../features/tasks-view/store");
const { TaskDetailPanel } = await import("../features/tasks-view/TaskDetailPanel");
const getSpec = handlers["getSpec"]!;

const originalHeight = window.innerHeight;
beforeEach(() => {
  resetColumns();
  window.innerHeight = originalHeight;
  handlers["getSpec"] = getSpec;
  useSpecStatus.setState({ metaChoice: null });
  navigation = saved;
  updateNavigation.mockClear();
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

/** Resizes the window the way the webview does, with CSS dimensions and a resize event. */
function resize(width: number, height = window.innerHeight) {
  act(() => {
    window.innerWidth = width;
    window.innerHeight = height;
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

  it("with the app zoomed, the limits still read `innerWidth` as it is, never divided by the zoom again (ZOM-06)", () => {
    const { resetZoom, setZoom, useZoom } = zoomModule;
    const dpr = window.devicePixelRatio;
    try {
      // A 1200 px wide window at 150%: the webview already reports 800 CSS px.
      act(() => void setZoom(150, { save: false }));
      expect(useZoom.getState().percent).toBe(150);
      Object.defineProperty(window, "devicePixelRatio", { configurable: true, value: 1.5 });
      window.innerWidth = 800;
      renderShell();
      expect([sideBox().hidden, rightBox().hidden]).toEqual([false, true]);
      resize(799);
      expect([sideBox().hidden, rightBox().hidden]).toEqual([true, true]);
      resize(1100);
      expect([sideBox().hidden, rightBox().hidden]).toEqual([false, false]);
      // Changing the zoom alone moves no limit: only the next `resize` (with a new width) does.
      act(() => void setZoom(200, { save: false }));
      expect([sideBox().hidden, rightBox().hidden]).toEqual([false, false]);
      resize(1099);
      expect([sideBox().hidden, rightBox().hidden]).toEqual([false, true]);
    } finally {
      Object.defineProperty(window, "devicePixelRatio", { configurable: true, value: dpr });
      resetZoom();
    }
    // The column code reads `innerWidth` and nothing of the zoom: no import of it, no pixel ratio.
    for (const file of ["app/columns.ts", "app/Shell.tsx"]) {
      const code = readFileSync(`${process.cwd()}/src/${file}`, "utf8")
        .replace(/\/\*[\s\S]*?\*\//g, "")
        .replace(/\/\/.*$/gm, "");
      expect(code).not.toMatch(/devicePixelRatio|visualViewport|getZoom|useZoom|from "\.\/zoom"|\bzoom\b/i);
    }
    expect(readFileSync(`${process.cwd()}/src/app/Shell.tsx`, "utf8")).toMatch(/\(\) => window\.innerWidth\)/);
  });

  it("at 960x700 in 200% the tab row gives access to the spec actions without taking space from the text (T31)", async () => {
    resize(480, 350);
    useWorkspace.setState({ selectedSpecId: 5 });
    render(<App />);
    const panel = await screen.findByRole("tabpanel");
    await within(panel).findByText("Texto.");
    panel.scrollTop = 80;
    const disclosure = screen.getByRole("button", { name: "Estado e ações" });
    expect(disclosure.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByRole("group", { name: "Estado da spec" })).toBeNull();

    screen.getByRole("tab", { selected: true }).focus();
    tab();
    expect(document.activeElement).toBe(disclosure);
    // A native button's keyboard activation dispatches a click.
    fireEvent.click(disclosure);
    const strip = screen.getByRole("group", { name: "Estado da spec" });
    expect(document.getElementById(disclosure.getAttribute("aria-controls")!)?.contains(strip)).toBe(true);
    expect(disclosure.getAttribute("aria-expanded")).toBe("true");
    await screen.findByRole("radiogroup", { name: "Modo do arquivo" });
    tab();
    expect(document.activeElement).toBe(screen.getByRole("radio", { name: "Ler" }));
    press("Escape");
    expect(document.activeElement).toBe(disclosure);
    expect(disclosure.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByRole("group", { name: "Estado da spec" })).toBeNull();
    expect(screen.getByRole("tabpanel")).toBe(panel);
    expect(panel.scrollTop).toBe(80);
  });

  it("keeps focus and scroll while zooming across the short viewport limit (T31)", async () => {
    resize(640, 467);
    useWorkspace.setState({ selectedSpecId: 5 });
    render(<App />);
    const panel = await screen.findByRole("tabpanel");
    await within(panel).findByText("Texto.");
    expect(screen.queryByRole("button", { name: "Estado e ações" })).toBeNull();
    const more = screen.getByRole("button", { name: "Mais ações" });
    act(() => more.focus());
    panel.scrollTop = 80;

    resize(480, 350);
    const disclosure = screen.getByRole("button", { name: "Estado e ações" });
    expect(disclosure.getAttribute("aria-expanded")).toBe("true");
    expect(document.activeElement).toBe(more);
    press("Escape");
    expect(document.activeElement).toBe(disclosure);

    resize(640, 450);
    expect(screen.queryByRole("button", { name: "Estado e ações" })).toBeNull();
    expect(screen.getByRole("button", { name: "Mais ações" })).toBe(more);
    expect(document.activeElement).toBe(screen.getByRole("tab", { selected: true }));
    expect(screen.getByRole("tabpanel")).toBe(panel);
    expect(panel.scrollTop).toBe(80);
  });

  /** The spec of these tests with header metadata, so the strip has its "Metadados" toggle. */
  async function openWithMeta() {
    handlers["getSpec"] = () => ({ ...detail, header: [{ key: "Status", value: "aprovada", text: "aprovada", url: null, line: 7 }], headerFiles: ["spec.md"] });
    useWorkspace.setState({ selectedSpecId: 5 });
    render(<App />);
    const panel = await screen.findByRole("tabpanel");
    await within(panel).findByText("Texto.");
    return panel;
  }

  /** The strip as the app lays it out, for jsdom, which has none. The strip is as wide as the spec
   *  column: the window minus the docked columns (the sidebar's `w-[272px]`, the right column's
   *  own width), so at 960 px with the sidebar docked it has 688 px, not 960. The items and the
   *  actions get the widths measured in the app (WebKitGTK, 100%) for `demo=statusnogates`:
   *  "5/9 tarefas", "Próxima T6" (its title takes 181.7 px more, which the strip gives up first),
   *  "nenhum gate registrado", "1 erro 2 avisos", then "Visto", "Metadados" and "···". jsdom has no
   *  stylesheet, so the padding (2 × 20 px) and the gaps (12 px between items, 10 px between
   *  actions) are folded into those widths. The fold of the actions is decided in script; the
   *  wrap is CSS, which `lines()` repeats from the classes on the items (T16 review, round 2; T23).
   *  `data` swaps in another copy, with the widths (and the floors) measured for it in the app. */
  function modelStrip(data: StripData = NO_GATES) {
    const ITEMS = data.items;
    const TITLE = 181.7;
    const column = (): number => {
      const main = document.querySelector("main");
      let width = window.innerWidth;
      for (const col of main?.parentElement?.children ?? []) {
        if (col === main || !(col instanceof HTMLElement) || col.hidden || !col.classList.contains("flex-none")) continue;
        width -= col.style.width ? Number.parseFloat(col.style.width) : Number(/\bw-\[(\d+)px\]/.exec(col.className)?.[1] ?? 0);
      }
      return width;
    };
    const widthOf = (el: Element): number | null => {
      if (el.matches("[data-next-title]")) return TITLE;
      const item = el.getAttribute("data-status-item");
      if (item) return (ITEMS[item] ?? 0) + 12 + (item === "next" ? TITLE : 0);
      if (el.parentElement?.matches("[data-strip-actions]")) {
        if (el.querySelector("[data-more-menu]")) return 28;
        if (el.querySelector("[data-seen-menu]")) return 62.5 + 10;
        if (el.matches("button[aria-expanded]")) return 81.5 + 10;
      }
      return null;
    };
    const rect = Element.prototype.getBoundingClientRect;
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const width = widthOf(this);
      return width === null ? rect.call(this) : ({ width, height: 24, x: 0, y: 0, top: 0, left: 0, right: width, bottom: 24, toJSON: () => null } as DOMRect);
    });
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
      return this.hasAttribute("data-status-strip") ? column() - 40 : 0;
    });
    handlers["getSpecStatus"] = () => data.status;
    handlers["lintSpec"] = data.lint;
    /** The items as the browser breaks the line: each enters it with its flex basis, or with its
     *  floor when its basis is 0, its min-content: "Próxima Txx" for the next task; the icon and
     *  three letters for the gate, the icons and the numbers for the problem counts (measured in
     *  the app). The actions enter with their whole width ("···" alone once folded). The lines
     *  the strip takes: 1 when all of that fits in it. */
    const lines = (): number => {
      const strip = document.querySelector("[data-status-strip]")!;
      let used = 0;
      for (const el of strip.children) {
        const item = el.getAttribute("data-status-item");
        const classes = el.className.split(" ");
        if (item && !classes.includes("basis-0")) used += widthOf(el)!;
        else if (item === "next") used += ITEMS["next"]! + 12;
        else if (item) used += data.floors[item]! + 12;
        else for (const action of el.querySelector("[data-strip-actions]")?.children ?? []) used += widthOf(action) ?? 0;
      }
      return used <= column() - 40 + 0.5 ? 1 : 2;
    };
    /** The width the items and "···" need with every text whole: past the room, something wraps
     *  unless the gate and the problems give way (it did, before T23). */
    const whole = (): number => Object.values(ITEMS).reduce((sum, width) => sum + width + 12, 0) + 28;
    return { column, lines, whole };
  }

  type StripData = { items: Record<string, number>; floors: Record<string, number>; status: unknown; lint: () => unknown };
  /** `demo=statusnogates`: "5/9 tarefas", "Próxima T6", "nenhum gate registrado", "1 erro 2 avisos". */
  const NO_GATES: StripData = {
    items: { progress: 116.6, next: 97.8, gate: 163.2, problems: 129.5 },
    floors: { gate: 60, problems: 70.2 },
    status: { tasks: { kind: "read", done: 5, total: 9, next: { id: "T6", title: "Medir o limite por cliente no acme_gateway", line: 40 } }, gate: { kind: "missing" } },
    lint: () => ({ problems: [], warnings: [], files: [], errorCount: 1, warningCount: 2 }),
  };
  const LAST_GATE = { line: 3, ts: "2026-11-30T10:00:00Z", level: "bill", cmd: "cargo test" };
  /** acme-142 of the fixtures, where the T23 reports came from: "progresso indisponível neste
   *  projeto", "Último gate aprovado f6a7b8c9…", "5 avisos". */
  const ACME_142: StripData = {
    items: { progress: 234.1, gate: 223, problems: 73.2 },
    floors: { gate: 60, problems: 37.1 },
    status: { tasks: { kind: "notApplicable" }, gate: { kind: "read", runs: 2, last: { ...LAST_GATE, outcome: "passed", head: "f6a7b8c9d0e1", status: "pass" } } },
    lint: () => ({ problems: [], warnings: [], files: [], errorCount: 0, warningCount: 5 }),
  };
  /** `demo=statuslintunavailable`: "5/9 tarefas", "Próxima T6", "Último gate falho 0f3c2a9e…",
   *  "lint indisponível". */
  const LINT_DOWN: StripData = {
    items: { progress: 116.6, next: 97.8, gate: 197.8, problems: 115.8 },
    floors: { gate: 60, problems: 60 },
    status: { tasks: NO_GATES.status && (NO_GATES.status as { tasks: unknown }).tasks, gate: { kind: "read", runs: 3, last: { ...LAST_GATE, outcome: "failed", head: "0f3c2a9e5b7d41c8a6e2f90b1d3c5e7a9b0c2d4e", status: "fail" } } },
    lint: () => {
      throw { code: "index_busy", message: "index busy: database is locked" };
    },
  };

  describe("with the strip laid out as in the app (T16 review, round 2)", () => {
    afterEach(() => {
      vi.restoreAllMocks();
      delete handlers["getSpecStatus"];
      delete handlers["lintSpec"];
    });

    it("at 960x700 in 100% the sidebar leaves the strip 688 px: the metadata line starts open, and Visto and Metadados go into ···", async () => {
      resize(960, 700);
      const { column } = modelStrip();
      await openWithMeta();
      expect(column()).toBe(688);
      const strip = screen.getByRole("group", { name: "Estado da spec" });
      await within(strip).findByRole("button", { name: /^1 erro e 2 avisos/ });
      expect(screen.getByRole("group", { name: "Metadados da spec" })).toBeTruthy();
      // The items without the title and the actions need 747 px; the strip has 648 inside.
      await waitFor(() => expect(within(strip).queryByRole("button", { name: /Visto/ })).toBeNull());
      expect(within(strip).queryByRole("button", { name: /metadados/ })).toBeNull();
      expect(within(strip).getByRole("button", { name: "Mais ações" })).toBeTruthy();
      // Without the title the items and "···" need 583 px: one line, and the title gets the
      // remaining 65 px. The whole title is in the item's name.
      expect(within(strip).getByRole("img", { name: /^Próxima tarefa: T6, Medir o limite por cliente no acme_gateway\./ })).toBeTruthy();
    });

    it("at 960x700 in 100% with the sidebar collapsed the strip has 920 px inside: Visto and Metadados stay on its line, the title gives way first", async () => {
      navigation = { ...saved, layout: { sidebarCollapsed: true, rightCollapsed: false } };
      resize(960, 700);
      const { column } = modelStrip();
      await openWithMeta();
      await waitFor(() => expect(column()).toBe(960));
      const strip = screen.getByRole("group", { name: "Estado da spec" });
      await within(strip).findByRole("button", { name: /^1 erro e 2 avisos/ });
      // 747 px without the title fit in 920; with the whole title (929 px) they would not: the
      // title is cut, the actions stay inline.
      expect(within(strip).getByRole("button", { name: "Visto: marcar esta spec ou o projeto" })).toBeTruthy();
      expect(within(strip).getByRole("button", { name: "Ocultar os metadados da spec" }).getAttribute("aria-expanded")).toBe("true");
      // Docking the sidebar back narrows the strip to 688 px and the actions fold. (jsdom has no
      // ResizeObserver: the resize event stands for the one the app gets from the strip.)
      act(() => useColumns.getState().setCollapsed("side", false));
      resize(960, 700);
      expect(column()).toBe(688);
      await waitFor(() => expect(within(strip).queryByRole("button", { name: /Visto/ })).toBeNull());
    });

    // The cases of the T23 report, where "···" went alone to a second line: the actions were in
    // "···", but the items with their whole text and "···" did not fit. Now the gate and the
    // problems give way (an ellipsis) before anything wraps; measured in the app, one line each.
    it.each([
      { zoom: "100% at 1120x700", width: 1120, height: 700, data: ACME_142, room: 560, problems: /^0 erros e 5 avisos/ },
      { zoom: "110% at 960x700", width: 873, height: 636, data: ACME_142, room: 561, problems: /^0 erros e 5 avisos/ },
      { zoom: "110% at 1240x700", width: 1127, height: 636, data: ACME_142, room: 567, problems: /^0 erros e 5 avisos/ },
      { zoom: "150% at 960x700, lint unavailable", width: 640, height: 467, data: LINT_DOWN, room: 600, problems: /^Lint indisponível/ },
    ])("at $zoom the strip keeps one line with ··· at its end: the gate and the problems give way first (T23)", async ({ width, height, data, room, problems }) => {
      resize(width, height);
      const { column, lines, whole } = modelStrip(data);
      await openWithMeta();
      const strip = screen.getByRole("group", { name: "Estado da spec" });
      await within(strip).findByRole("button", { name: problems });
      // The right column docks once its content is there; jsdom has no ResizeObserver: the
      // resize event stands for the one the app gets from the strip.
      resize(width, height);
      expect(column() - 40).toBe(room);
      await waitFor(() => expect(within(strip).queryByRole("button", { name: /Visto/ })).toBeNull());
      expect(within(strip).getByRole("button", { name: "Mais ações" })).toBeTruthy();
      // With every text whole, the items and "···" need more than the room: "···" used to wrap.
      expect(whole()).toBeGreaterThan(room);
      expect(lines()).toBe(1);
    });

    it("below about 400 px of strip the items wrap, never cut at the edge (T23)", async () => {
      resize(420, 700);
      const { column, lines } = modelStrip(ACME_142);
      await openWithMeta();
      const strip = screen.getByRole("group", { name: "Estado da spec" });
      await within(strip).findByRole("button", { name: /^0 erros e 5 avisos/ });
      // "progresso indisponível neste projeto" (246 px), the gate's floor (72 px), the problems'
      // ("5" and its icon, 49 px) and "···": 395 px, more than the 380 px of the strip.
      expect(column() - 40).toBe(380);
      expect(lines()).toBe(2);
    });
  });

  it("at 960x700 in 150% the metadata line starts closed and Visto and Metadados go into ··· so the strip keeps one line (T16 review)", async () => {
    resize(640, 467);
    const panel = await openWithMeta();
    expect(screen.queryByRole("button", { name: "Estado e ações" })).toBeNull();
    expect(screen.queryByRole("group", { name: "Metadados da spec" })).toBeNull();
    const strip = screen.getByRole("group", { name: "Estado da spec" });
    // Only "···" is left at the end of the strip; it has the app's tooltip, not a native one.
    expect(within(strip).queryByRole("button", { name: /Visto/ })).toBeNull();
    expect(within(strip).queryByRole("button", { name: /metadados/ })).toBeNull();
    const more = within(strip).getByRole("button", { name: "Mais ações" });
    expect(tipOf(more)).toBe("Mais ações");
    expect(strip.querySelector("[title]")).toBeNull();
    expect(more.className).toContain("size-7");

    // By keyboard: ↑ opens on the last item, the metadata; Enter (a click) opens the line and
    // gives the focus back to "···".
    act(() => more.focus());
    press("ArrowUp");
    const menu = await screen.findByRole("menu", { name: "Ações da spec" });
    expect(within(menu).getAllByRole("menuitem").map((i) => i.textContent)).toEqual([
      "Ver o histórico da spec",
      "Exportar a spec",
      "Specs que citam ACME-7",
      "Marcar como não vistoEsta spec, nesta cópia",
      "Marcar tudo como vistoTodas as specs de acme, nesta cópia",
      "Mostrar os metadados da spec",
    ]);
    expect(within(menu).getAllByRole("separator")).toHaveLength(2);
    const show = within(menu).getByRole("menuitem", { name: "Mostrar os metadados da spec" });
    await waitFor(() => expect(document.activeElement).toBe(show));
    fireEvent.click(show);
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(more);
    expect(screen.getByRole("group", { name: "Metadados da spec" })).toBeTruthy();

    // The reader's choice wins over the window's height for the rest of the session.
    resize(960, 700);
    expect(screen.getByRole("group", { name: "Metadados da spec" })).toBeTruthy();
    expect(within(strip).getByRole("button", { name: "Ocultar os metadados da spec" })).toBeTruthy();
    fireEvent.click(within(strip).getByRole("button", { name: "Ocultar os metadados da spec" }));
    resize(1280, 900);
    expect(screen.queryByRole("group", { name: "Metadados da spec" })).toBeNull();
    expect(screen.getByRole("tabpanel")).toBe(panel);
  });

  it("at 960x700 in 200% the strip under Estado e ações opens without the metadata line, with its actions in ··· (T16 review)", async () => {
    resize(480, 350);
    await openWithMeta();
    const disclosure = screen.getByRole("button", { name: "Estado e ações" });
    fireEvent.click(disclosure);
    const strip = screen.getByRole("group", { name: "Estado da spec" });
    expect(screen.queryByRole("group", { name: "Metadados da spec" })).toBeNull();
    expect(within(strip).queryByRole("button", { name: /Visto/ })).toBeNull();
    const more = within(strip).getByRole("button", { name: "Mais ações" });
    act(() => more.focus());
    press("ArrowDown");
    const menu = await screen.findByRole("menu", { name: "Ações da spec" });
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Mostrar os metadados da spec" }));
    expect(screen.getByRole("group", { name: "Metadados da spec" })).toBeTruthy();
    expect(document.activeElement).toBe(more);
    // Esc closes the disclosure and gives the focus back to it, as before (T31).
    press("Escape");
    expect(document.activeElement).toBe(disclosure);
    expect(screen.queryByRole("group", { name: "Estado da spec" })).toBeNull();
  });

  it("at 960x700 in 200% the open Estado e ações panel takes at most half of the column and scrolls on its own; its menus open in the window (T23)", async () => {
    resize(480, 350);
    const panel = await openWithMeta();
    const disclosure = screen.getByRole("button", { name: "Estado e ações" });
    fireEvent.click(disclosure);
    const controls = document.getElementById(disclosure.getAttribute("aria-controls")!)!;
    // Before T23 the panel had no cap: with the metadata line open it left the document 21 px.
    expect(controls.className).toBe(CONTROLS_PANEL);
    expect(CONTROLS_PANEL.split(" ")).toEqual(expect.arrayContaining(["max-h-[50%]", "overflow-y-auto", "flex-none"]));
    expect(controls.hasAttribute("data-controls-scroll")).toBe(true);
    // The document stays in the column under it, the only part that grows.
    expect(controls.parentElement!.contains(panel)).toBe(true);
    // "···" sits low in the window: its menu opens over the button, fixed in the window, so the
    // panel's own scroll never cuts it; it is never taller than the window.
    const more = within(controls).getByRole("button", { name: "Mais ações" });
    vi.spyOn(more, "getBoundingClientRect").mockReturnValue({ width: 28, height: 28, x: 440, y: 300, top: 300, left: 440, right: 468, bottom: 328, toJSON: () => null } as DOMRect);
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (this: HTMLElement) {
      return this.getAttribute("role") === "menu" ? 180 : 0;
    });
    try {
      fireEvent.click(more);
      const menu = await screen.findByRole("menu", { name: "Ações da spec" });
      await waitFor(() => expect(menu.style.position).toBe("fixed"));
      expect(menu.style.top).toBe(`${300 - 4 - 180}px`);
      expect(menu.style.right).toBe(`${480 - 468}px`);
      expect(menu.style.maxHeight).toBe(`${350 - 116 - 4}px`);
      expect(menu.style.overflowY).toBe("auto");
    } finally {
      vi.restoreAllMocks();
    }
    press("Escape");
    // In a taller window the panel is the plain strip again, and the menu keeps its own place.
    fireEvent.click(disclosure);
    resize(640, 467);
    expect(screen.queryByRole("button", { name: "Estado e ações" })).toBeNull();
    const strip = screen.getByRole("group", { name: "Estado da spec" });
    expect(strip.closest("[data-controls-scroll]")).toBeNull();
    fireEvent.click(within(strip).getByRole("button", { name: "Mais ações" }));
    expect((await screen.findByRole("menu", { name: "Ações da spec" })).style.position).toBe("");
  });

  it("in a short window Ler / Editar / Dividir sit next to the tabs, and the focus follows them across the limit (T16 review)", async () => {
    resize(640, 467);
    const panel = await openWithMeta();
    const row = () => screen.getByRole("tablist").parentElement!.parentElement!;
    const modes = await screen.findByRole("radiogroup", { name: "Modo do arquivo" });
    // Next to the tabs, before the strip, in the tab order too: tabs, modes, strip.
    expect(row().contains(modes)).toBe(true);
    const strip = screen.getByRole("group", { name: "Estado da spec" });
    expect(modes.compareDocumentPosition(strip) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    const read = within(modes).getByRole("radio", { name: "Ler" });
    expect(read.getAttribute("aria-checked")).toBe("true");
    act(() => read.focus());
    panel.scrollTop = 80;
    const ler = () => within(screen.getByRole("radiogroup", { name: "Modo do arquivo" })).getByRole("radio", { name: "Ler" });

    // At 200% the disclosure takes the place next to the tabs, with the switch under it (T31): it
    // opens so the switch keeps the focus, and Esc closes it as before.
    resize(480, 350);
    const disclosure = screen.getByRole("button", { name: "Estado e ações" });
    expect(row().contains(disclosure)).toBe(true);
    expect(disclosure.getAttribute("aria-expanded")).toBe("true");
    const under = screen.getByRole("radiogroup", { name: "Modo do arquivo" });
    expect(document.getElementById(disclosure.getAttribute("aria-controls")!)?.contains(under)).toBe(true);
    expect(document.activeElement).toBe(ler());
    press("Escape");
    expect(document.activeElement).toBe(disclosure);
    expect(disclosure.getAttribute("aria-expanded")).toBe("false");

    // Back to 150%, then to a tall window: the switch takes its own line again and keeps the focus.
    resize(640, 467);
    act(() => ler().focus());
    resize(960, 700);
    expect(row().contains(screen.getByRole("radiogroup", { name: "Modo do arquivo" }))).toBe(false);
    expect(document.activeElement).toBe(ler());
    resize(640, 467);
    expect(row().contains(screen.getByRole("radiogroup", { name: "Modo do arquivo" }))).toBe(true);
    expect(document.activeElement).toBe(ler());
    expect(screen.getByRole("tabpanel")).toBe(panel);
    expect(panel.scrollTop).toBe(80);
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
    expect(updateNavigation).not.toHaveBeenCalled();

    // An explicit click on collapse is written, keeping the rest of navigation.json.
    fireEvent.click(screen.getByRole("button", { name: "Recolher barra lateral" }));
    expect(sideBox().hidden).toBe(true);
    await settled();
    expect(updateNavigation).toHaveBeenCalledTimes(1);
    expect(updateNavigation).toHaveBeenLastCalledWith({ layout: { sidebarCollapsed: true, rightCollapsed: false } });
    expect(navigation).toEqual({ ...saved, layout: { sidebarCollapsed: true, rightCollapsed: false } });

    // Narrow again: the drawer opens and closes without touching the choice.
    resize(700);
    press("b", { ctrl: true });
    expect(screen.getByRole("dialog", { name: "Projetos e specs" })).toBeTruthy();
    press("Escape");
    resize(1440);
    expect(sideBox().hidden).toBe(true);
    await settled();
    expect(updateNavigation).toHaveBeenCalledTimes(1);

    // The shortcut is an explicit choice too: showing it again is written.
    press("b", { ctrl: true });
    expect(sideBox().hidden).toBe(false);
    await settled();
    expect(updateNavigation).toHaveBeenCalledTimes(2);
    expect(navigation.layout).toEqual({ sidebarCollapsed: false, rightCollapsed: false });
  });

  it("the saved choice is applied on start (LAY-05)", async () => {
    navigation = { ...saved, layout: { sidebarCollapsed: false, rightCollapsed: true } };
    renderShell();
    await waitFor(() => expect(rightBox().hidden).toBe(true));
    expect(sideBox().hidden).toBe(false);
    expect(screen.getByRole("button", { name: "Mostrar painel de contexto" })).toBeTruthy();
    expect(useColumns.getState().collapsed).toEqual({ side: false, right: true });
    expect(updateNavigation).not.toHaveBeenCalled();
  });

  it("the collapse buttons have an aria-label and show their shortcut (LAY-07)", () => {
    renderShell();
    const side = screen.getByRole("button", { name: "Recolher barra lateral" });
    expect(tipOf(side)).toBe("Recolher barra lateral (Ctrl+B)");
    expect(side.getAttribute("aria-keyshortcuts")).toBe("Control+B");
    expect(side.getAttribute("aria-controls")).toBe("shell-side");
    const right = screen.getByRole("button", { name: "Recolher painel de contexto" });
    expect(tipOf(right)).toBe("Recolher painel de contexto (Ctrl+Shift+B)");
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
    expect(updateNavigation).not.toHaveBeenCalled();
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

  it("the drawer starts with 'Precisa de mim', which brings the queue back; the back arrow too (A2b)", async () => {
    window.innerWidth = 640;
    useWorkspace.setState({ selectedSpecId: null });
    const { useNavigation } = await import("../features/navigation/store");
    useNavigation.setState({ back: [], forward: [] });
    render(<App />);
    await screen.findByRole("heading", { name: "Precisa de mim" });
    press("b", { ctrl: true });
    let drawer = screen.getByRole("dialog", { name: "Projetos e specs" });
    // First control of the drawer, past its close bar; selected while the queue shows.
    const entry = within(drawer).getByRole("button", { name: "Precisa de mim" });
    expect(document.activeElement).toBe(entry);
    expect(entry.getAttribute("aria-current")).toBe("page");
    expect(entry.getAttribute("aria-keyshortcuts")).toBe("Alt+Home");
    fireEvent.click(await within(drawer).findByText("ACME-7"));
    await waitFor(() => expect(useSpecView.getState().detail).not.toBeNull());
    expect(screen.queryByRole("heading", { name: "Precisa de mim" })).toBeNull();
    // The queue was the previous view: the back arrow is enabled and returns to it.
    const back = screen.getByRole("button", { name: "Voltar (Alt+←)" }) as HTMLButtonElement;
    expect(back.disabled).toBe(false);
    fireEvent.click(back);
    await screen.findByRole("heading", { name: "Precisa de mim" });
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    // Forward to the spec, then the entry of the drawer brings the queue back.
    fireEvent.click(screen.getByRole("button", { name: "Avançar (Alt+→)" }));
    await waitFor(() => expect(useSpecView.getState().detail).not.toBeNull());
    press("b", { ctrl: true });
    drawer = screen.getByRole("dialog", { name: "Projetos e specs" });
    const again = within(drawer).getByRole("button", { name: "Precisa de mim" });
    expect(again.getAttribute("aria-current")).toBeNull();
    fireEvent.click(again);
    await screen.findByRole("heading", { name: "Precisa de mim" });
    expect(screen.queryByRole("dialog", { name: "Projetos e specs" })).toBeNull();
    // The spec it left is a step back.
    expect(useNavigation.getState().back.at(-1)).toMatchObject({ specId: 5 });
    // Alt+Home from a spec does the same.
    fireEvent.click(screen.getByRole("button", { name: "Voltar (Alt+←)" }));
    await waitFor(() => expect(useSpecView.getState().detail).not.toBeNull());
    press("Home", { alt: true });
    await screen.findByRole("heading", { name: "Precisa de mim" });
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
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
    expect(updateNavigation).not.toHaveBeenCalled();
  });
});

// ---------------------------------------------------------------------------------------------
// T29: polish from rounds 2 and 3 of the lote 1 review.

const toggleOf = (column: "side" | "right") => document.querySelector<HTMLButtonElement>(`header button[aria-controls="shell-${column}"]`) as HTMLButtonElement;

describe("header tooltips (T29: the native one outlived the click and covered the panel's ✕)", () => {
  afterEach(() => {
    hideTooltip();
    vi.useRealTimers();
  });
  const shown = () => document.querySelector<HTMLElement>("[data-tooltip]");

  it.each([
    ["side", "Mostrar barra lateral (Ctrl+B)"],
    ["right", "Mostrar painel de contexto (Ctrl+Shift+B)"],
  ] as const)("a %s toggle tooltip shown by a hover is gone once its click opens the panel, and stays gone", (column, text) => {
    vi.useFakeTimers();
    window.innerWidth = 640;
    renderShell();
    const button = toggleOf(column);
    expect(button.hasAttribute("title")).toBe(false);
    fireEvent.pointerEnter(button);
    act(() => vi.advanceTimersByTime(TIP_DELAY + 400));
    expect(shown()?.textContent).toBe(text);
    fireEvent.pointerDown(button);
    fireEvent.click(button);
    expect(screen.getByRole("dialog")).toBeTruthy();
    act(() => vi.advanceTimersByTime(5000));
    expect(shown()).toBeNull();
    expect(button.hasAttribute("title")).toBe(false);
  });

  it("a tooltip about to show is cancelled when a shortcut opens the panel under the pointer", () => {
    vi.useFakeTimers();
    window.innerWidth = 640;
    renderShell();
    fireEvent.pointerEnter(toggleOf("right"));
    act(() => vi.advanceTimersByTime(TIP_DELAY / 2));
    act(() => press("B", { ctrl: true, shift: true }));
    act(() => vi.advanceTimersByTime(5000));
    expect(screen.getByRole("dialog")).toBeTruthy();
    expect(shown()).toBeNull();
  });

  it("Esc and a press anywhere close a shown tooltip; leaving the button too", () => {
    vi.useFakeTimers();
    renderShell();
    const button = toggleOf("side");
    const showIt = () => {
      hover(button);
      act(() => vi.advanceTimersByTime(TIP_DELAY + 10));
      expect(shown()).not.toBeNull();
    };
    showIt();
    act(() => press("Escape"));
    expect(shown()).toBeNull();
    fireEvent.pointerLeave(button);
    act(() => vi.advanceTimersByTime(1000));
    showIt();
    fireEvent.pointerDown(document.body);
    expect(shown()).toBeNull();
    fireEvent.pointerLeave(button);
    act(() => vi.advanceTimersByTime(1000));
    showIt();
    fireEvent.pointerLeave(button);
    expect(shown()).toBeNull();
  });

  // T29r5: Esc closed the panel, the focus went back to its toggle, and the toggle's tooltip came
  // up and stayed. WebKit refreshes the hover after a layout change: it sends pointerover (so
  // React's pointerenter) to whatever lies under the resting pointer, with a move at the same
  // point. Only a pointer that really moves shows a tooltip; the focus never does.
  const at = (n: number) => ({ screenX: n, screenY: n, clientX: n, clientY: n });

  it("a panel closed by Esc hands the focus back to its toggle with no tooltip, though WebKit refreshes the hover in place", () => {
    vi.useFakeTimers();
    window.innerWidth = 640;
    renderShell();
    const button = toggleOf("right");
    fireEvent.pointerMove(button, at(10));
    fireEvent.pointerEnter(button, at(12));
    fireEvent.pointerMove(button, at(12));
    act(() => vi.advanceTimersByTime(TIP_DELAY + 10));
    expect(shown()?.textContent).toBe("Mostrar painel de contexto (Ctrl+Shift+B)");
    fireEvent.pointerDown(button, at(12));
    fireEvent.click(button, at(12));
    expect(screen.getByRole("dialog")).toBeTruthy();
    act(() => press("Escape"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(button);
    // The hover refresh: an enter on the toggle and a move at the point the pointer rests on.
    fireEvent.pointerEnter(button, at(12));
    fireEvent.pointerMove(button, at(12));
    act(() => vi.advanceTimersByTime(5000));
    expect(shown()).toBeNull();
    // Once the hand moves on the toggle, its tooltip is back.
    fireEvent.pointerMove(button, at(14));
    act(() => vi.advanceTimersByTime(TIP_DELAY + 10));
    expect(shown()?.textContent).toBe("Mostrar painel de contexto (Ctrl+Shift+B)");
  });

  it("a focus moved by code, or by Tab, shows no tooltip, even with a hover refreshed in place", () => {
    vi.useFakeTimers();
    renderShell();
    const button = toggleOf("side");
    act(() => button.focus());
    fireEvent.pointerEnter(button, at(30));
    fireEvent.pointerMove(button, at(30));
    act(() => vi.advanceTimersByTime(5000));
    expect(shown()).toBeNull();
    act(() => tab());
    act(() => vi.advanceTimersByTime(5000));
    expect(shown()).toBeNull();
  });

  it("a shown tooltip goes once the pointer moves onto another button, even with no pointerleave", () => {
    vi.useFakeTimers();
    renderShell();
    const button = toggleOf("side");
    hover(button);
    act(() => vi.advanceTimersByTime(TIP_DELAY + 10));
    expect(shown()).not.toBeNull();
    fireEvent.pointerMove(screen.getByRole("button", { name: "acme top" }), at(400));
    expect(shown()).toBeNull();
    act(() => vi.advanceTimersByTime(5000));
    expect(shown()).toBeNull();
  });
});

describe("adaptive layout (B7), review polish (T29)", () => {
  it("an open panel or drawer dims the header and the status bar with the rest of the window, under the panel", () => {
    window.innerWidth = 640;
    renderShell();
    expect(document.querySelector("[data-shell-backdrop]")).toBeNull();
    for (const [open, box] of [
      [() => press("B", { ctrl: true, shift: true }), rightBox],
      [() => press("b", { ctrl: true }), sideBox],
    ] as const) {
      open();
      const backdrop = document.querySelector<HTMLElement>("[data-shell-backdrop]") as HTMLElement;
      const header = document.querySelector("header") as HTMLElement;
      const footer = document.querySelector("footer") as HTMLElement;
      // One backdrop over the whole window, header and status bar included, not just the middle row.
      expect(backdrop.className.split(" ")).toEqual(expect.arrayContaining(["fixed", "inset-0", "z-30", "bg-scrim"]));
      expect(backdrop.parentElement?.contains(header)).toBe(true);
      expect(backdrop.parentElement?.contains(footer)).toBe(true);
      expect(header.contains(backdrop) || footer.contains(backdrop)).toBe(false);
      // Header and status bar sit under it (no stacking of their own) and do not respond.
      for (const el of [header, footer]) {
        expect(el.hasAttribute("inert")).toBe(true);
        expect(el.className).not.toMatch(/(^|\s)(z-|relative|absolute|fixed)/);
      }
      // The panel stays above the backdrop.
      expect(box().className.split(" ")).toContain("z-40");
      // A click on the dimmed header lands on the backdrop and closes the panel.
      fireEvent.mouseDown(backdrop);
      expect(screen.queryByRole("dialog")).toBeNull();
      expect(document.querySelector("[data-shell-backdrop]")).toBeNull();
    }
  });

  it.each([
    ["side", () => press("b", { ctrl: true }), "Mostrar barra lateral", "Ocultar barra lateral", "Ctrl+B"],
    ["right", () => press("B", { ctrl: true, shift: true }), "Mostrar painel de contexto", "Ocultar painel de contexto", "Ctrl+Shift+B"],
  ] as const)("the %s toggle says Ocultar while its panel is open, with aria-expanded to match", (column, open, show, hide, keys) => {
    window.innerWidth = 640;
    renderShell();
    const button = toggleOf(column);
    expect([button.getAttribute("aria-label"), button.getAttribute("aria-expanded"), tipOf(button)]).toEqual([show, "false", `${show} (${keys})`]);
    open();
    expect(screen.getByRole("dialog")).toBeTruthy();
    expect([button.getAttribute("aria-label"), button.getAttribute("aria-expanded")]).toEqual([hide, "true"]);
    press("Escape");
    expect([button.getAttribute("aria-label"), button.getAttribute("aria-expanded")]).toEqual([show, "false"]);
  });

  it.each([
    ["drawer closed by Esc", "side", () => press("b", { ctrl: true }), () => press("Escape")],
    ["panel closed by Esc", "right", () => press("B", { ctrl: true, shift: true }), () => press("Escape")],
    ["panel closed by the backdrop", "right", () => press("B", { ctrl: true, shift: true }), () => fireEvent.mouseDown(document.querySelector("[data-shell-backdrop]") as Element)],
    ["drawer closed by its button", "side", () => press("b", { ctrl: true }), () => fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Fechar painel" }))],
  ] as const)("opened by its shortcut with the focus on the body, a %s gives the focus to its toggle, never to the body", (_name, column, open, close) => {
    window.innerWidth = 640;
    renderShell();
    (document.activeElement as HTMLElement | null)?.blur();
    expect(document.activeElement).toBe(document.body);
    open();
    expect(screen.getByRole("dialog")).toBeTruthy();
    close();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(toggleOf(column));
    expect(toggleOf(column).closest("[inert], [hidden]")).toBeNull();
  });

  it("the breadcrumb gives the spec name priority at every width: the project collapses first", () => {
    render(
      <header className="@container">
        <TopBar crumbs={{ project: "acme-gateway-monorepo", spec: "acme-142-service-tokens" }} />
        <TooltipLayer />
      </header>,
    );
    const trail = screen.getByRole("navigation", { name: "Localização" });
    const project = trail.querySelector<HTMLElement>('[data-crumb="project"]') as HTMLElement;
    const spec = trail.querySelector<HTMLElement>('[data-crumb="spec"]') as HTMLElement;
    const separator = [...trail.querySelectorAll<HTMLElement>("span")].find((el) => el.textContent?.trim() === "/") as HTMLElement;
    const lead = trail.querySelector<HTMLElement>("[data-crumb-lead]") as HTMLElement;
    const classes = (el: HTMLElement) => el.className.split(" ");
    // Below L2 (the header is the container, as wide as the window) the project leaves the screen,
    // still read by screen readers, and the separator goes with it; the spec stays.
    expect(L2).toBe(800);
    expect(classes(project)).toContain("@max-[800px]:sr-only");
    expect(classes(separator)).toContain("@max-[800px]:hidden");
    expect(spec.className).not.toMatch(/sr-only|hidden/);
    // At every width (960 px and 100% too, T23) the project gives its width up before the spec
    // loses any: the spec never shrinks and is only capped, at the trail's width or, while the
    // project shows, at what is left beside its first letters (LZO-07); the project and its
    // separator share one box that shrinks and clips. A shrink
    // factor is not enough: 999 against 1 still took a fraction of a pixel from the spec, and
    // that shows its ellipsis.
    expect([...trail.children]).toEqual([lead, spec]);
    expect(lead.contains(project) && lead.contains(separator)).toBe(true);
    expect(classes(lead)).toEqual(expect.arrayContaining(["min-w-0", "overflow-hidden"]));
    expect(classes(spec)).toEqual(expect.arrayContaining(["flex-none", "max-w-[calc(100%-var(--crumb-lead))]", "@max-[800px]:max-w-full", "truncate"]));
    expect(classes(project)).toEqual(expect.arrayContaining(["min-w-0", "truncate"]));
    expect(classes(separator)).toContain("flex-none");
    expect(trail.className).not.toMatch(/(^|\s)gap-/);
    // Nothing is lost: the full trail stays in the spec's tooltip and in the accessible text.
    expect(tipOf(spec)).toBe("acme-gateway-monorepo / acme-142-service-tokens");
    expect(trail.textContent).toContain("acme-gateway-monorepo");
    expect(trail.textContent).toContain("acme-142-service-tokens");
    // The wordmark leaves its room to the trail too; the icon stays.
    expect(classes(screen.getByText("Quire"))).toContain("@max-[800px]:sr-only");
  });

  /** The value a Tailwind utility takes at a container width, read from the element's classes as
   *  Tailwind orders them: the bare class, then `@max-[N]` from the largest N down (the smallest
   *  that applies wins), then `@[N]` from the smallest up. `@max-[N]` applies below N, `@[N]`
   *  from N. Only the forms used in the top bar are read. */
  function utilityAt(el: Element, utility: "w" | "max-w" | "display", container: number): string | null {
    const picks: { order: number; value: string }[] = [];
    for (const cls of el.className.split(" ")) {
      const m = /^(?:@(max-)?\[(\d+)px\]:)?(.+)$/.exec(cls);
      if (!m) continue;
      const [, max, at, rest] = m as unknown as [string, string | undefined, string | undefined, string];
      const value =
        utility === "display"
          ? /^(hidden|inline|flex|inline-flex)$/.exec(rest)?.[1]
          : (new RegExp(`^${utility}-(\\[[^\\]]+\\]|\\d+)$`).exec(rest)?.[1] ?? undefined);
      if (!value) continue;
      if (at === undefined) picks.push({ order: 0, value });
      else if (max && container < Number(at)) picks.push({ order: 1e5 - Number(at), value });
      else if (!max && container >= Number(at)) picks.push({ order: 2e5 + Number(at), value });
    }
    return picks.sort((a, b) => a.order - b.order).at(-1)?.value ?? null;
  }

  /** A width value in px at a container width: `[12ch]` in the badge's mono 12 px (7.2 px per
   *  ch), `[clamp(Apx,Bcqw,Cpx)]`, or a spacing step such as `7` (28 px). */
  function pxOf(value: string, container: number): number {
    const ch = /^\[(\d+)ch\]$/.exec(value);
    if (ch) return Number(ch[1]) * 7.2;
    const clamp = /^\[clamp\((\d+)px,(\d+)cqw,(\d+)px\)\]$/.exec(value);
    if (clamp) return Math.min(Number(clamp[3]), Math.max(Number(clamp[1]), (Number(clamp[2]) * container) / 100));
    return Number(value) * 4;
  }

  it("at 960 px and 100% the spec name shows whole: below 1100 px of header the badge's branch takes 12ch and the search 14% (T23)", () => {
    useSpecView.setState({
      detail: { ...detail, spec: { ...detail.spec, instances: [{ ...instance, branch: "feat/acme-170-rate-limit" }] } },
    });
    try {
      render(
        <header className="@container">
          <TopBar crumbs={{ project: "acme_gateway", spec: "acme-142-service-tokens" }} actions={<InstanceBadge />} onFind={() => undefined} />
        </header>,
      );
      const branch = screen.getByText("feat/acme-170-rate-limit");
      const find = document.querySelector("[data-find-field]") as HTMLElement;
      const keys = document.querySelector("[data-find-keys]") as HTMLElement;
      // The model, with the widths measured in the app (WebKitGTK, 100%, T23f): the header's
      // container is its content box, the window minus 28 px of padding. The side toggle, the
      // brand, the arrows, the theme and preferences buttons, the right column's toggle and the
      // eight 12 px gaps take 470 px, and 326.6 px below 1100 px, where the brand takes only
      // its own width (LZO-07); the badge is its branch plus 44 px (icon, gap, padding,
      // border); "acme-142-service-tokens" needs 161.4 px, and 273.4 px with "acme_gateway" and
      // the separator; the branch needs 172.8 px (24ch). `trail` is the room with the badge whole.
      const OTHERS = 470;
      const OTHERS_NARROW = 326.6;
      const brand = screen.getByText("Quire").parentElement as HTMLElement;
      expect(brand.className.split(" ")).toEqual(expect.arrayContaining(["w-[204px]", "@max-[1100px]:w-auto"]));
      const SPEC = 161.4;
      const WHOLE = 273.4;
      const at = (container: number) => {
        const cap = utilityAt(branch, "max-w", container);
        const badge = 44 + Math.min(172.8, pxOf(cap ?? "", container));
        const search = pxOf(utilityAt(find, "w", container) ?? "", container);
        return { cap, search, keys: utilityAt(keys, "display", container), trail: container - (container < 1100 ? OTHERS_NARROW : OTHERS) - badge - search };
      };
      // 960 px at 100%: 932 px of header. Before T23f the branch took 20ch and the search 18%,
      // which left the trail 106.3 px and cut the name to "acme-142-ser…"; T23f left 191.6 px,
      // the name whole and the project cut; now 335 px, and both are whole (WebKitGTK, LZO-07).
      expect(at(932)).toMatchObject({ cap: "[12ch]", search: 140, keys: "hidden" });
      expect(Math.abs(at(932).trail - 335)).toBeLessThan(1);
      expect(at(932).trail).toBeGreaterThan(WHOLE);
      // 1120 px at 100%: 1092 px, still below 1100 px; the search is 14% (152.9 px), the shortcut
      // stays in its tooltip, and the name and the project are whole (482 px measured).
      expect(at(1092)).toMatchObject({ cap: "[12ch]", keys: "hidden" });
      expect(Math.abs(at(1092).search - 152.9)).toBeLessThan(1);
      expect(Math.abs(at(1092).trail - 482)).toBeLessThan(1);
      // From 1100 px of header nothing changed: 20ch, 18% and the shortcut, 34ch from 1200 px
      // (1280 px at 100%: 225.4 px of search in the app).
      expect(at(1100)).toMatchObject({ cap: "[20ch]", search: 198, keys: "inline" });
      expect(at(1252).cap).toBe("[34ch]");
      expect(Math.abs(at(1252).search - 225.4)).toBeLessThan(1);
      // 960 px at 110% is 872.7 px CSS (844.7 of header): the name had 104.8 px and was cut. Now
      // it is whole, and the badge gives the rest the project asks for (its branch goes from
      // 86 to 61 px, measured).
      expect(at(844.7).trail).toBeGreaterThan(SPEC);
      expect(at(844.7).trail).toBeLessThan(WHOLE);
      // Below L2 (640 px at 960 px and 150%) the compact layout is as before: 10ch, an icon.
      expect(at(612)).toMatchObject({ cap: "[10ch]", search: 28, keys: "hidden" });
    } finally {
      useSpecView.setState({ detail: null });
    }
  });

  it("at 960 px and 150% the icons at the right of the header never shrink: the trail gives its room up (LZO-01)", async () => {
    window.innerWidth = 640;
    useWorkspace.setState({ selectedSpecId: 5 });
    render(<App />);
    await within(await screen.findByRole("tabpanel")).findByText("Texto.");
    const header = document.querySelector("header") as HTMLElement;
    const trail = within(header).getByRole("navigation", { name: "Localização" });
    const items = [...header.children];
    const after = items.slice(items.indexOf(trail) + 1).filter((el) => !el.querySelector("[data-instance-trigger]") && el.getAttribute("role") !== "group");
    // The search, the theme, the preferences and the toggle of the right column.
    expect(after.length).toBeGreaterThanOrEqual(4);
    for (const el of after) {
      const cls = el.className.split(" ");
      expect(cls.includes("flex-none") || cls.includes("shrink-0"), el.getAttribute("aria-label") ?? el.className).toBe(true);
    }
    expect(trail.className.split(" ")).toEqual(expect.arrayContaining(["min-w-0", "flex-auto"]));
    expect(trail.className).not.toMatch(/flex-none|shrink-0/);
  });

  describe("the branch shrinks before the project (LZO-07)", () => {
    const BRANCH = "feat/acme-170-rate-limit-per-client-and-route-with-burst-window";
    const PROJECT = "acme_gateway_platform_services_monorepo";
    const renderHeader = (badge: number | null) => {
      const other = { ...instance, id: 11, path: "/ws/acme/.worktrees/acme-170/.specs/features/acme-7-layout", repoRoot: "/ws/acme/.worktrees/acme-170", branch: "main", kind: "worktree" as const };
      const instances = [{ ...instance, branch: BRANCH }, ...(badge === null ? [] : [other])];
      useSpecView.setState({ detail: { ...detail, spec: { ...detail.spec, instances, versionsBadge: badge } } });
      render(
        <>
          <header className="@container flex">
            <TopBar crumbs={{ project: PROJECT, spec: "acme-170-rate-limit" }} actions={<InstanceBadge />} onFind={() => undefined} />
          </header>
          <TooltipLayer />
        </>,
      );
      const header = document.querySelector("header") as HTMLElement;
      const trail = screen.getByRole("navigation", { name: "Localização" });
      const item = [...header.children].find((el) => el.contains(screen.getByText(BRANCH))) as HTMLElement;
      return { trail, item };
    };
    afterEach(() => useSpecView.setState({ detail: null }));

    /** The flex-shrink an element's classes give it (1 when none says otherwise). */
    const shrinkOf = (el: Element) => {
      const cls = el.className.split(" ");
      if (cls.includes("flex-none") || cls.includes("shrink-0")) return 0;
      const n = cls.map((c) => /^shrink-\[(\d+)\]$/.exec(c)?.[1]).find(Boolean);
      return n ? Number(n) : 1;
    };

    it.each([
      ["one copy", null],
      ["two versions", 2],
    ] as const)("with %s, the badge gives its room up first and keeps a few letters of the branch", (_name, badge) => {
      const { trail, item } = renderHeader(badge);
      // The trail asks for its natural width and the badge is what shrinks to give it: with a
      // zero basis (`flex-1`) and a rigid badge, the project got only what the branch left.
      expect(trail.className.split(" ")).toEqual(expect.arrayContaining(["min-w-0", "flex-auto"]));
      expect(shrinkOf(item)).toBeGreaterThanOrEqual(shrinkOf(trail) * 100_000);
      // The branch stops at 8 characters; only then does the project shrink.
      const floor = screen.getByText(BRANCH).parentElement as HTMLElement;
      expect(floor.style.getPropertyValue("--floor")).toBe("8ch");
      expect(floor.className).toContain("grid-cols-[minmax(var(--floor),max-content)]");
    });

    it("the project keeps a legible width next to a spec name of any length", () => {
      const { trail } = renderHeader(2);
      const spec = trail.querySelector('[data-crumb="spec"]') as HTMLElement;
      expect(trail.style.getPropertyValue("--crumb-lead")).toBe("calc(8ch + 22px)");
      expect(spec.className.split(" ")).toEqual(expect.arrayContaining(["max-w-[calc(100%-var(--crumb-lead))]", "@max-[800px]:max-w-full"]));
    });

    it("both full names are in the tooltips and in what a screen reader reads", () => {
      const { trail } = renderHeader(2);
      const project = trail.querySelector('[data-crumb="project"]') as HTMLElement;
      const trigger = screen.getByRole("button", { name: /cópias/ });
      expect(tipOf(project)).toBe(PROJECT);
      expect(tipOf(trigger)).toContain(BRANCH);
      // The tooltip is for the pointer. The text of the trail is whole in the page, and the
      // badge, reached with Tab, is described with the branch and the path.
      expect(project.textContent).toBe(PROJECT);
      expect(project.closest('[aria-hidden="true"]')).toBeNull();
      expect(trigger.tabIndex).toBe(0);
      expect(trigger.getAttribute("aria-description")).toContain(BRANCH);
    });
  });
});

describe("the notices in the right column (LZO-02, LZO-04)", () => {
  const OPEN = /Abrir o painel de problemas$/;
  beforeEach(() => {
    handlers["lintSpec"] = () => ({
      problems: [{ rule: "duplicate-id", severity: "error", file: "spec.md", line: 11, params: { id: "ACME-01", first: "8" } }],
      warnings: [{ scope: "projects.acme.lint", key: "duplicate-idd", code: "unknown_rule", value: "off" }],
      errorCount: 1,
      warningCount: 1,
    });
  });
  afterEach(() => {
    delete handlers["lintSpec"];
    useProblems.setState({ open: false, report: null, instanceId: null });
    useReferences.getState().closePanel();
    useTasks.setState({ view: null, selected: null });
  });
  async function openApp(width: number) {
    window.innerWidth = width;
    useWorkspace.setState({ selectedSpecId: 5 });
    render(<App />);
    await within(await screen.findByRole("tabpanel")).findByText("Texto.");
    return screen.findByRole("button", { name: OPEN });
  }
  /** The buttons of the right column that close something, by their name. */
  const closers = () => [...rightBox().querySelectorAll("button")].map((b) => b.getAttribute("aria-label") ?? "").filter((n) => n.startsWith("Fechar"));

  it.each([960, 738, 640])("at %i px a click on the count opens the panel at once, and Esc closes it and gives the focus back", async (width) => {
    const count = await openApp(width);
    act(() => count.focus());
    fireEvent.click(count);
    const panel = screen.getByRole("dialog", { name: "Painel de contexto" });
    expect(within(panel).getByRole("region", { name: "Problemas de estrutura" })).toBeTruthy();
    expect(panel.contains(document.activeElement)).toBe(true);
    press("Escape");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(count);
    expect(updateNavigation).not.toHaveBeenCalled();
  });

  it("with the column collapsed in a wide window, the click expands it", async () => {
    navigation = { ...saved, layout: { sidebarCollapsed: false, rightCollapsed: true } };
    const count = await openApp(1280);
    await waitFor(() => expect(rightBox().hidden).toBe(true));
    fireEvent.click(count);
    expect(rightBox().hidden).toBe(false);
    expect(screen.getByRole("region", { name: "Problemas de estrutura" })).toBeTruthy();
  });

  it("over the content the panel has one close button, and closing it leaves the outline for the next time", async () => {
    const count = await openApp(960);
    fireEvent.click(count);
    expect(closers()).toEqual(["Fechar painel"]);
    fireEvent.click(screen.getByRole("button", { name: "Fechar painel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    press("B", { ctrl: true, shift: true });
    expect(within(screen.getByRole("dialog")).getByRole("navigation", { name: "Seções do arquivo" })).toBeTruthy();
    expect(closers()).toEqual(["Fechar painel"]);
  });

  it("the references have one close button there too; docked, each keeps its own", async () => {
    const count = await openApp(960);
    act(() => useReferences.setState({ panel: { mode: "choose", key: "ACME-7", specs: [] } }));
    press("B", { ctrl: true, shift: true });
    expect(closers()).toEqual(["Fechar painel"]);
    resize(1280);
    expect(closers()).toEqual(["Fechar painel de citações"]);
    fireEvent.click(count);
    expect(closers()).toEqual(["Fechar painel de problemas"]);
  });

  it("the task detail goes back to the summary with an arrow, not with a second X", () => {
    window.innerWidth = 960;
    const view = { phases: [{ title: "Fase 1", done: 0, total: 1, tasks: [] }], details: [], done: 0, total: 1, next: null, checkbox: false, locked: null };
    useTasks.setState({ view: view as never, selected: "T1" });
    render(<Shell top={null} side={null} main={null} right={<TaskDetailPanel />} rightWidth={320} status={null} />);
    press("B", { ctrl: true, shift: true });
    expect(closers()).toEqual(["Fechar painel"]);
    fireEvent.click(screen.getByRole("button", { name: "Voltar ao resumo das tarefas" }));
    expect(useTasks.getState().selected).toBeNull();
    expect(screen.getByRole("dialog")).toBeTruthy();
  });
});
