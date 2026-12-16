// @vitest-environment jsdom
// T11 (REF-04, REF-05, REF-07, REF-08): references in the Ler mode, "Referenciado em" and back
// and forward, on the whole app with a mocked IPC.
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConfigView, ProjectSummary, RefTarget, RefUse, ResolvedRef, SpecDetail } from "../../lib/ipc";

const SPEC = "# ACME-142 — Tokens\n\n## Histórias\n\n1. QUANDO a ENTÃO b. <!-- TOK-01 -->\n2. QUANDO c ENTÃO d. <!-- TOK-02 -->\n";
const TASKS = "# Tarefas\n\nA T1 cobre TOK-01 e segue a AD-009.\n\nCódigo em `src/a.rs:3`.\n";

const instance = {
  id: 10,
  path: "/ws/acme_gateway/.specs/features/acme-142-service-tokens",
  repoRoot: "/ws/acme_gateway",
  branch: "main",
  kind: "checkout" as const,
  mtimeMs: 1,
  sameAsDefault: true,
  contentHash: "h",
  title: "ACME-142 — Tokens",
  status: null,
  issueUrl: null,
  progress: null,
};
const projects: ProjectSummary[] = [
  {
    id: 1,
    key: "k",
    name: "acme_gateway",
    alias: null,
    preset: "sdd",
    suggestedPreset: null,
    gitWarning: null,
    specs: [{ id: 5, folder: "acme-142-service-tokens", issueKey: "ACME-142", instances: [instance], defaultIndex: 0, versionsBadge: null }],
  },
];
const detail: SpecDetail = {
  project: { id: 1, name: "acme_gateway", displayName: "acme_gateway", preset: "sdd", issueUrlBase: null },
  spec: projects[0]!.specs[0]!,
  instanceIndex: 0,
  files: [],
  tabs: ["spec.md", "tasks.md"],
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

function target(kind: RefTarget["kind"], extra: Partial<RefTarget> = {}): RefTarget {
  return { kind, lines: [], specs: [], path: null, specFile: null, anchor: null, broken: null, fileLines: null, ...extra };
}
const refs: Record<string, ResolvedRef[]> = {
  "spec.md": [
    { key: "TOK-01", definition: true, line: 5, col: 0, target: target("requirement", { lines: [5] }) },
    { key: "TOK-02", definition: true, line: 6, col: 0, target: target("requirement", { lines: [6] }) },
  ],
  "tasks.md": [
    { key: "TOK-01", definition: false, line: 3, col: 0, target: target("requirement", { lines: [5] }) },
    { key: "AD-009", definition: false, line: 3, col: 0, target: target("broken", { broken: "missing_definition" }) },
    { key: "src/a.rs:3", definition: false, line: 5, col: 0, target: target("file", { path: "src/a.rs", lines: [3] }) },
  ],
};
const uses: RefUse[] = [
  { specId: 5, instanceId: 10, folder: "acme-142-service-tokens", issueKey: "ACME-142", project: "acme_gateway", otherProject: false, file: "spec.md", line: 5, definition: true, text: "1. QUANDO a ENTÃO b." },
  { specId: 5, instanceId: 10, folder: "acme-142-service-tokens", issueKey: "ACME-142", project: "acme_gateway", otherProject: false, file: "tasks.md", line: 3, definition: false, text: "A T1 cobre TOK-01" },
];

const opened = vi.fn();
const handlers: Record<string, (...a: unknown[]) => unknown> = {
  getConfig: () => config,
  getWatchStatus: () => ({ repos: 1, native: 1, polled: 0, pollIntervalMs: 3000, fallbacks: [], refused: [], error: null }),
  listProjects: () => projects,
  getSpec: () => detail,
  readFile: (_id, file) => {
    const text = file === "tasks.md" ? TASKS : SPEC;
    return { name: file, kind: "markdown", size: text.length, text, large: false };
  },
  referencesAt: (_id, file) => refs[file as string] ?? [],
  referencedBy: () => uses,
  evidenceChain: () => ({
    id: "TOK-01",
    tasks: [{ id: "T1", title: "Listar tokens", done: true, commits: ["abc1234"], line: 3 }],
    validation: [{ line: 5, result: "lista", evidence: "`src/a.rs:3`", status: "PASS" }],
    gates: [{ line: 1, commit: "abc1234", run: { ts: null, repo: null, level: "fase", cmd: null, cwd: null, head: "abc1234ff", exit: 0, status: "pass", duration_s: null, tail: [], outcome: "passed" } }],
    gap: null,
  }),
  openInDefaultApp: (...a) => opened(...a),
  openForEdit: (_id, name) => ({ name, text: name === "tasks.md" ? TASKS : SPEC, format: { bom: false, eol: "lf", mixed: false, finalNewline: true }, fingerprint: "1-a", locked: null, readOnly: false }),
  orphanTemps: () => [],
};
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy({}, { get: (_, name: string) => async (...a: unknown[]) => handlers[name]?.(...a) ?? null }),
  events: new Proxy({}, { get: () => ({ listen: async () => () => undefined }) }),
}));
vi.mock("../../lib/markdown/highlight", () => ({ highlight: async () => null, cachedHighlight: () => undefined, canHighlight: () => false }));

