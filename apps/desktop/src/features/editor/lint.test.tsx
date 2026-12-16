// @vitest-environment jsdom
// SKI-45: the structure lint while editing (LED-01..LED-06), on the whole app over a fake disk.
// The fake lint reads that disk, as the real one does: a line with ERR, WARN or INFO is a problem.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import type { ConfigView, EditableFile, LintReport, Problem, ProjectSummary, SpecDetail, TextFormat } from "../../lib/ipc";
import type { SaveInput } from "../../lib/ipc/bindings";
import { tipOf } from "../../ui/tooltip.testing";

const instance = {
  id: 10,
  path: "/ws/acme_billing/.specs/features/bill-40-refunds",
  repoRoot: "/ws/acme_billing",
  branch: "main",
  kind: "checkout" as const,
  mtimeMs: 1,
  sameAsDefault: true,
  contentHash: "h",
  title: "BILL-40: Estornos",
  status: null,
  issueUrl: null,
  progress: null,
};
const spec = { id: 7, folder: "bill-40-refunds", issueKey: "BILL-40", instances: [instance], defaultIndex: 0, versionsBadge: null };
const projects: ProjectSummary[] = [{ id: 1, key: "k", name: "acme_billing", alias: null, preset: "sdd", suggestedPreset: null, gitWarning: null, specs: [spec] }];
const detail: SpecDetail = {
  project: { id: 1, name: "acme_billing", displayName: "acme_billing", preset: "sdd", issueUrlBase: null },
  spec,
  instanceIndex: 0,
  files: [
    { name: "spec.md", size: 1, mtimeMs: 1, primary: true },
    { name: "design.md", size: 1, mtimeMs: 1, primary: true },
  ],
  tabs: ["spec.md", "design.md"],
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

/** What is on disk, as the file has it. */
let disk: Record<string, string>;
/** Holds the saves until it resolves, to type while one is on its way. */
let holdSave: Promise<void> | null = null;
/** Takes the next answers of the lint: each call waits here until it is answered. */
let held: { answer: () => void; fail: (e: unknown) => void }[] | null = null;
let lintError: unknown = null;

function decode(raw: string): { text: string; format: TextFormat } {
  const crlf = raw.split("\r\n").length - 1;
  const lf = raw.split("\n").length - 1 - crlf;
  const text = raw.replaceAll("\r\n", "\n");
  return { text, format: { bom: false, eol: crlf > lf ? "crlf" : "lf", mixed: crlf > 0 && lf > 0, finalNewline: text.endsWith("\n") } };
}
const token = (raw: string) => `fp-${JSON.stringify(raw)}`;

function lintOf(files: Record<string, string>): LintReport {
  const problems: Problem[] = [];
  for (const [file, raw] of Object.entries(files)) {
    raw.split(/\r?\n/).forEach((line, i) => {
      const id = line.split(" ").at(-1) ?? "";
      const at = { file, line: i + 1, params: { id, first: "1", task: id } };
      if (line.includes("ERR")) problems.push({ ...at, rule: "unknown-id", severity: "error" });
      if (line.includes("WARN")) problems.push({ ...at, rule: "task-without-requirement", severity: "warning" });
      if (line.includes("INFO")) problems.push({ ...at, rule: "criterion-without-evidence", severity: "info" });
    });
  }
  const n = (s: string) => problems.filter((p) => p.severity === s).length;
  return { problems, warnings: [], files: Object.entries(files).map(([name, raw]) => ({ name, fingerprint: token(raw) })), errorCount: n("error"), warningCount: n("warning") };
}

const saveFile = vi.fn(async (input: SaveInput) => {
  await holdSave;
  if (token(disk[input.name] ?? "") !== input.base) throw { code: "write_conflict", message: "changed" };
  const raw = input.format.eol === "crlf" ? input.text.replaceAll("\n", "\r\n") : input.text;
  disk[input.name] = raw;
  return { fingerprint: token(raw), format: input.format };
});
const lintSpec = vi.fn(async (_id: number): Promise<LintReport> => {
  // Read when asked, answered when the test says: an answer can arrive late.
  const report = lintOf({ ...disk });
  if (lintError !== null) throw lintError;
  const queue = held;
  if (queue) await new Promise<void>((answer, fail) => queue.push({ answer, fail }));
  return report;
});
const calls: string[] = [];
const handlers: Record<string, (...a: unknown[]) => unknown> = {
  getConfig: () => config,
  getWatchStatus: () => ({ repos: 1, native: 1, polled: 0, pollIntervalMs: 3000, fallbacks: [], refused: [], error: null }),
  listProjects: () => projects,
  getSpec: () => detail,
  readFile: (_id, name) => {
    const raw = disk[name as string] ?? "";
    return { name, kind: "markdown", size: raw.length, text: decode(raw).text, large: false, fingerprint: token(raw) };
  },
  referencesAt: () => [],
  orphanTemps: () => [],
  lintSummary: () => [],
  lintSpec: (id) => lintSpec(id as number),
  openForEdit: (_id, name): EditableFile => {
    const raw = disk[name as string] ?? "";
    return { name: name as string, ...decode(raw), fingerprint: token(raw), locked: null, readOnly: false };
  },
  fileFingerprint: (_id, name) => token(disk[name as string] ?? ""),
  saveFile: (input) => saveFile(input as SaveInput),
};
let lintChanged: ((e: { payload: { instanceIds: number[] } }) => void) | null = null;
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy(
    {},
    {
      get:
        (_, name: string) =>
        async (...a: unknown[]) => {
          calls.push(name);
          return handlers[name]?.(...a) ?? null;
        },
    },
  ),
  events: new Proxy(
    {},
    {
      get: (_, name: string) => ({
        listen: async (cb: typeof lintChanged) => {
          if (name === "lintChanged") lintChanged = cb;
          return () => undefined;
        },
      }),
    },
  ),
}));
vi.mock("../../lib/markdown/highlight", () => ({ highlight: async () => null, cachedHighlight: () => undefined, canHighlight: () => false, highlightLight: async () => null }));

