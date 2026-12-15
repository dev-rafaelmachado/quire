// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { InstanceSummary, ProjectSummary, SpecSummary } from "../../lib/ipc";
import { tipOf } from "../../ui/tooltip.testing";
import { QUEUE_LOCATION, useNavigation } from "../navigation/store";
import { Sidebar } from "./Sidebar";
import { WorkspaceStatus } from "./WorkspaceStatus";
import { useWorkspace } from "./store";

function instance(id: number, over: Partial<InstanceSummary> = {}): InstanceSummary {
  return {
    id,
    path: `/ws/p/.specs/features/s${id}`,
    repoRoot: "/ws/p",
    branch: "main",
    kind: "checkout",
    mtimeMs: 1,
    sameAsDefault: true,
    contentHash: "h",
    title: null,
    status: null,
    issueUrl: null,
    progress: null,
    ...over,
  };
}

const s142: SpecSummary = {
  id: 1,
  folder: "acme-142-service-tokens",
  issueKey: "ACME-142",
  instances: [
    instance(1, { title: "ACME-142 — Tokens de serviço", progress: [7, 8] }),
    instance(2, { kind: "worktree", repoRoot: "/wt/a", progress: [8, 8], sameAsDefault: false }),
  ],
  defaultIndex: 0,
  versionsBadge: 2,
};
const s170: SpecSummary = {
  id: 2,
  folder: "acme-170-rate-limit",
  issueKey: "ACME-170",
  instances: [instance(3, { title: "ACME-170 — Limite de taxa", progress: [3, 3] })],
  defaultIndex: 0,
  versionsBadge: null,
};
const projects: ProjectSummary[] = [
  { id: 1, key: "/ws/p/.git", name: "acme_gateway", alias: null, preset: "sdd", suggestedPreset: null, gitWarning: null, specs: [s142, s170] },
];

beforeEach(() => {
  useWorkspace.setState({
    projects,
    loaded: true,
    error: null,
    text: "",
    status: "all",
    collapsed: {},
    selectedSpecId: null,
    config: { path: null, error: null, scanPaths: ["/ws"], pollIntervalMs: 3000, projects: [], presets: [], theme: null, language: null, scanPathStatus: [], editable: true, rememberSeen: true, onOpen: "home", recents: 8 },
    scan: { phase: "done", found: 2, processed: 2, total: 2, errors: [{ path: "/missing", code: "path_not_found", message: "path does not exist: /missing" }], message: null, code: null },
  });
});
afterEach(cleanup);