const { App } = await import("../../App");
const { useSpecView } = await import("../spec-view/store");
const { useWorkspace } = await import("../workspace/store");
const { useNavigation } = await import("../navigation/store");
const { useReferences } = await import("./store");
const { useEditor } = await import("../editor/store");
const { useUnsaved } = await import("../unsaved/store");

async function openTasks() {
  useSpecView.setState({ requestedTab: "tasks.md" });
  useWorkspace.setState({ selectedSpecId: 5 });
  render(<App />);
  await waitFor(() => expect(useSpecView.getState().file).toBe("tasks.md"));
  return screen.findByRole("button", { name: "Ir para TOK-01" }, { timeout: 5000 });
}

beforeEach(() => {
  useNavigation.setState({ back: [], forward: [] });
  useReferences.setState({ panel: null, uses: null, refs: [], instanceId: null, file: null });
  useUnsaved.setState({ pending: null, busy: false, error: null, needsMixed: false });
  useEditor.setState({ mode: "read", buffer: null, dirty: false, getText: null });
});
afterEach(cleanup);

describe("references in the Ler mode", () => {
  it("TOK-01 in tasks.md opens spec.md on the criterion; back returns", async () => {
    const link = await openTasks();
    fireEvent.click(link);
    await waitFor(() => expect(useSpecView.getState().file).toBe("spec.md"));
    // The criterion's line is highlighted, and its id chip is there.
    await waitFor(() => expect(document.querySelector(".ref-flash")?.getAttribute("data-src")).toBe("5"));
    expect(await screen.findByRole("button", { name: "Ver onde TOK-01 é citado" })).toBeTruthy();
    expect(useNavigation.getState().back).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "Voltar (Alt+←)" }));
    await waitFor(() => expect(useSpecView.getState().file).toBe("tasks.md"));
    expect(useNavigation.getState().forward).toHaveLength(1);
    // Forward by keyboard.
    fireEvent.keyDown(window, { key: "ArrowRight", altKey: true });
    await waitFor(() => expect(useSpecView.getState().file).toBe("spec.md"));
  });

  it("a broken reference does not navigate and says why", async () => {
    await openTasks();
    expect(screen.queryByRole("button", { name: /AD-009/ })).toBeNull();
    const broken = document.querySelector(".ref-broken");
    expect(broken?.textContent).toContain("AD-009");
    expect(broken?.textContent).toContain("(referência quebrada: não está definido)");
    fireEvent.click(broken as Element);
    expect(useSpecView.getState().file).toBe("tasks.md");
  });

  it("the id chip opens Referenciado em, and a row leads to its line", async () => {
    const link = await openTasks();
    fireEvent.click(link);
    fireEvent.click(await screen.findByRole("button", { name: "Ver onde TOK-01 é citado" }));
    const panel = await screen.findByRole("region", { name: "Onde TOK-01 é citado" });
    expect(panel.textContent).toContain("spec.md:5");
    expect(panel.textContent).toContain("definição");
    fireEvent.click(screen.getByRole("button", { name: /tasks\.md:3/ }));
    await waitFor(() => expect(useSpecView.getState().file).toBe("tasks.md"));
  });

  it("going back with unsaved changes asks first; Cancelar keeps everything", async () => {
    const link = await openTasks();
    fireEvent.click(link);
    await waitFor(() => expect(useSpecView.getState().file).toBe("spec.md"));
    act(() => useEditor.setState({ dirty: true, buffer: { instanceId: 10, name: "spec.md", savedText: SPEC, base: "1-a", format: null, readOnly: false, locked: null } as never }));
    fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
    expect(await screen.findByRole("alertdialog")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(useSpecView.getState().file).toBe("spec.md");
    expect(useNavigation.getState().back).toHaveLength(1);
  });

  it("a criterion's chain leads to its task (REF-06)", async () => {
    const link = await openTasks();
    fireEvent.click(link);
    fireEvent.click(await screen.findByRole("button", { name: "Ver onde TOK-01 é citado" }));
    const chain = await screen.findByRole("region", { name: "Da spec à evidência" });
    expect(chain.textContent).toContain("T1 Listar tokens");
    expect(chain.textContent).toContain("validation.md:5");
    expect(chain.textContent).toContain("gates.jsonl:1");
    fireEvent.click(screen.getByRole("button", { name: /T1 Listar tokens/ }));
    await waitFor(() => expect(useSpecView.getState().file).toBe("tasks.md"));
  });

  it("a path of code offers to open or copy it (REF-09)", async () => {
    opened.mockReset();
    await openTasks();
    fireEvent.click(await screen.findByRole("button", { name: "src/a.rs:3: abrir ou copiar" }));
    const menu = screen.getByRole("menu");
    expect(menu.textContent).toContain("Copiar src/a.rs:3");
    fireEvent.click(screen.getByRole("menuitem", { name: "Abrir no aplicativo padrão" }));
    await waitFor(() => expect(opened).toHaveBeenCalledWith(10, "src/a.rs"));
    expect(useSpecView.getState().file).toBe("tasks.md");
  });

  it("another file never shows the references of the previous one, even for a moment", async () => {
    useReferences.setState({ instanceId: 10, file: "spec.md", refs: refs["spec.md"]! });
    const loading = useReferences.getState().load(10, "tasks.md");
    // Before the index answers: the definitions of spec.md (lines of spec.md) are gone.
    expect(useReferences.getState().file).toBe("tasks.md");
    expect(useReferences.getState().refs).toEqual([]);
    await loading;
    expect(useReferences.getState().refs).toEqual(refs["tasks.md"]);
    // A reload of the same file keeps what it has until the new answer.
    const again = useReferences.getState().load(10, "tasks.md");
    expect(useReferences.getState().refs).toEqual(refs["tasks.md"]);
    await again;
  });
});

