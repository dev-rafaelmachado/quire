// @vitest-environment jsdom
// AJU-06: "Alterações não salvas" after Ctrl+Z, on the whole app over a fake disk that reads and
// writes bytes the way `write::decode` and `write::encode` do (BOM, CRLF, mixed endings).
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConfigView, EditableFile, ProjectSummary, SpecDetail, TextFormat } from "../../lib/ipc";
import type { SaveInput } from "../../lib/ipc/bindings";

const instance = {
  id: 10,
  path: "/ws/acme_billing/.specs/features/bill-40-refunds",
  repoRoot: "/ws/acme_billing",
  branch: "main",
  kind: "checkout" as const,
  mtimeMs: 1,
  sameAsDefault: true,
  contentHash: "h",
  title: "BILL-40 — Estornos",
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
/** Holds the next save until called, to type while it is on its way. */
let holdSave: Promise<void> | null = null;

function decode(raw: string): { text: string; format: TextFormat } {
  const bom = raw.startsWith("﻿");
  const body = bom ? raw.slice(1) : raw;
  const crlf = body.split("\r\n").length - 1;
  const lf = body.split("\n").length - 1 - crlf;
  const text = body.replaceAll("\r\n", "\n").replaceAll("\r", "\n");
  return { text, format: { bom, eol: crlf > lf ? "crlf" : "lf", mixed: crlf > 0 && lf > 0, finalNewline: text.endsWith("\n") } };
}
function encode(text: string, format: TextFormat): string {
  return (format.bom ? "﻿" : "") + (format.eol === "crlf" ? text.replaceAll("\n", "\r\n") : text);
}
const token = (raw: string) => `fp-${JSON.stringify(raw)}`;

const saveFile = vi.fn(async (input: SaveInput) => {
  await holdSave;
  if (token(disk[input.name] ?? "") !== input.base) throw { code: "write_conflict", message: "changed" };
  if (input.format.mixed && !input.confirmMixed) throw { code: "write_mixed_eol", message: "mixed" };
  const raw = encode(input.text, input.format);
  disk[input.name] = raw;
  return { fingerprint: token(raw), format: { ...input.format, mixed: false } };
});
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
  openForEdit: (_id, name): EditableFile => {
    const raw = disk[name as string] ?? "";
    return { name: name as string, ...decode(raw), fingerprint: token(raw), locked: null, readOnly: false };
  },
  fileFingerprint: (_id, name) => token(disk[name as string] ?? ""),
  saveFile: (input) => saveFile(input as SaveInput),
};
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy({}, { get: (_, name: string) => async (...a: unknown[]) => handlers[name]?.(...a) ?? null }),
  events: new Proxy({}, { get: () => ({ listen: async () => () => undefined }) }),
}));
vi.mock("../../lib/markdown/highlight", () => ({ highlight: async () => null, cachedHighlight: () => undefined, canHighlight: () => false, highlightLight: async () => null }));

const { App } = await import("../../App");
const { useWorkspace } = await import("../workspace/store");
const { useConflict } = await import("../conflict/store");
const { useEditor } = await import("./store");
const { currentEditor } = await import("./EditorPane");
// The app loads the editor on first use; loaded here, so the first test does not wait for it.
await import("./codemirror");

// jsdom has no layout for ranges; CodeMirror measures text with them once the editor is mounted.
Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
Range.prototype.getBoundingClientRect ??= () => new DOMRect();

const TEXT = "# Estornos\n\nTexto.\n";