const { App } = await import("../../App");
const { useWorkspace } = await import("../workspace/store");
const { useConflict } = await import("../conflict/store");
const { useProblems } = await import("../problems/store");
const { useSpecView } = await import("../spec-view/store");
const { useUnsaved } = await import("../unsaved/store");
const { useEditor } = await import("./store");
const { currentEditor } = await import("./EditorPane");
const { isolateHistory } = await import("@codemirror/commands");
// The app loads the editor on first use; loaded here, so the first test does not wait for it.
await import("./codemirror");

// jsdom has no layout for ranges; CodeMirror measures text with them once the editor is mounted.
Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
Range.prototype.getBoundingClientRect ??= () => new DOMRect();

const SPEC = "# Estornos\n\nWARN T6\n\nERR CSV-09\n\ntexto\nINFO CSV-02\n";
const DESIGN = "# Design\n\nWARN T7\n";

type Mode = "Ler" | "Editar" | "Dividir";
async function open(raw = SPEC, mode: Mode = "Editar", design = DESIGN) {
  disk = { "spec.md": raw, "design.md": design };
  useWorkspace.setState({ selectedSpecId: 7 });
  render(<App />);
  await screen.findByRole("radio", { name: "Editar" }, { timeout: 5000 });
  await waitFor(() => expect(useEditor.getState().buffer?.format).toBeTruthy());
  await choose(mode);
}
async function choose(name: Mode) {
  fireEvent.click(screen.getByRole("radio", { name }));
  if (name === "Ler") await waitFor(() => expect(currentEditor()).toBeNull());
  else await waitFor(() => expect(currentEditor()).not.toBeNull());
}
const view = () => currentEditor()!.view;
const key = (init: KeyboardEventInit & { keyCode?: number }, el: Element = view().contentDOM) => fireEvent.keyDown(el, init);
const f8 = (shiftKey = false) => key({ key: "F8", code: "F8", keyCode: 119, shiftKey });
const esc = () => key({ key: "Escape", code: "Escape", keyCode: 27 });
const undo = () => key({ key: "z", code: "KeyZ", keyCode: 90, ctrlKey: true });
const at = (text: string) => view().state.doc.toString().indexOf(text);
/** One edit, as its own undo step. */
const edit = (from: number, to: number, insert: string) =>
  act(() => view().dispatch({ changes: { from, to, insert }, userEvent: "input.type", annotations: isolateHistory.of("full") }));
