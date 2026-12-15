// @vitest-environment jsdom
// T21 (NEW-01, NEW-02, NEW-04): the tab of a missing primary file, on the whole app with a
// mocked IPC. Creating opens Editar on the template, clean, with no conflict notice.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CmdError, ConfigView, EditableFile, ProjectSummary, SpecDetail } from "../../lib/ipc";

const instance = {
  id: 10,
  path: "/ws/acme_gateway/.specs/features/acme-142-service-tokens",
  repoRoot: "/ws/acme_gateway",
  branch: "main",
  kind: "checkout" as const,
  mtimeMs: 1,
  sameAsDefault: true,
  contentHash: "h",
  title: "ACME-142 — Tokens de serviço",
  status: null,
  issueUrl: null,
  progress: null,
};
const spec = { id: 5, folder: "acme-142-service-tokens", issueKey: "ACME-142", instances: [instance], defaultIndex: 0, versionsBadge: null };
const projects: ProjectSummary[] = [{ id: 1, key: "k", name: "acme_gateway", alias: null, preset: "sdd", suggestedPreset: null, gitWarning: null, specs: [spec] }];
const file = (name: string) => ({ name, size: 1, mtimeMs: 1, primary: true });
const before: SpecDetail = {
  project: { id: 1, name: "acme_gateway", displayName: "acme_gateway", preset: "sdd", issueUrlBase: null },
  spec,
  instanceIndex: 0,
  files: ["spec.md", "tasks.md"].map(file),
  tabs: ["spec.md", "tasks.md"],
  others: [],
  excluded: [],
  header: [],
  headerFiles: ["spec.md", "summary.md"],
  missingFiles: ["design.md", "validation.md"],
  statusTone: null,
  blockers: { kind: "unknown" },
};
const after: SpecDetail = {
  ...before,
  files: ["spec.md", "tasks.md", "validation.md"].map(file),
  tabs: ["spec.md", "tasks.md", "validation.md"],
  missingFiles: ["design.md"],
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
const TEMPLATE = "# ACME-142 — Tokens de serviço\n\n## Validação\n";
const created: EditableFile = {
  name: "validation.md",
  text: TEMPLATE,
  format: { eol: "lf", mixed: false, bom: false, finalNewline: true },
  fingerprint: "fp-new",
  locked: null,
  readOnly: false,
};
let detail: SpecDetail = before;
let lock: CmdError | null = null;
let createResult: () => Promise<EditableFile> = async () => created;
const createSpecFile = vi.fn(async (_id: number, _name: string) => createResult());
const openForEdit = vi.fn(async () => created);
const handlers: Record<string, (...a: unknown[]) => unknown> = {
  getConfig: () => config,
  getWatchStatus: () => ({ repos: 1, native: 1, polled: 0, pollIntervalMs: 3000, fallbacks: [], refused: [], error: null }),
  listProjects: () => projects,
  getSpec: () => detail,
  readFile: (_id, name) => ({ name, kind: "markdown", size: 1, text: name === "validation.md" ? "# Escrito por fora\n" : "# x\n", large: false }),
  referencesAt: () => [],
  orphanTemps: () => [],
  createLock: () => lock,
  createSpecFile: (...a) => createSpecFile(...(a as [number, string])),
  openForEdit: () => openForEdit(),
  fileFingerprint: () => "fp-new",
};
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy({}, { get: (_, name: string) => async (...a: unknown[]) => handlers[name]?.(...a) ?? null }),
  events: new Proxy({}, { get: () => ({ listen: async () => () => undefined }) }),
}));
vi.mock("../../lib/markdown/highlight", () => ({ highlight: async () => null, cachedHighlight: () => undefined, canHighlight: () => false, highlightLight: async () => null }));

const { App } = await import("../../App");
const { useWorkspace } = await import("../workspace/store");
const { useEditor } = await import("../editor/store");
const { useConflict } = await import("../conflict/store");
const { useSpecView } = await import("./store");

async function openMissingTab() {
  useWorkspace.setState({ selectedSpecId: 5 });
  render(<App />);
  fireEvent.click(await screen.findByRole("tab", { name: "validation (não existe nesta cópia)" }, { timeout: 5000 }));
  return screen.findByRole("region", { name: "Este arquivo não existe nesta cópia." });
}

