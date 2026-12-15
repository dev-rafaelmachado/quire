// @vitest-environment jsdom
// T19 (EXP-02, EXP-04, EXP-08): the export dialog on the whole app with a mocked IPC.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConfigView, ProjectSummary, SpecDetail } from "../../lib/ipc";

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
const detail: SpecDetail = {
  project: { id: 1, name: "acme_gateway", displayName: "acme_gateway", preset: "sdd", issueUrlBase: null },
  spec,
  instanceIndex: 0,
  files: ["spec.md", "tasks.md", "gates.jsonl", "lessons.jsonl", "notes.md", "payload.json", "README.MD"].map(file),
  tabs: ["spec.md", "tasks.md", "gates.jsonl", "lessons.jsonl"],
  others: ["notes.md", "payload.json", "README.MD"],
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
const TEXT: Record<string, string> = { "spec.md": "# ACME-142 — Tokens de serviço\n\nCorpo da spec.\n", "tasks.md": "# Tarefas\n\n- [ ] T1\n" };
let leaks: unknown[] = [];
let savedAs: string | null = "ACME-142-tokens-de-servico.html";
const exportSave = vi.fn(async () => savedAs);
const exportCheck = vi.fn(async () => leaks);
const exportPrint = vi.fn(async () => null);
const handlers: Record<string, (...a: unknown[]) => unknown> = {
  getConfig: () => config,
  getWatchStatus: () => ({ repos: 1, native: 1, polled: 0, pollIntervalMs: 3000, fallbacks: [], refused: [], error: null }),
  listProjects: () => projects,
  getSpec: () => detail,
  readFile: (_id, name) => ({ name, kind: "markdown", size: 1, text: TEXT[name as string] ?? "# x\n", large: false }),
  referencesAt: () => [],
  orphanTemps: () => [],
  exportCheck: (...a) => exportCheck(...(a as [])),
  exportSave: (...a) => exportSave(...(a as [])),
  exportPrint: () => exportPrint(),
};
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy({}, { get: (_, name: string) => async (...a: unknown[]) => handlers[name]?.(...a) ?? null }),
  events: new Proxy({}, { get: () => ({ listen: async () => () => undefined }) }),
}));
vi.mock("../../lib/markdown/highlight", () => ({ highlight: async () => null, cachedHighlight: () => undefined, canHighlight: () => false, highlightLight: async () => null }));
let images: Record<string, { omitted: "outside" | "broken" }> = {};
vi.mock("./deps", () => ({ appDeps: () => ({ mermaid: async () => "<svg></svg>", highlight: async () => null, image: async (name: string) => images[name] ?? null }) }));

const { App } = await import("../../App");
const { useWorkspace } = await import("../workspace/store");
const { useExport } = await import("./store");

async function openDialog() {
  useWorkspace.setState({ selectedSpecId: 5 });
  render(<App />);
  // Exportar is in the "···" menu of the status strip (BAR-05).
  fireEvent.click(await screen.findByRole("button", { name: "Mais ações" }, { timeout: 5000 }));
  fireEvent.click(await screen.findByRole("menuitem", { name: "Exportar a spec" }));
  return screen.findByRole("dialog", { name: "Exportar a spec" });
}

beforeEach(() => {
  images = {};
  leaks = [];
  savedAs = "ACME-142-tokens-de-servico.html";
  exportSave.mockClear();
  exportCheck.mockClear();
  exportPrint.mockClear();
});
afterEach(() => {
  useExport.getState().close();
  cleanup();
});