async function save() {
  const before = useEditor.getState().lastSaved;
  key({ key: "s", code: "KeyS", keyCode: 83, ctrlKey: true });
  await waitFor(() => expect(useEditor.getState().lastSaved).toBe(before + 1));
}
const outside = async (raw: string) => {
  disk["spec.md"] = raw;
  await act(async () => void (await useConflict.getState().onDiskChange()));
};

/** The lines marked in the text: their text, severity, and whether they are shown as old. */
const marked = () =>
  [...view().contentDOM.querySelectorAll<HTMLElement>(".cm-line[data-severity]")].map((l) => `${l.dataset["severity"]}${"stale" in l.dataset ? " (old)" : ""}: ${l.textContent}`);
/** The icons of the gutter, top to bottom. */
const icons = () => [...view().dom.querySelectorAll<HTMLElement>(".cm-gutters [data-severity]")].map((i) => `${i.dataset["severity"]}${"stale" in i.dataset ? " (old)" : ""}`);
const tip = () => view().dom.querySelector('[role="tooltip"]');
const cursorLine = () => view().state.doc.lineAt(view().state.selection.main.head).text;
const announced = () => view().dom.querySelector(".cm-announced")?.textContent ?? "";
const counter = () => screen.getByRole("button", { name: /^\d+ (erro|aviso)|^Sem problemas|Verificando…|Lint indisponível/ });
const menu = () => screen.getByRole("menu", { name: "Problemas de estrutura" });
const items = () => within(menu()).queryAllByRole("menuitem") as HTMLButtonElement[];
async function openList() {
  fireEvent.click(counter());
  return screen.findByRole("menu", { name: "Problemas de estrutura" });
}
const counted = (name: string) => waitFor(() => expect(counter().getAttribute("aria-label")).toBe(name));
const COUNTS = "1 erro · 2 avisos";
const LATE_NOTE = "Resultado desatualizado (antes da última gravação). Salve para atualizar.";

beforeEach(() => {
  holdSave = null;
  held = null;
  lintError = null;
  lintChanged = null;
  saveFile.mockClear();
  lintSpec.mockClear();
  useEditor.setState({ mode: "read" });
  useProblems.setState({ instanceId: null, report: null, error: null });
});
afterEach(cleanup);

