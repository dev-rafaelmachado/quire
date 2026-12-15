// @vitest-environment jsdom
// T17 (HIS-01..HIS-04, HIS-06): the history of a spec on the whole app with a mocked IPC.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Commit, ConfigView, ProjectSummary, SpecDetail } from "../../lib/ipc";

const instance = {
  id: 10,
  path: "/ws/acme_lab/.specs/features/spec-10-clean",
  repoRoot: "/ws/acme_lab",
  branch: "main",
  kind: "checkout" as const,
  mtimeMs: 1,
  sameAsDefault: true,
  contentHash: "h",
  title: "SPEC-10 — Catálogo",
  status: null,
  issueUrl: null,
  progress: null,
};
const projects: ProjectSummary[] = [
  {
    id: 1,
    key: "k",
    name: "acme_lab",
    alias: null,
    preset: "sdd",
    suggestedPreset: null,
    gitWarning: null,
    specs: [{ id: 5, folder: "spec-10-clean", issueKey: "SPEC-10", instances: [instance], defaultIndex: 0, versionsBadge: null }],
  },
];
const detail: SpecDetail = {
  project: { id: 1, name: "acme_lab", displayName: "acme_lab", preset: "sdd", issueUrlBase: null },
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
const SPEC_NOW = "# SPEC-10 — Catálogo\n\nTexto de hoje.\n";
const commit = (n: number): Commit => ({
  hash: `${String(n).padStart(4, "0")}${"a".repeat(36)}`,
  short: `${String(n).padStart(4, "0")}aaa`,
  time: 1_763_000_000 + n,
  author: "Ana",
  subject: `Commit ${n}`,
});
const page0 = Array.from({ length: 50 }, (_, i) => commit(60 - i));
const page1 = [commit(10), commit(9)];

let logCalls: number[] = [];
let timeoutOnce = false;
let notLocalOnce = false;
let refusedOnce: { code: string; message: string } | null = null;
const cancelled: number[] = [];
let pendingCommit: ((v: unknown) => void) | null = null;
const handlers: Record<string, (...a: unknown[]) => unknown> = {
  getConfig: () => config,
  getWatchStatus: () => ({ repos: 1, native: 1, polled: 0, pollIntervalMs: 3000, fallbacks: [], refused: [], error: null }),
  listProjects: () => projects,
  getSpec: () => detail,
  readFile: (_id, file) => ({ name: file, kind: "markdown", size: SPEC_NOW.length, text: SPEC_NOW, large: false }),
  referencesAt: () => [],
  orphanTemps: () => [],
  historyLog: (_id, page) => {
    logCalls.push(page as number);
    if (refusedOnce) {
      const refused = refusedOnce;
      refusedOnce = null;
      throw refused;
    }
    if (timeoutOnce) {
      timeoutOnce = false;
      throw { code: "git_timeout", message: "git took longer than 5 s" };
    }
    return page === 0 ? { commits: page0, more: true, partial: false, shallow: false } : { commits: page1, more: false, partial: false, shallow: false };
  },
  historyCommit: (_id, hash) => {
    if (hash === "dead123") throw { code: "commit_not_found", message: "no commit dead123" };
    if (hash === "slow123") return new Promise((resolve) => (pendingCommit = resolve));
    if (hash === "part123") {
      const path = (name: string) => `.specs/features/spec-10-clean/${name}`;
      return {
        commit: page0[0]!,
        body: "",
        files: [
          { status: "modified", path: path("spec.md"), oldPath: null },
          { status: "added", path: path("tasks.md"), oldPath: null },
        ],
        specFiles: [
          { path: path("spec.md"), before: null, after: "# SPEC-10\n", notLocal: true },
          { path: path("tasks.md"), before: null, after: "# Tasks\n", notLocal: false },
        ],
      };
    }
    const c = page0.find((x) => x.hash.startsWith(hash as string)) ?? page0[0]!;
    return {
      commit: c,
      body: "Corpo da mensagem.",
      files: [
        { status: "modified", path: ".specs/features/spec-10-clean/spec.md", oldPath: null },
        { status: "modified", path: "src/catalog.rs", oldPath: null },
      ],
      specFiles: [{ path: ".specs/features/spec-10-clean/spec.md", before: "# SPEC-10\n\nAntes.\n", after: "# SPEC-10\n\nDepois.\n", notLocal: false }],
    };
  },
  historyFile: (_id, hash, file) => {
    if (notLocalOnce) {
      notLocalOnce = false;
      throw { code: "content_not_local", message: "the content is not on this machine" };
    }
    return `# ${file as string} em ${(hash as string).slice(0, 7)}\n\nConteúdo antigo.\n`;
  },
  historyChanges: () => [{ status: "modified", path: ".specs/features/spec-10-clean/spec.md", oldPath: null }],
  historyCancel: (id) => {
    cancelled.push(id as number);
    return null;
  },
};
const spies: Record<string, ReturnType<typeof vi.fn>> = {};
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy(
    {},
    {
      get: (_, name: string) => {
        spies[name] ??= vi.fn(async (...a: unknown[]) => handlers[name]?.(...a) ?? null);
        return spies[name];
      },
    },
  ),
  events: new Proxy({}, { get: () => ({ listen: async () => () => undefined }) }),
}));
vi.mock("../../lib/markdown/highlight", () => ({ highlight: async () => null, cachedHighlight: () => undefined, canHighlight: () => false }));
// The diff shows both sides as text, so the test can read them.
vi.mock("../../lib/diff/codemirror", () => ({
  createDiff: (parent: HTMLElement, after: string, before: string, label: string) => {
    parent.setAttribute("aria-label", label);
    parent.textContent = `ANTES[${before}] DEPOIS[${after}]`;
    return () => undefined;
  },
}));