describe("export dialog", () => {
  it("lists the images left out, with the reason in words, after saving (SCU-03, SCU-04)", async () => {
    const before = TEXT["tasks.md"] ?? "";
    TEXT["tasks.md"] = "# Tarefas\n\n![Fluxo](diagrama-externo.png)\n\n![](imagem-quebrada.png)\n";
    images = { "diagrama-externo.png": { omitted: "outside" }, "imagem-quebrada.png": { omitted: "broken" } };
    try {
      const dialog = await openDialog();
      fireEvent.click(within(dialog).getByRole("button", { name: "Exportar HTML" }));
      const list = await within(dialog).findByRole("list", { name: "Imagens omitidas" });
      const items = within(list).getAllByRole("listitem").map((li) => li.textContent);
      expect(items).toEqual(["↗diagrama-externo.png em tasks.mdfora da worktree", "⛓imagem-quebrada.png em tasks.mdlink quebrado"]);
      expect(within(dialog).getByText("2 imagens ficaram fora da exportação:")).toBeTruthy();
      const [html] = exportSave.mock.calls[0] as unknown as [string];
      expect(html).toContain("[imagem omitida: Fluxo (diagrama-externo.png) — fora da worktree]");
      expect(html).toContain("[imagem omitida: imagem-quebrada.png — link quebrado]");
    } finally {
      TEXT["tasks.md"] = before;
    }
  });

  it("offers only Markdown files, the tabs checked (EXP-08), and saves through the backend", async () => {
    const dialog = await openDialog();
    const boxes = within(dialog).getAllByRole("checkbox") as HTMLInputElement[];
    expect(boxes.map((b) => [b.parentElement?.textContent, b.checked])).toEqual([
      ["spec.md", true],
      ["tasks.md", true],
      ["notes.md", false],
      ["README.MD", false],
    ]);
    fireEvent.click(within(dialog).getByRole("button", { name: "Exportar HTML" }));
    expect(await within(dialog).findByRole("status")).toBeTruthy();
    await waitFor(() => expect(exportSave).toHaveBeenCalledTimes(1));
    const [html, name] = exportSave.mock.calls[0] as unknown as [string, string];
    expect(name).toBe("ACME-142-tokens-de-servico.html");
    expect(html).toContain("<title>ACME-142 — Tokens de serviço</title>");
    expect(html).toContain("Corpo da spec.");
    expect(html).toContain('<section class="file" id="tasks-md">');
    expect(exportCheck).toHaveBeenCalledWith(10, html);
    expect((await within(dialog).findByRole("status")).textContent).toBe("Exportado como ACME-142-tokens-de-servico.html.");
  });

  it("lists local paths before writing; Cancelar writes nothing, Exportar mesmo assim saves (EXP-02)", async () => {
    leaks = [{ kind: "home", context: "veja ~/notas" }, { kind: "repository", context: "cd /ws/acme_gateway" }];
    let dialog = await openDialog();
    fireEvent.click(within(dialog).getByRole("button", { name: "Exportar HTML" }));
    const list = await within(dialog).findByRole("list", { name: "Trechos com caminhos locais" });
    expect(list.textContent).toContain("pasta pessoal");
    expect(list.textContent).toContain("raiz do repositório");
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(exportSave).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Exportar a spec" }));
    dialog = await screen.findByRole("dialog", { name: "Exportar a spec" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Exportar HTML" }));
    fireEvent.click(await within(dialog).findByRole("button", { name: "Exportar mesmo assim" }));
    await waitFor(() => expect(exportSave).toHaveBeenCalledTimes(1));
  });

  it("cancelling the save dialog writes nothing and keeps the choice open (EXP-04)", async () => {
    savedAs = null;
    const dialog = await openDialog();
    fireEvent.click(within(dialog).getByRole("button", { name: "Exportar HTML" }));
    await waitFor(() => expect(exportSave).toHaveBeenCalledTimes(1));
    expect(await within(dialog).findByRole("button", { name: "Exportar HTML" })).toBeTruthy();
    expect(within(dialog).queryByRole("status")).toBeNull();
  });

  it("PDF: checks for local paths, fills the print container and opens the system dialog (EXP-05)", async () => {
    const dialog = await openDialog();
    fireEvent.click(within(dialog).getByRole("button", { name: "Imprimir ou salvar PDF" }));
    await waitFor(() => expect(exportPrint).toHaveBeenCalledTimes(1));
    expect(exportCheck).toHaveBeenCalledTimes(1);
    expect(exportSave).not.toHaveBeenCalled();
    const box = document.getElementById("quire-print");
    expect(box?.textContent).toContain("Corpo da spec.");
    expect((await within(dialog).findByRole("status")).textContent).toContain("Imprimir em arquivo");
  });
});