describe("marks in the text (LED-01)", () => {
  it("marks each line with the worst problem on it, in Editar and Dividir, and nothing in Ler", async () => {
    await open(`${SPEC}WARN e ERR CSV-10\n`);
    await waitFor(() => expect(marked()).toEqual(["warning: WARN T6", "error: ERR CSV-09", "info: INFO CSV-02", "error: WARN e ERR CSV-10"]));
    expect(icons()).toEqual(["warning", "error", "info", "error"]);
    await choose("Dividir");
    expect(marked()).toHaveLength(4);
    await choose("Ler");
    expect(document.querySelector(".cm-editor")).toBeNull();
    expect(screen.queryByRole("button", { name: /2 erros · 3 avisos/ })).toBeNull();
  });

  // The WebKit of the Linux package (2.50) drops a `text-decoration` shorthand that has more than
  // the line. jsdom takes it and draws nothing, so the CSS CodeMirror made loses it here first.
  it("underlines each line with properties the packaged WebKit reads, grey when old", async () => {
    const drawn = () =>
      [...view().contentDOM.querySelectorAll<HTMLElement>(".cm-problem")].map((l) => {
        const css = getComputedStyle(l);
        return ["line", "style", "color"].map((p) => css.getPropertyValue(`text-decoration-${p}`)).join(" ");
      });
    const [warn, err, muted] = ["rgb(1, 0, 0)", "rgb(2, 0, 0)", "rgb(3, 0, 0)"];
    const tokens = document.head.appendChild(document.createElement("style"));
    tokens.textContent = `:root { --warn: ${warn}; --err: ${err}; --muted: ${muted} }`;
    onTestFinished(() => tokens.remove());
    await open();
    await waitFor(() => expect(marked()).toHaveLength(3));
    const made = [...document.querySelectorAll("style")].filter((el) => el.textContent.includes(".cm-problem["));
    expect(made).toHaveLength(1);
    for (const el of made) el.textContent = el.textContent.replace(/text-decoration:\s*[\w-]+\s[^;}]*;?/g, "");
    expect(drawn()).toEqual([`underline wavy ${warn}`, `underline wavy ${err}`, `underline dotted ${muted}`]);
    edit(0, 0, "x");
    await waitFor(() => expect(marked()[0]).toContain("(old)"));
    expect(drawn()).toEqual([`underline wavy ${muted}`, `underline wavy ${muted}`, `underline dotted ${muted}`]);
  });

  it("keeps room for the icon when there is none, so the text never moves", async () => {
    await open("# Limpo\n", "Editar", "# Design\n");
    await counted("Sem problemas");
    expect(view().dom.querySelector(".cm-problem-gutter")).not.toBeNull();
    expect(icons()).toEqual([]);
  });

  it("F8 and Shift+F8 go around the problems, open the tip and say where they are; Esc closes it", async () => {
    await open();
    await waitFor(() => expect(marked()).toHaveLength(3));
    f8();
    expect(cursorLine()).toBe("WARN T6");
    f8();
    expect(cursorLine()).toBe("ERR CSV-09");
    expect(tip()?.textContent).toBe("Erro: CSV-09 não está definido no spec.md");
    await waitFor(() => expect(announced()).toContain("Erro, linha 5: CSV-09 não está definido no spec.md"));
    f8();
    f8();
    expect(cursorLine()).toBe("WARN T6");
    f8(true);
    expect(cursorLine()).toBe("INFO CSV-02");
    expect(tip()?.textContent).toMatch(/^Informação: /);
    esc();
    expect(tip()).toBeNull();
    expect(cursorLine()).toBe("INFO CSV-02");
    // The tip is never the browser's.
    expect(view().dom.querySelector("[title]")).toBeNull();
  });

  it("the tip lists every problem of the line, worst first, over the gutter too, and goes away with typing", async () => {
    await open("# T\n\nWARN e ERR CSV-10\n", "Editar", "# Design\n");
    await waitFor(() => expect(marked()).toHaveLength(1));
    f8();
    expect([...(tip()?.children ?? [])].map((l) => l.textContent)).toEqual(["Erro: CSV-10 não está definido no spec.md", "Aviso: CSV-10 não tem o campo Requirement"]);
    edit(0, 0, "x");
    expect(tip()).toBeNull();
    const icon = view().dom.querySelector(".cm-gutters [data-severity]");
    // jsdom has no layout: every line block is at the same height, the first one's.
    vi.spyOn(view(), "lineBlockAtHeight").mockImplementation(() => view().lineBlockAt(at("WARN")));
    fireEvent.mouseOver(icon!);
    await waitFor(() => expect(tip()).not.toBeNull());
    fireEvent.mouseOut(icon!);
    expect(tip()).toBeNull();
  });
});