beforeEach(() => {
  detail = before;
  lock = null;
  createResult = async () => created;
  createSpecFile.mockClear();
  openForEdit.mockClear();
  useEditor.setState({ mode: "read" });
});
afterEach(() => {
  cleanup();
  useSpecView.setState({ notice: null });
});

describe("missing primary file", () => {
  it("has a tab with the explicit action; nothing is written before the click (NEW-01)", async () => {
    const panel = await openMissingTab();
    const tabs = screen.getAllByRole("tab").map((t) => t.getAttribute("aria-label") ?? t.textContent);
    expect(tabs).toEqual(["spec", "tasks", "design (não existe nesta cópia)", "validation (não existe nesta cópia)"]);
    const action = await within(panel).findByRole("button", { name: "Criar validation.md" });
    await waitFor(() => expect((action as HTMLButtonElement).disabled).toBe(false));
    expect(createSpecFile).not.toHaveBeenCalled();
  });

  it("creating opens Editar on the template, with nothing pending and no conflict notice (NEW-04)", async () => {
    const panel = await openMissingTab();
    const action = await within(panel).findByRole("button", { name: "Criar validation.md" });
    await waitFor(() => expect((action as HTMLButtonElement).disabled).toBe(false));
    openForEdit.mockClear();
    fireEvent.click(action);
    await waitFor(() => expect(createSpecFile).toHaveBeenCalledWith(10, "validation.md"));
    await waitFor(() => expect(useEditor.getState().mode).toBe("edit"));
    const editor = useEditor.getState();
    expect(editor.buffer).toMatchObject({ instanceId: 10, name: "validation.md", savedText: TEMPLATE, base: "fp-new", locked: null });
    expect(editor.dirty).toBe(false);
    // The editor did not ask for the file again: the index may not list it yet.
    expect(openForEdit).not.toHaveBeenCalled();
    expect(screen.getByRole("tab", { name: "validation" }).getAttribute("aria-selected")).toBe("true");
    expect(screen.queryByRole("region", { name: "Este arquivo não existe nesta cópia." })).toBeNull();
    // The watcher reports the app's own write: the disk equals the base, so no notice (CNF-06).
    detail = after;
    await useSpecView.getState().refresh();
    expect(await useConflict.getState().onDiskChange()).toBe("ignore");
    expect(useConflict.getState().notice).toBeNull();
    expect(useEditor.getState().dirty).toBe(false);
    expect(useSpecView.getState().tab).toBe("validation.md");
  });

  it("a blocked file system class disables the action with the reason (NEW-02, TD-22)", async () => {
    lock = { code: "write_unreliable_fs", message: "drvfs" };
    const panel = await openMissingTab();
    const note = await within(panel).findByRole("note");
    expect(note.textContent).toContain("Criar está desativado nesta pasta: escrita desativada neste sistema de arquivos");
    expect((within(panel).getByRole("button", { name: "Criar validation.md" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("a file that appeared meanwhile is not overwritten: the tab shows the disk with a notice (NEW-02)", async () => {
    createResult = async () => {
      detail = after;
      throw { code: "write_conflict", message: "exists" };
    };
    const panel = await openMissingTab();
    const action = await within(panel).findByRole("button", { name: "Criar validation.md" });
    await waitFor(() => expect((action as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(action);
    expect((await screen.findByText(/passou a existir enquanto o Quire criava/)).textContent).toContain("validation.md");
    expect(await screen.findByText("Escrito por fora")).toBeTruthy();
    expect(useSpecView.getState().tab).toBe("validation.md");
    expect(useEditor.getState().mode).toBe("read");
  });

  it("an error of the write is shown and the tab stays (SAV-04)", async () => {
    createResult = async () => {
      throw { code: "write_io", message: "permission denied" };
    };
    const panel = await openMissingTab();
    const action = await within(panel).findByRole("button", { name: "Criar validation.md" });
    await waitFor(() => expect((action as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(action);
    expect((await within(panel).findByRole("alert")).textContent).toContain("erro de escrita no disco");
    expect(useSpecView.getState().tab).toBe("validation.md");
  });
});