async function open(raw: string) {
  disk = { "spec.md": raw, "design.md": "# Design\n" };
  useWorkspace.setState({ selectedSpecId: 7 });
  render(<App />);
  await screen.findByRole("radio", { name: "Editar" }, { timeout: 5000 });
  await waitFor(() => expect(useEditor.getState().buffer?.format).toBeTruthy());
  await mode("Editar");
}
async function mode(name: "Ler" | "Editar" | "Dividir") {
  fireEvent.click(screen.getByRole("radio", { name }));
  if (name === "Ler") await waitFor(() => expect(currentEditor()).toBeNull());
  else await waitFor(() => expect(currentEditor()).not.toBeNull());
}
const view = () => currentEditor()!.view;
const text = () => currentEditor()!.getText();
const key = (init: KeyboardEventInit) => fireEvent.keyDown(view().contentDOM, init);
const undoKey = () => key({ key: "z", code: "KeyZ", keyCode: 90, ctrlKey: true } as KeyboardEventInit);
const redoKey = () => key({ key: "y", code: "KeyY", keyCode: 89, ctrlKey: true } as KeyboardEventInit);
/** Types as its own undo step. */
async function type(insert: string, from = view().state.doc.length) {
  const { isolateHistory } = await import("@codemirror/commands");
  act(() => view().dispatch({ changes: { from, insert }, userEvent: "input.type", annotations: isolateHistory.of("full") }));
}
async function save() {
  const before = useEditor.getState().lastSaved;
  key({ key: "s", code: "KeyS", keyCode: 83, ctrlKey: true } as KeyboardEventInit);
  await waitFor(() => expect(useEditor.getState().lastSaved).toBe(before + 1));
}
/** Every place that says the text is not saved: the chip, the tab and the notice over the editor. */
const warnings = () => [
  ...screen.queryAllByText(/Alterações não salvas|alterações ainda não foram salvas/i).map((e) => e.textContent),
  ...screen.queryAllByRole("tab", { name: /com alterações não salvas/ }).map((e) => e.getAttribute("aria-label")),
];
const outside = async (raw: string) => {
  disk["spec.md"] = raw;
  await act(async () => void (await useConflict.getState().onDiskChange()));
};

beforeEach(() => {
  holdSave = null;
  saveFile.mockClear();
  useEditor.setState({ mode: "read" });
});
afterEach(cleanup);