describe("a tip being read (LED-01)", () => {
  it("stays when the lint runs on its own, and goes when its line has no problem left", async () => {
    await open();
    await counted(COUNTS);
    f8();
    expect(tip()?.textContent).toContain("T6");
    const before = useProblems.getState().report;
    await act(async () => lintChanged?.({ payload: { instanceIds: [10] } }));
    await waitFor(() => expect(useProblems.getState().report).not.toBe(before));
    await waitFor(() => expect(tip()?.textContent).toContain("T6"));
    disk["spec.md"] = SPEC.replace("WARN T6", "OK");
    await outside(disk["spec.md"]);
    await act(async () => lintChanged?.({ payload: { instanceIds: [10] } }));
    await counted("1 erro · 1 aviso");
    expect(tip()).toBeNull();
  });
});

describe("when the lint runs (LED-02, LED-06)", () => {
  it("runs on a save and on a reload from disk, never while typing, and never sends or writes the text", async () => {
    calls.length = 0;
    await open();
    await waitFor(() => expect(marked()).toHaveLength(3));
    // The visit is recorded a little after the file opens, with no text: it is past before the
    // window below, in which no command at all may run.
    await waitFor(() => expect(calls).toContain("recordVisit"), { timeout: 3000 });
    const before = { ...disk };
    const asked = lintSpec.mock.calls.length;
    calls.length = 0;
    for (const c of "mais texto") edit(view().state.doc.length, view().state.doc.length, c);
    f8();
    await new Promise((r) => setTimeout(r, 300));
    expect(lintSpec.mock.calls.length).toBe(asked);
    expect(saveFile).not.toHaveBeenCalled();
    expect(disk).toEqual(before);
    expect(calls).toEqual([]);

    // Corrected and saved: the mark goes away without leaving the editor.
    edit(at("ERR"), at("ERR") + 3, "OK");
    expect(marked()).toContain("error (old): OK CSV-09");
    await save();
    await waitFor(() => expect(marked()).toEqual(["warning: WARN T6", "info: INFO CSV-02"]));
    expect(lintSpec.mock.calls.every((c) => c.length === 1 && c[0] === 10)).toBe(true);
    await counted("2 avisos");

    // Another program writes the file: reloaded, and linted again.
    await outside("ERR CSV-11\n");
    await waitFor(() => expect(marked()).toEqual(["error: ERR CSV-11"]));
    await counted("1 erro · 1 aviso");
  });

  it("does the same in a CRLF file", async () => {
    await open(SPEC.replaceAll("\n", "\r\n"));
    await waitFor(() => expect(marked()).toEqual(["warning: WARN T6", "error: ERR CSV-09", "info: INFO CSV-02"]));
    edit(0, 0, "nova\n");
    await save();
    expect(disk["spec.md"]).toContain("nova\r\n");
    await waitFor(() => expect(marked()).toEqual(["warning: WARN T6", "error: ERR CSV-09", "info: INFO CSV-02"]));
    fireEvent.click(counter());
    expect(items()[0]?.textContent).toContain("erro · spec.md:6");
  });
});