describe("Sidebar", () => {
  it("does not say there is no scan folder when the config could not be read (MSG-01)", () => {
    const config = useWorkspace.getState().config!;
    useWorkspace.setState({ config: { ...config, scanPaths: [], editable: false, error: { code: "config_parse", message: "config.toml line 2, column 1: x" } } });
    render(<Sidebar />);
    expect(screen.getByText("Configuração não lida")).toBeTruthy();
    expect(screen.queryByText("Nenhuma pasta de busca configurada")).toBeNull();
    expect(screen.getByText(/config.toml com erro de sintaxe/)).toBeTruthy();
  });

  it("does not say there are no specs when the config could not be read, until it is read (MSG-01)", () => {
    const config = useWorkspace.getState().config!;
    useWorkspace.setState({ projects: [], config: { ...config, scanPaths: [], editable: false, error: { code: "config_parse", message: "config.toml line 2, column 1: x" } } });
    const { container } = render(<Sidebar />);
    const list = container.querySelector<HTMLElement>("[data-sidebar-list]")!;
    expect(list.textContent).toBe("Não deu para ler a configuração");
    expect(within(list).queryByRole("button")).toBeNull();

    // Read, but nothing found yet: the normal empty state.
    act(() => useWorkspace.setState({ config }));
    expect(within(list).getByText("Nenhuma spec encontrada ainda.")).toBeTruthy();
    expect(within(list).getByRole("button", { name: "Abrir Preferências" })).toBeTruthy();
    act(() => useWorkspace.setState({ projects }));
    expect(within(list).getByRole("group", { name: "acme_gateway" })).toBeTruthy();
  });

  it("names a busy index in the footer with the status bar's typed reason, short (T30)", () => {
    useWorkspace.setState({
      scan: { phase: "failed", found: 0, processed: 0, total: 0, errors: [], message: "index busy: database is locked", code: "index_busy" },
    });
    render(<Sidebar />);
    const label = screen.getByText("Índice ocupado");
    expect(label.getAttribute("title")).toBe("Índice ocupado por outra operação; nova tentativa automática em instantes");
    expect(screen.queryByText(/erro no cache/)).toBeNull();
    expect(screen.queryByText(/database is locked/)).toBeNull();
  });

  it("lists projects and specs with state, progress and the versions badge", () => {
    render(<Sidebar />);
    const group = screen.getByRole("group", { name: "acme_gateway" });
    expect(within(group).getByText("Tokens de serviço")).toBeTruthy();
    expect(within(group).getByRole("button", { name: "ACME-142 Tokens de serviço, Em andamento" }).getAttribute("aria-describedby")).toBeTruthy();
    expect(within(group).getByText("Progresso: 7 de 8 tarefas, 2 versões")).toBeTruthy();
    expect(within(group).getByText("Em andamento")).toBeTruthy();
    expect(within(group).getByRole("progressbar", { name: "Progresso: 7 de 8 tarefas" })).toBeTruthy();
    expect(within(group).getByText("Concluído")).toBeTruthy();
  });

  it("shows the git warning of a project as a tooltip", () => {
    useWorkspace.setState({ projects: [{ ...projects[0]!, gitWarning: "folder is not inside a git repository" }] });
    render(<Sidebar />);
    const warning = screen.getByRole("img", {
      name: "Sem identidade git, projeto agrupado pelo nome da pasta: folder is not inside a git repository",
    });
    expect(tipOf(warning)).toBe(warning.getAttribute("aria-label"));
  });

  it("uses the app tooltip, never a native title, on the suggestion and the highlight bar", () => {
    useWorkspace.setState({
      projects: [{ ...projects[0]!, suggestedPreset: "acme_preset", gitWarning: "folder is not inside a git repository" }],
      highlight: { specIds: [142], query: "acme_branch" },
    });
    render(<Sidebar />);
    expect(tipOf(screen.getByRole("img", { name: /Sem identidade git/ }))).toMatch(/folder is not inside a git repository/);
    expect(tipOf(screen.getByRole("button", { name: "Dispensar sugestão" }))).toBe("Dispensar sugestão");
    expect(tipOf(screen.getByRole("button", { name: "Limpar destaque" }))).toBe("Limpar destaque");
    expect(tipOf(screen.getByRole("button", { name: "Limpar destaque" }).closest("[role=status]") as HTMLElement)).toBe("acme_branch");
    useWorkspace.setState({ highlight: null });
  });

  it("filters by text and by status", () => {
    render(<Sidebar />);
    fireEvent.change(screen.getByLabelText("Filtrar specs"), { target: { value: "170" } });
    expect(screen.queryByText("Tokens de serviço")).toBeNull();
    expect(screen.getByText("Limite de taxa")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Filtrar specs"), { target: { value: "" } });
    fireEvent.click(screen.getByRole("radio", { name: "Em andamento" }));
    expect(screen.getByText("Tokens de serviço")).toBeTruthy();
    expect(screen.queryByText("Limite de taxa")).toBeNull();
  });

  it("shows scan path errors with the reason (DSC-05)", () => {
    render(<Sidebar />);
    expect(screen.getByText("/missing: a pasta não existe")).toBeTruthy();
  });

  it("leaves the counts to the status bar: each count is said once in the window (RL-16)", () => {
    const { container } = render(
      <>
        <Sidebar />
        <WorkspaceStatus />
      </>,
    );
    const counts = container.querySelector("[data-workspace-counts]") as HTMLElement;
    expect(counts.textContent).toContain("2 specs · 1 projeto · 1 worktree extra");
    for (const text of ["2 specs", "1 projeto", "1 worktree extra"]) {
      expect(container.textContent?.split(text)).toHaveLength(2);
    }
  });

  it("selects a spec and collapses a project", () => {
    render(<Sidebar />);
    fireEvent.click(screen.getByText("Limite de taxa"));
    expect(useWorkspace.getState().selectedSpecId).toBe(2);
    fireEvent.click(screen.getByRole("button", { name: "Recolher acme_gateway" }));
    expect(screen.queryByText("Limite de taxa")).toBeNull();
  });

  it("starts with 'Precisa de mim', selected while the queue shows, and a spec opened from it is a step back (A2b)", () => {
    useNavigation.setState({ back: [], forward: [] });
    render(<Sidebar />);
    const entry = screen.getByRole("button", { name: "Precisa de mim" });
    // First stop of the keyboard in the sidebar, a real button with its shortcut.
    const first = [...document.querySelectorAll<HTMLElement>("button, input")][0];
    expect(first).toBe(entry);
    expect(entry.getAttribute("aria-current")).toBe("page");
    expect(entry.getAttribute("aria-keyshortcuts")).toBe("Alt+Home");
    expect(tipOf(entry)).toBe("Precisa de mim (Alt+Home)");
    fireEvent.click(screen.getByText("Limite de taxa"));
    expect(useWorkspace.getState().selectedSpecId).toBe(2);
    expect(entry.getAttribute("aria-current")).toBeNull();
    // The queue it left is where Alt+← and the back arrow go.
    expect(useNavigation.getState().back).toEqual([QUEUE_LOCATION]);
    fireEvent.click(entry);
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    expect(entry.getAttribute("aria-current")).toBe("page");
    // Neither the preferences nor the search count as the queue.
    act(() => useWorkspace.setState({ prefsOpen: true }));
    expect(screen.getByRole("button", { name: "Precisa de mim" }).getAttribute("aria-current")).toBeNull();
    fireEvent.click(entry);
    expect(useWorkspace.getState().prefsOpen).toBe(false);
  });
});