// The outline after a jump (AJU-02). jsdom has no layout: each source line is 100px tall, the
// reading column shows 900px of the file and, as in the app, a change of its position is told by
// a scroll event.
describe("the outline after a jump by reference (AJU-02)", () => {
  const LONG = [
    "# ACME-142 — Tokens",
    "",
    "Abertura. <!-- TOK-00 -->",
    "",
    "## Contexto",
    ...Array.from({ length: 14 }, () => ""),
    "## Regras", // line 20
    "",
    "1. QUANDO a ENTÃO b. <!-- TOK-01 -->",
    ...Array.from({ length: 17 }, () => ""),
    "## Limites", // line 40
    "",
    "#### Detalhe",
    "",
    "1. QUANDO c ENTÃO d. <!-- TOK-02 -->",
    "",
  ].join("\n");
  const LINE = 100;
  const VIEW = 900;
  const usual = handlers["readFile"]!;
  let position = 0;

  const lineOf = (el: Element): number | null => {
    const of = el.closest("[data-src], [data-line]") ?? el.querySelector("[data-src], [data-line]");
    const n = of?.getAttribute("data-src") ?? of?.getAttribute("data-line");
    return n ? Number(n) : null;
  };
  const isColumn = (el: Element) => el.querySelector(".md") !== null && el.matches("[tabindex]");

  beforeEach(() => {
    position = 0;
    handlers["readFile"] = (id, file) => (file === "spec.md" ? { name: file, kind: "markdown", size: LONG.length, text: LONG, large: false } : usual(id, file));
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const line = isColumn(this) || !this.closest(".md") ? null : lineOf(this);
      const top = line === null ? 0 : (line - 1) * LINE - position;
      return { top, bottom: top + 20, left: 0, right: 0, width: 0, height: 20, x: 0, y: top, toJSON: () => ({}) } as DOMRect;
    });
    vi.spyOn(Element.prototype, "getClientRects").mockImplementation(() => [{}] as unknown as DOMRectList);
    vi.spyOn(Element.prototype, "clientHeight", "get").mockImplementation(function (this: Element) {
      return isColumn(this) ? VIEW : 0;
    });
    vi.spyOn(Element.prototype, "scrollTop", "get").mockImplementation(function (this: Element) {
      return isColumn(this) ? position : 0;
    });
    vi.spyOn(Element.prototype, "scrollTop", "set").mockImplementation(function (this: Element, to: number) {
      if (!isColumn(this)) return;
      const next = Math.min(Math.max(0, to), LONG.split("\n").length * LINE - VIEW);
      if (next === position) return;
      position = next;
      setTimeout(() => act(() => void this.dispatchEvent(new Event("scroll"))));
    });
  });
  afterEach(() => {
    handlers["readFile"] = usual;
    vi.restoreAllMocks();
  });

  const column = () => document.querySelector(".md")?.closest("[tabindex]") as HTMLElement;
  const marked = () => document.querySelector('[aria-current="location"]')?.textContent ?? null;
  /** Lets the jump, its frame and the scroll events end. */
  const settled = () => act(async () => void (await new Promise((r) => setTimeout(r, 120))));

  async function followTo(line: number) {
    await openTasks();
    act(() => void useReferences.getState().follow({ ...refs["tasks.md"]![0]!, target: target("requirement", { lines: [line] }) }));
    await waitFor(() => expect(document.querySelector(".ref-flash")).toBeTruthy());
    await settled();
  }

  it("marks the section of the line, though the line sits in the middle of the column", async () => {
    await followTo(22);
    // "Regras" (line 20) is in view but below the top, where "Contexto" still is.
    expect(position).toBe(2100 - (VIEW - 20) / 2);
    expect(marked()).toBe("Regras");
  });

  it("marks the last section, which can not reach the top of the column", async () => {
    await followTo(44);
    // The line is under a heading the outline does not list: its section is the one above it.
    expect(marked()).toBe("Limites");
  });

  it("the line before the first section marks the first one, as at the top of the file", async () => {
    await followTo(3);
    expect(marked()).toBe("Contexto");
  });

  it("follows the reader again from the first scroll on", async () => {
    await followTo(22);
    column().scrollTop = position - 10;
    await settled();
    expect(marked()).toBe("Contexto");
    column().scrollTop = 2000;
    await settled();
    expect(marked()).toBe("Regras");
  });

  it("a section chosen in the outline near the end stays marked", async () => {
    await followTo(22);
    fireEvent.click(screen.getByRole("button", { name: "Limites" }));
    await settled();
    expect(marked()).toBe("Limites");
  });
});