describe("marks follow the text (LED-03)", () => {
  it("after lines added and deleted above, the mark and the jump stay on their line", async () => {
    await open();
    await waitFor(() => expect(marked()).toHaveLength(3));
    edit(0, 0, "um\ndois\n");
    expect(marked()).toEqual(["warning (old): WARN T6", "error (old): ERR CSV-09", "info (old): INFO CSV-02"]);
    expect(icons()).toEqual(["warning (old)", "error (old)", "info (old)"]);
    await openList();
    expect(menu().parentElement?.textContent).toContain(LATE_NOTE);
    expect(items()[0]?.textContent).toContain("erro · spec.md:7");
    fireEvent.click(items()[0]!);
    expect(cursorLine()).toBe("ERR CSV-09");

    edit(0, at("WARN"), "");
    expect(marked()).toEqual(["warning (old): WARN T6", "error (old): ERR CSV-09", "info (old): INFO CSV-02"]);
    await openList();
    expect(items()[0]?.textContent).toContain("erro · spec.md:3");
    fireEvent.click(items()[0]!);
    expect(cursorLine()).toBe("ERR CSV-09");
  });

  it("a deleted line leaves its item disabled, as \"linha alterada\", until an undo brings it back", async () => {
    await open();
    await waitFor(() => expect(marked()).toHaveLength(3));
    edit(at("ERR"), at("\ntexto"), "");
    expect(marked()).toEqual(["warning (old): WARN T6", "info (old): INFO CSV-02"]);
    await openList();
    const gone = items().find((i) => i.textContent?.includes("CSV-09"));
    expect(gone?.disabled).toBe(true);
    expect(gone?.textContent).toContain("linha alterada");
    // F8 passes it by.
    esc();
    act(() => view().dispatch({ selection: { anchor: 0 } }));
    f8();
    f8();
    expect(cursorLine()).toBe("INFO CSV-02");
    undo();
    expect(marked()).toEqual(["warning: WARN T6", "error: ERR CSV-09", "info: INFO CSV-02"]);
    await counted(COUNTS);
  });

  it("typing while a save is on its way: the new marks land on their lines in the newer text", async () => {
    await open();
    await waitFor(() => expect(marked()).toHaveLength(3));
    edit(view().state.doc.length, view().state.doc.length, "ERR CSV-12\n");
    let release = () => undefined as void;
    holdSave = new Promise((r) => (release = r));
    key({ key: "s", code: "KeyS", keyCode: 83, ctrlKey: true });
    edit(0, 0, "no meio\n");
    release();
    await waitFor(() => expect(marked()).toEqual(["warning (old): WARN T6", "error (old): ERR CSV-09", "info (old): INFO CSV-02", "error (old): ERR CSV-12"]));
    await counted("2 erros · 2 avisos · desatualizado");
  });

  it("an answer that arrives after a newer one is ignored", async () => {
    await open();
    await waitFor(() => expect(marked()).toHaveLength(3));
    held = [];
    edit(at("ERR"), at("ERR") + 3, "OK");
    await save();
    await waitFor(() => expect(held).toHaveLength(1));
    edit(at("WARN"), at("WARN") + 4, "OK");
    await save();
    await waitFor(() => expect(held).toHaveLength(2));
    const [older, newer] = held;
    await act(async () => newer?.answer());
    await counted("1 aviso");
    await act(async () => older?.answer());
    await counted("1 aviso");
    expect(marked()).toEqual(["info: INFO CSV-02"]);
  });

  it("a result of the disk before a conflict, or of the other side of it, never marks this text", async () => {
    await open();
    await waitFor(() => expect(marked()).toHaveLength(3));
    edit(0, 0, "meu\n");
    const mine = marked();
    // Another program writes while the text is not saved: the lint reads that version.
    await outside("ERR CSV-77\nERR CSV-78\n");
    expect(useConflict.getState().notice).toBe("changed");
    await act(async () => lintChanged?.({ payload: { instanceIds: [10] } }));
    await counted("2 erros · 1 aviso · desatualizado");
    expect(marked()).toEqual(mine);
    await openList();
    for (const i of items().filter((x) => x.textContent?.includes("spec.md"))) expect(i.disabled).toBe(true);
    esc();
    fireEvent.keyDown(menu(), { key: "Escape" });

    // A result asked for before the conflict was settled arrives after it.
    held = [];
    await act(async () => lintChanged?.({ payload: { instanceIds: [10] } }));
    await waitFor(() => expect(held).toHaveLength(1));
    const late = held[0];
    held = null;
    await act(async () => void (await useConflict.getState().overwrite()));
    await counted(COUNTS);
    await act(async () => late?.answer());
    await counted(COUNTS);
    expect(marked()).toEqual(["warning: WARN T6", "error: ERR CSV-09", "info: INFO CSV-02"]);
  });
});