describe("Ctrl+Z back to the saved text leaves no warning (AJU-06)", () => {
  const files: [string, string][] = [
    ["LF", TEXT],
    ["CRLF", TEXT.replaceAll("\n", "\r\n")],
    ["CRLF with a BOM", `﻿${TEXT.replaceAll("\n", "\r\n")}`],
    ["mixed line endings", "# Estornos\r\n\r\nTexto.\n"],
    ["no final newline", "# Estornos\n\nTexto."],
    ["trailing spaces and blank lines", "# Estornos  \n\nTexto. \n\n\n"],
    ["empty", ""],
  ];
  for (const [name, raw] of files) {
    it(`edit and undo: ${name}`, async () => {
      await open(raw);
      const before = text();
      expect(warnings()).toEqual([]);
      await type(" \nmais");
      expect(warnings()).not.toEqual([]);
      undoKey();
      expect(text()).toBe(before);
      expect(warnings()).toEqual([]);
    });
  }

  for (const [name, raw] of files.filter(([n]) => n !== "mixed line endings")) {
    it(`save, edit and undo: ${name}`, async () => {
      await open(raw);
      await type("um\n");
      await save();
      expect(warnings()).toEqual([]);
      await type("dois  ");
      expect(warnings()).not.toEqual([]);
      undoKey();
      expect(text()).toBe(`${decode(raw).text}um\n`);
      expect(warnings()).toEqual([]);
      expect(decode(disk["spec.md"] ?? "").text).toBe(text());
    });
  }

  it("undo past the save: the text differs from the disk, so the warning is right and stays; redo clears it", async () => {
    await open(TEXT);
    await type("um\n");
    await save();
    undoKey();
    expect(text()).toBe(TEXT);
    expect(warnings()).not.toEqual([]);
    redoKey();
    expect(warnings()).toEqual([]);
  });

  it("typing while a save is on its way, then undo", async () => {
    await open(TEXT);
    await type("um\n");
    let release = () => undefined as void;
    holdSave = new Promise((r) => (release = r));
    key({ key: "s", code: "KeyS", keyCode: 83, ctrlKey: true } as KeyboardEventInit);
    await type("dois\n");
    release();
    await waitFor(() => expect(useEditor.getState().saving).toBe(false));
    expect(warnings()).not.toEqual([]);
    undoKey();
    expect(warnings()).toEqual([]);
  });

  it("Editar and Dividir keep the editor; Ler and back starts clean", async () => {
    await open(TEXT);
    await type("um\n");
    await mode("Dividir");
    undoKey();
    expect(warnings()).toEqual([]);
    await type("dois\n");
    await save();
    await mode("Ler");
    await mode("Editar");
    expect(text()).toBe(`${TEXT}dois\n`);
    expect(warnings()).toEqual([]);
    await type("x");
    undoKey();
    expect(warnings()).toEqual([]);
  });

  it("another tab and back, then edit and undo", async () => {
    await open(TEXT);
    fireEvent.click(screen.getByRole("tab", { name: /design/i }));
    await waitFor(() => expect(currentEditor()?.getText()).toBe("# Design\n"));
    await type("x");
    undoKey();
    fireEvent.click(screen.getByRole("tab", { name: /spec/i }));
    await waitFor(() => expect(currentEditor()?.getText()).toBe(TEXT));
    await type("x");
    undoKey();
    expect(warnings()).toEqual([]);
  });

  it("a clean text reloaded from disk, then edit and undo", async () => {
    await open(TEXT);
    await outside("# Estornos\r\n\r\nDo agente.\r\n");
    expect(text()).toBe("# Estornos\n\nDo agente.\n");
    await type("x");
    undoKey();
    expect(warnings()).toEqual([]);
  });

  it("the file changed on disk while there were edits: after the undo the notice no longer talks of them", async () => {
    await open(TEXT);
    await type("um\n");
    await outside(`${TEXT}Do agente.\n`);
    expect(screen.getByText("O arquivo mudou no disco. Suas alterações ainda não foram salvas.")).toBeTruthy();
    undoKey();
    expect(text()).toBe(TEXT);
    expect(warnings()).toEqual([]);
    // The disk still has other text, so the notice stays, with the way to see it. The text is not
    // swapped on its own: that would drop the redo, the only place the undone edits are.
    expect(screen.getByText("O arquivo mudou no disco. O editor mostra o texto anterior.")).toBeTruthy();
    redoKey();
    expect(text()).toBe(`${TEXT}um\n`);
    undoKey();
    fireEvent.click(screen.getByRole("button", { name: "Recarregar do disco" }));
    await waitFor(() => expect(text()).toBe(`${TEXT}Do agente.\n`));
    expect(warnings()).toEqual([]);
    expect(useConflict.getState().notice).toBeNull();
  });

  it("the disk went back to the text the edits started from: the notice goes away", async () => {
    await open(TEXT);
    await type("um\n");
    await outside(`${TEXT}Do agente.\n`);
    await outside(TEXT);
    expect(useConflict.getState().notice).toBeNull();
  });

  it("reloaded from disk while the editor was still opening: it starts on the new text", async () => {
    await open(TEXT);
    await mode("Ler");
    act(() => {
      useEditor.getState().setMode("edit");
    });
    act(() => useEditor.getState().adopt({ text: "novo\n", fingerprint: token("novo\n"), format: decode("novo\n").format }));
    await waitFor(() => expect(currentEditor()).not.toBeNull());
    expect(text()).toBe("novo\n");
    await type("x");
    undoKey();
    expect(warnings()).toEqual([]);
  });

  it("edits carried from another copy, saved: the editor opened again has the saved text", async () => {
    await open(TEXT);
    useEditor.setState({ carry: { instanceId: 10, name: "spec.md", text: `${TEXT}levado\n` } });
    await act(() => useEditor.getState().load(10, "spec.md"));
    await waitFor(() => expect(text()).toBe(`${TEXT}levado\n`));
    act(() => useConflict.getState().close());
    await type("mais\n");
    await save();
    await mode("Ler");
    await mode("Editar");
    expect(text()).toBe(`${TEXT}levado\nmais\n`);
    expect(warnings()).toEqual([]);
  });
});