const { App } = await import("../../App");
const { useSpecView } = await import("../spec-view/store");
const { useWorkspace } = await import("../workspace/store");
const { useHistory } = await import("./store");
const { CommitChip } = await import("../tasks-view/TasksPanel");

async function openHistory() {
  useWorkspace.setState({ selectedSpecId: 5 });
  render(<App />);
  // Histórico is in the "···" menu of the status strip (BAR-05).
  fireEvent.click(await screen.findByRole("button", { name: "Mais ações" }, { timeout: 5000 }));
  fireEvent.click(await screen.findByRole("menuitem", { name: "Ver o histórico da spec" }));
  return screen.findByRole("region", { name: "Histórico da spec" });
}

beforeEach(() => {
  logCalls = [];
  timeoutOnce = false;
  cancelled.length = 0;
  for (const s of Object.values(spies)) s.mockClear();
});
afterEach(() => {
  act(() => useHistory.getState().close());
  cleanup();
});

describe("history of a spec", () => {
  it("lists 50 commits a page and loads the next (HIS-01)", async () => {
    const view = await openHistory();
    const list = within(view).getByRole("list", { name: "Commits que tocaram a pasta da spec" });
    await waitFor(() => expect(within(list).getAllByRole("checkbox")).toHaveLength(50));
    expect(list.textContent).toContain("0060aaa");
    expect(list.textContent).toContain("Ana");
    fireEvent.click(screen.getByRole("button", { name: "Carregar mais 50" }));
    await waitFor(() => expect(within(list).getAllByRole("checkbox")).toHaveLength(52));
    expect(logCalls).toEqual([0, 1]);
    expect(screen.queryByRole("button", { name: "Carregar mais 50" })).toBeNull();
  });

  it("opens a commit and a file in it, read-only, and goes back to the current version (HIS-02, HIS-04)", async () => {
    const view = await openHistory();
    fireEvent.click(await within(view).findByRole("button", { name: /Commit 58/ }));
    expect(await screen.findByText("Corpo da mensagem.")).toBeTruthy();
    expect(view.textContent).toContain("src/catalog.rs");
    const diff = await screen.findByLabelText("Diferenças em spec.md");
    expect(diff.textContent).toContain("ANTES[# SPEC-10\n\nAntes.\n] DEPOIS[# SPEC-10\n\nDepois.\n]");
    fireEvent.click(screen.getByRole("button", { name: "Ver spec.md em 0058aaa" }));
    expect(await screen.findByRole("note")).toBeTruthy();
    expect(screen.getByRole("note").textContent).toContain("spec.md no commit 0058aaa");
    expect(await screen.findByText("Conteúdo antigo.")).toBeTruthy();
    // No edit mode in the history.
    expect(screen.queryByRole("radio", { name: "Editar" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Editar" })).toBeNull();
    fireEvent.click(within(screen.getByRole("note")).getByRole("button", { name: "Voltar à versão atual" }));
    await waitFor(() => expect(screen.queryByRole("region", { name: "Histórico da spec" })).toBeNull());
    expect(await screen.findByText("Texto de hoje.")).toBeTruthy();
  });

  it("compares two commits from the older to the newer, and a commit with the disk (HIS-03)", async () => {
    const view = await openHistory();
    await waitFor(() => expect(within(view).getAllByRole("checkbox").length).toBeGreaterThan(3));
    fireEvent.click(screen.getByRole("checkbox", { name: "Selecionar o commit 0060aaa para comparar" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Selecionar o commit 0057aaa para comparar" }));
    fireEvent.click(screen.getByRole("button", { name: "Comparar os dois" }));
    expect(await screen.findByText("De 0057aaa para 0060aaa")).toBeTruthy();
    expect(spies.historyChanges).toHaveBeenCalledWith(10, page0[3]!.hash, page0[0]!.hash, expect.any(Number));
    const diff = await screen.findByLabelText("Diferenças em spec.md");
    expect(diff.textContent).toContain("spec.md em 0057aaa");
    expect(diff.textContent).toContain("spec.md em 0060aaa");
    // One commit against the disk: the disk side is read by the app, never by git.
    fireEvent.click(screen.getByRole("checkbox", { name: "Selecionar o commit 0060aaa para comparar" }));
    fireEvent.click(screen.getByRole("button", { name: "Comparar com a versão atual" }));
    expect(await screen.findByText("De 0057aaa para a versão atual em disco")).toBeTruthy();
    expect(spies.historyChanges).toHaveBeenLastCalledWith(10, page0[3]!.hash, null, expect.any(Number));
    await waitFor(() => expect(screen.getByLabelText("Diferenças em spec.md").textContent).toContain("Texto de hoje."));
  });

  it("says commit not found without a generic error (HIS-04)", async () => {
    await openHistory();
    await act(async () => useHistory.getState().openCommit(10, "dead123"));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("commit não encontrado neste repositório");
    expect(within(alert).queryByRole("button", { name: "Tentar de novo" })).toBeNull();
  });

  it("offers to try again after a timeout, and cancels a running call on leaving (HIS-06)", async () => {
    timeoutOnce = true;
    const view = await openHistory();
    const alert = await within(view).findByRole("alert");
    expect(alert.textContent).toContain("o git passou do tempo limite");
    fireEvent.click(within(alert).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(within(view).getAllByRole("checkbox")).toHaveLength(50));

    void act(() => void useHistory.getState().openCommit(10, "slow123"));
    await waitFor(() => expect(spies.historyCommit).toHaveBeenCalledWith(10, "slow123", expect.any(Number)));
    const callId = spies.historyCommit!.mock.calls.at(-1)![2] as number;
    fireEvent.click(screen.getByRole("button", { name: "Fechar o histórico" }));
    expect(cancelled).toContain(callId);
    // The late answer does not reopen anything.
    await act(async () => pendingCommit?.(null));
    expect(screen.queryByRole("region", { name: "Histórico da spec" })).toBeNull();
    expect(useSpecView.getState().file).toBe("spec.md");
  });

  it("explains a content that is not on this machine, and never shows it as a change (SKI-108)", async () => {
    await openHistory();
    await act(async () => useHistory.getState().openCommit(10, "part123"));
    const file = await screen.findByRole("region", { name: "spec.md" });
    // Changed in the commit, not added: the missing side is not an empty file.
    expect(file.textContent).toContain("alterado");
    expect(within(file).getByRole("note").textContent).toContain("não está nesta máquina (clone parcial)");
    expect(screen.queryByLabelText("Diferenças em spec.md")).toBeNull();
    // The other file of the same commit still shows.
    expect(screen.getByLabelText("Diferenças em tasks.md")).toBeTruthy();

    notLocalOnce = true;
    await act(async () => useHistory.getState().openFile(page0[0]!, "spec.md"));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("O Quire não baixa nada");
    fireEvent.click(within(alert).getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText("Conteúdo antigo.")).toBeTruthy();
  });

  it.each([
    ["partial_clone_old_git", "this is a partial clone", "este clone é parcial"],
    ["clone_not_checked", "could not check that this clone is complete", "não deu para confirmar que este clone está completo"],
  ])("says which git a partial clone needs, and reads it after an update: %s (HIS-06)", async (code, message, text) => {
    refusedOnce = { code, message: `${message}: the history needs git 2.45.1 or newer, found 2.43.0` };
    const view = await openHistory();
    const alert = await within(view).findByRole("alert");
    expect(alert.textContent).toContain(text);
    expect(alert.textContent).toContain("git 2.45.1 ou mais novo");
    expect(alert.textContent).toContain("Versão encontrada: 2.43.0");
    expect(alert.textContent).not.toContain(code);
    expect(within(view).queryAllByRole("checkbox")).toHaveLength(0);
    // The rest of the app is as it was: closing the history shows the file again.
    expect(useSpecView.getState().file).toBe("spec.md");
    fireEvent.click(within(alert).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(within(view).getAllByRole("checkbox")).toHaveLength(50));
    expect(within(view).queryByRole("alert")).toBeNull();
  });

  it("says the repository's Git configuration includes other files, and offers a retry (HIS-06)", async () => {
    refusedOnce = { code: "git_config_includes", message: "the repository uses Git config includes" };
    const view = await openHistory();
    const alert = await within(view).findByRole("alert");
    expect(alert.textContent).toContain("a configuração do repositório inclui outros arquivos");
    expect(alert.textContent).not.toContain("git_config_includes");
    fireEvent.click(within(alert).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(within(view).getAllByRole("checkbox")).toHaveLength(50));
    expect(within(view).queryByRole("alert")).toBeNull();
  });

  it("a task hash opens its commit (HIS-04)", async () => {
    useWorkspace.setState({ selectedSpecId: 5 });
    render(<App />);
    await screen.findByRole("button", { name: "Mais ações" }, { timeout: 5000 });
    render(<CommitChip hash="0058aaa" open />);
    fireEvent.click(screen.getByRole("button", { name: "Abrir o commit 0058aaa" }));
    expect(await screen.findByText("Corpo da mensagem.")).toBeTruthy();
    expect(spies.historyCommit).toHaveBeenCalledWith(10, "0058aaa", expect.any(Number));
    // Inside the task row the chip is a label, not a nested button.
    render(<CommitChip hash="0057aaa" />);
    expect(screen.queryByRole("button", { name: "Abrir o commit 0057aaa" })).toBeNull();
  });
});