describe("counter and list (LED-04)", () => {
  it("counts the whole copy, as the status strip does, and lists this file first", async () => {
    await open();
    await counted(COUNTS);
    fireEvent.keyDown(counter(), { key: "ArrowDown" });
    expect(within(menu()).getAllByRole("group").map((g) => [g.getAttribute("aria-label"), within(g).getAllByRole("menuitem").length])).toEqual([
      ["Neste arquivo", 3],
      ["Em outros arquivos", 1],
    ]);
    expect(items().map((i) => i.textContent)).toEqual([
      "CSV-09 não está definido no spec.mderro · spec.md:5",
      "T6 não tem o campo Requirementaviso · spec.md:3",
      expect.stringContaining("informação · spec.md:8"),
      "T7 não tem o campo Requirementaviso · design.md:3",
    ]);
    const { errorCount, warningCount } = useProblems.getState().report!;
    expect([errorCount, warningCount]).toEqual([1, 2]);
  });

  it("works with the keyboard alone: arrows, Home, End, Esc gives the focus back, Enter goes to the line", async () => {
    await open();
    await counted(COUNTS);
    counter().focus();
    fireEvent.keyDown(counter(), { key: "ArrowDown" });
    await waitFor(() => expect(document.activeElement).toBe(items()[0]));
    fireEvent.keyDown(items()[0]!, { key: "ArrowDown" });
    expect(document.activeElement).toBe(items()[1]);
    fireEvent.keyDown(items()[1]!, { key: "End" });
    expect(document.activeElement).toBe(items()[3]);
    fireEvent.keyDown(items()[3]!, { key: "Home" });
    expect(document.activeElement).toBe(items()[0]);
    fireEvent.keyDown(items()[0]!, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(counter());

    fireEvent.keyDown(counter(), { key: "ArrowUp" });
    await waitFor(() => expect(document.activeElement).toBe(items()[3]));
    fireEvent.click(items()[0]!);
    expect(screen.queryByRole("menu")).toBeNull();
    expect(cursorLine()).toBe("ERR CSV-09");
    expect(document.activeElement).toBe(view().contentDOM);
  });

  it("in a narrow column only icons and numbers are drawn, and the name still says it all", async () => {
    const width = vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(559);
    try {
      await open();
      await counted(COUNTS);
      expect(counter().textContent).toBe("12");
      expect(counter().querySelectorAll("svg")).toHaveLength(2);
      expect(tipOf(counter())).toBe(COUNTS);
      edit(0, 0, "x");
      await counted(`${COUNTS} · desatualizado`);
      expect(counter().textContent).toBe("12");
      cleanup();
      width.mockReturnValue(560);
      await open();
      await counted(COUNTS);
      expect(counter().textContent).toBe("1 erro·2 avisos");
      // Out of date, the line also holds "Alterações não salvas": the words need more room.
      edit(0, 0, "x");
      await counted(`${COUNTS} · desatualizado`);
      expect(counter().textContent).toBe("12");
    } finally {
      width.mockRestore();
    }
  });

  it("an item of another file opens it at the line, through the question about unsaved text", async () => {
    await open();
    await counted(COUNTS);
    edit(0, 0, "x");
    await openList();
    fireEvent.click(items()[3]!);
    expect(useSpecView.getState().file).toBe("spec.md");
    const ask = useUnsaved.getState();
    expect(ask.pending).not.toBeNull();
    fireEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(useEditor.getState().buffer?.name).toBe("design.md"));
    await waitFor(() => expect(currentEditor() && cursorLine()).toBe("WARN T7"));
    expect(document.activeElement).toBe(view().contentDOM);
    await waitFor(() => expect(marked()).toEqual(["warning: WARN T7"]));
  });
});

describe("outline of the preview (LED-05)", () => {
  it("opens over the preview, Enter takes the preview to the section, Esc gives the focus back", async () => {
    await open("# T\n\n## Problema\n\na\n\n## Critérios\n\nb\n", "Dividir");
    const preview = await screen.findByRole("region", { name: "Pré-visualização de spec.md" });
    const heading = within(preview).getByRole("heading", { name: /Critérios/ });
    heading.getBoundingClientRect = () => new DOMRect(0, 400, 100, 20);
    const button = screen.getByRole("button", { name: "Neste arquivo" });
    expect(button.getAttribute("aria-expanded")).toBe("false");
    button.focus();
    fireEvent.click(button);
    const outline = screen.getByRole("navigation", { name: "Seções do arquivo" });
    const entries = within(outline).getAllByRole("button");
    expect(entries.map((e) => e.textContent)).toEqual(["Problema", "Critérios"]);
    await waitFor(() => expect(document.activeElement).toBe(entries[0]));
    fireEvent.keyDown(entries[0]!, { key: "ArrowDown" });
    expect(document.activeElement).toBe(entries[1]);
    fireEvent.click(entries[1]!);
    expect(preview.scrollTop).toBe(400);
    expect(entries[1]?.getAttribute("aria-current")).toBe("location");
    fireEvent.keyDown(entries[1]!, { key: "Escape" });
    expect(screen.queryByRole("navigation", { name: "Seções do arquivo" })).toBeNull();
    expect(document.activeElement).toBe(button);
  });

  it("is not there in Editar, nor for a file with no sections", async () => {
    await open("# T\n\n## Problema\n");
    expect(screen.queryByRole("button", { name: "Neste arquivo" })).toBeNull();
    await choose("Dividir");
    expect(await screen.findByRole("button", { name: "Neste arquivo" })).toBeTruthy();
    edit(0, view().state.doc.length, "texto");
    await waitFor(() => expect(screen.queryByRole("button", { name: "Neste arquivo" })).toBeNull());
  });
});

describe("states (LED-06)", () => {
  it("checking, then a failure that says why and can be tried again, then the problems", async () => {
    held = [];
    await open();
    await counted("Verificando…");
    await openList();
    expect(menu().parentElement?.textContent).toContain("Verificando a estrutura…");
    fireEvent.keyDown(menu(), { key: "Escape" });
    await waitFor(() => expect(held?.length).toBeGreaterThan(0));
    await act(async () => held?.forEach((h) => h.fail({ code: "index_busy", message: "" })));
    held = null;
    await counted("Lint indisponível");
    await openList();
    expect(menu().parentElement?.textContent).toContain("o índice está ocupado por outra operação");
    fireEvent.click(within(menu()).getByRole("menuitem", { name: "Tentar de novo" }));
    await counted(COUNTS);
  });

  it("keeps the earlier marks, greyed, while it checks again and when that fails", async () => {
    await open();
    await waitFor(() => expect(marked()).toHaveLength(3));
    held = [];
    await act(async () => lintChanged?.({ payload: { instanceIds: [10] } }));
    await counted("Verificando…");
    expect(marked()).toEqual(["warning (old): WARN T6", "error (old): ERR CSV-09", "info (old): INFO CSV-02"]);
    await act(async () => held?.forEach((h) => h.fail({ code: "gone", message: "" })));
    await counted("Lint indisponível");
    expect(marked()[0]).toBe("warning (old): WARN T6");
  });

  it("a clean copy says so, and still lists information", async () => {
    await open("# T\n\nINFO CSV-02\n", "Editar", "# Design\n");
    await counted("Sem problemas");
    await openList();
    expect(menu().parentElement?.textContent).toContain("Nenhum problema nesta cópia da spec.");
    expect(items().map((i) => i.textContent)).toEqual([expect.stringContaining("informação · spec.md:3")]);
  });
});
