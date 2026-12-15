// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConfigView, CopyRef, QueueFilter, QueueView as View, ReasonResolution, WaitingView } from "../../lib/ipc";

const triageQueue = vi.fn();
const triageResolve = vi.fn();
const triageCompare = vi.fn();
const reloadConfig = vi.fn();
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => e,
  commands: {
    triageQueue: (...a: unknown[]) => triageQueue(...a),
    triageResolve: (...a: unknown[]) => triageResolve(...a),
    triageCompare: (...a: unknown[]) => triageCompare(...a),
    reloadConfig: () => reloadConfig(),
    getSpec: async () => Promise.reject({ code: "not_found", message: "" }),
  },
  events: { triageChanged: { listen: async () => () => undefined } },
}));

const { QueueView } = await import("./QueueView");
const { useQueue } = await import("./store");
const { demoView, holdQueueLoading, LOADING_FOUND } = await import("./demo");
const { setQueueSource } = await import("./store");
const { kindLabel, NO_FILTER, NOTE_MAX, reasonText, rowsOf, taskNote } = await import("./model");
const { useWorkspace } = await import("../workspace/store");
const { useSpecView } = await import("../spec-view/store");
const { useNavigation, installNavigationKeys } = await import("../navigation/store");
const { useEditor } = await import("../editor/store");

const { tipOf } = await import("../../ui/tooltip.testing");

const NOW = Date.UTC(2026, 11, 10, 12, 0, 0);
const queue = (filter: QueueFilter = NO_FILTER) => demoView("queue", filter, NOW);

function found(view: View, kind: string, specId = 77, instanceId = 78): ReasonResolution {
  const reason = view.groups.flatMap((g) => g.copies.flatMap((c) => c.reasons)).find((r) => r.signal.kind === kind);
  if (!reason) throw new Error(kind);
  return { resolution: { kind: "found", origin: reason.signal.origin }, specId, instanceId };
}

type Divergence = NonNullable<View["groups"][number]["divergence"]>;

const INFRA = { projects: ["acme_infra"], kinds: [] };

/** The acme_infra queue with its divergence changed by `f`, or without it when `f` gives null. */
function withDivergence(f: (d: Divergence) => Divergence | null): View {
  const view = queue(INFRA);
  return {
    ...view,
    groups: view.groups.flatMap((g) => {
      if (!g.divergence) return [g];
      const d = f(g.divergence);
      return d ? [{ ...g, divergence: d }] : [];
    }),
  };
}

/** A third copy of the diverged spec, in another worktree. */
function thirdCopy(like: CopyRef): CopyRef {
  const repoRoot = like.repoRoot.replace("queue-metrics", "queue-metrics-b");
  return { ...like, identity: { ...like.identity, copy: repoRoot }, instanceId: like.instanceId + 100, repoRoot, path: `${repoRoot}/${like.relPath}`, branch: "feat/queue-metrics-b" };
}

function divergedRow(): HTMLElement {
  return rows().find((r) => r.textContent?.includes("Cópias divergem")) as HTMLElement;
}

function projectButton(): HTMLElement {
  return screen.getByRole("button", { name: /^Projeto / });
}

function pickProject(name: RegExp): void {
  fireEvent.click(projectButton());
  fireEvent.click(screen.getByRole("menuitemradio", { name }));
}

/** The rows of the queue proper (each row also has its action buttons, T32). */
function rows(): HTMLElement[] {
  return [...screen.getByRole("list", { name: /Motivos/ }).querySelectorAll<HTMLElement>("[data-row]")];
}

beforeEach(() => {
  vi.spyOn(Date, "now").mockReturnValue(NOW + 60_000);
  triageQueue.mockReset();
  triageResolve.mockReset();
  triageCompare.mockReset();
  triageQueue.mockImplementation(async (filter: QueueFilter) => queue(filter));
  useQueue.setState({ filter: NO_FILTER, view: null, answered: false, error: null, focused: null, scrollTop: 0, opening: null, notice: null, expanded: {}, waitingOpen: false });
  useWorkspace.setState({ projects: [], selectedSpecId: null, prefsOpen: false, config: null, scan: null });
  useSpecView.setState({ specId: null, detail: null, chosen: {}, requestedTab: null, flashLine: null });
  useNavigation.setState({ back: [], forward: [] });
  useEditor.setState({ dirty: false, buffer: null });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("Precisa de mim (A2b)", () => {
  it("lists every reason grouped by spec, with kind, project, path, copy and age (QUE-01)", async () => {
    render(<QueueView />);
    expect(await screen.findByRole("heading", { name: /Repetir cobrança de fatura/ })).toBeTruthy();
    expect(screen.getByText("6 specs precisam de você")).toBeTruthy();
    const group = screen.getByRole("heading", { name: /Repetir cobrança de fatura/ }).closest("li") as HTMLElement;
    expect(within(group).getByText("acme_billing")).toBeTruthy();
    const [gate, lint] = [...group.querySelectorAll<HTMLElement>("[data-row]")];
    // Most urgent first; a failure is a word and an icon, not a colour alone.
    expect(gate?.textContent).toContain("Gate falhou");
    expect(gate?.textContent).toContain("review, linha 14 de gates.jsonl");
    expect(gate?.textContent).toContain("ACME-101-invoice-retry");
    expect(gate?.textContent).toContain("feat/invoice-retry · acme_billing-wt/invoice-retry");
    expect(gate?.textContent).toContain("há 1 hora");
    expect(gate?.querySelector("svg")).toBeTruthy();
    expect(lint?.textContent).toContain("Erro de estrutura");
    // Two tasks awaiting a person in the same copy are one row, in the accent tone.
    const review = rows().find((r) => r.textContent?.includes("Aguardando você")) as HTMLElement;
    // The notes tell a code review from a manual test, both "review" notes.
    expect(review.textContent).toContain("Tarefas T4, T6: aguardando revisão de código; aguardando teste manual");
    expect(review.querySelector(".text-acc, .bg-acc-bg")).toBeTruthy();
    expect(rows().some((r) => r.textContent?.includes("Cópias divergem"))).toBe(true);
    expect(rows().some((r) => r.textContent?.includes("Concluída sem gate"))).toBe(true);
  });

  it("leads the path line with the spec folder, which the copy never squeezes; the whole path is the tooltip", async () => {
    render(<QueueView />);
    await screen.findByRole("heading", { name: /Repetir cobrança/ });
    const gate = rows()[0] as HTMLElement;
    const line = gate.querySelector("[data-copy-line]") as HTMLElement;
    const [folder, , copy] = Array.from(line.children) as HTMLElement[];
    // At 960 px "specs/ACME-101-invoice-re…" lost the name: now the name comes first and holds
    // its width, cut at its end only when it alone overflows; the copy label gives way first.
    expect(folder?.textContent).toBe("ACME-101-invoice-retry");
    expect(folder?.className).toMatch(/\bflex-none\b/);
    expect(folder?.className).toMatch(/\btruncate\b/);
    expect(folder?.className).toMatch(/\bmax-w-full\b/);
    expect(copy?.textContent).toBe("feat/invoice-retry · acme_billing-wt/invoice-retry");
    expect(copy?.className).toMatch(/\bmin-w-0\b.*\btruncate\b/);
    expect(line.hasAttribute("title")).toBe(false);
    expect(tipOf(gate)).toBe("/home/dev/acme/acme_billing-wt/invoice-retry/specs/ACME-101-invoice-retry");
  });

  it("uses the app tooltip, never a native title, on every row, button and path", async () => {
    const filter = { projects: ["acme_infra"], kinds: [] };
    const view = queue(filter);
    const metrics = view.groups.find((g) => g.spec === "ACME-322-queue-metrics") as View["groups"][number];
    const divergence = metrics.divergence as NonNullable<View["groups"][number]["divergence"]>;
    // Without a pair the versions are listed, one button per copy.
    triageQueue.mockResolvedValue({ ...view, groups: view.groups.map((g) => (g === metrics ? { ...g, divergence: { ...divergence, pair: null } } : g)) });
    useQueue.setState({ filter, notice: { kind: "gone" }, expanded: { [`acme_infra\u0000ACME-322-queue-metrics`]: true }, waitingOpen: true });
    const { container } = render(<QueueView />);
    await screen.findByRole("heading", { name: /Métricas da fila/ });
    expect(container.querySelectorAll("[title]")).toHaveLength(0);
    expect(tipOf(screen.getByRole("button", { name: "Remover filtro acme_infra" }))).toBe("Remover filtro acme_infra");
    expect(tipOf(screen.getByRole("button", { name: "Fechar aviso" }))).toBe("Fechar aviso");
    const [main] = divergence.versions[0] ?? [];
    expect(tipOf(screen.getAllByRole("button", { name: /^Abrir / })[0] as HTMLElement)).toBe(main?.path);
    cleanup();

    // The rest of the screen: what waits for something else, and the unknown states.
    triageQueue.mockImplementation(async (f: QueueFilter) => queue(f));
    useQueue.setState({ filter: NO_FILTER, view: null, notice: null });
    const all = render(<QueueView />);
    const waiting = await screen.findByRole("button", { name: /tarefa T3 espera outra coisa/ });
    expect(all.container.querySelectorAll("[title]")).toHaveLength(0);
    expect(tipOf(waiting)).toBe("/home/dev/acme/acme_portal/specs/ACME-230-session-audit");
    const unknown = screen.getByText("sem summary.md, sem tasks.md").closest("li") as HTMLElement;
    expect(tipOf(within(unknown).getByText("main · acme_billing"))).toBe("/home/dev/acme/acme_billing/specs/ACME-099-legacy-notes");
  });

  it("names tasks waiting on the author with their note, short and cut at the end", () => {
    const g = queue().groups.find((x) => x.spec === "ACME-310-backup-rotation") as View["groups"][number];
    const [row] = rowsOf(g);
    expect(row && kindLabel(row.type === "reason" ? row.kind : "diverged")).toBe("Aguardando você");
    expect(row && reasonText(row)).toBe("Tarefas T4, T6: aguardando revisão de código; aguardando teste manual");
    const reasons = g.copies[0]?.reasons ?? [];
    // One note, once, however many tasks carry it; none leaves the tasks alone.
    const same = reasons.map((r) => ({ ...r, signal: { ...r.signal, detail: "aguardando revisão" } }));
    expect(taskNote(same)).toBe("aguardando revisão");
    expect(taskNote(reasons.map((r) => ({ ...r, signal: { ...r.signal, detail: null } })))).toBeNull();
    const long = taskNote([{ ...(reasons[0] as (typeof reasons)[number]), signal: { ...(reasons[0] as (typeof reasons)[number]).signal, detail: "aguardando teste manual ".repeat(10) } }]) as string;
    expect(long.length).toBeLessThanOrEqual(NOTE_MAX);
    expect(long.endsWith("…")).toBe(true);
    expect(long.startsWith("aguardando teste manual")).toBe(true);
  });

  it("says in words why a file or the folder was not read, never by the internal code (MSG-03, MSG-04)", () => {
    const rows = queue().groups.flatMap(rowsOf);
    const row = rows.find((r) => r.type === "reason" && r.kind === "unreadable");
    if (row?.type !== "reason") throw new Error("no unreadable row in the demo queue");
    const said = (file: string, reason: string) =>
      reasonText({ ...row, reasons: row.reasons.map((r) => ({ ...r, signal: { ...r.signal, origin: { kind: "file" as const, file, reason } } })) });
    expect(said("spec.md", "special_file")).toBe("spec.md: arquivo especial, não lido");
    expect(said(".", "folder_outside")).not.toContain("folder_outside");
    expect(said("spec.md", "Permission denied (os error 13)")).toBe("spec.md: Permission denied (os error 13)");
  });

  it("names the file that changed since seen, not a count alone", () => {
    const changed = (spec: string) => {
      const g = queue().groups.find((x) => x.spec === spec) as View["groups"][number];
      return rowsOf(g).find((r) => r.type === "reason" && r.kind === "changed");
    };
    const one = changed("ACME-310-backup-rotation");
    expect(one && kindLabel("changed")).toBe("Mudou desde o visto");
    expect(one && reasonText(one)).toBe("spec.md");
    // Several files are one row: the first one named, the rest counted.
    const many = changed("ACME-215-avatar-upload");
    expect(many && reasonText(many)).toBe("design.md e mais 2");
  });

  it("opens the reason in its own copy, as from the queue, and Alt+← comes back as it was (QUE-02)", async () => {
    const uninstall = installNavigationKeys(window);
    const { unmount } = render(<QueueView />);
    await screen.findByRole("heading", { name: /Repetir cobrança/ });
    pickProject(/^acme_billing/);
    await waitFor(() => expect(triageQueue).toHaveBeenLastCalledWith({ projects: ["acme_billing"], kinds: [] }));
    await waitFor(() => expect(rows()).toHaveLength(3));
    const [first, second] = rows() as [HTMLElement, HTMLElement];
    first.focus();
    fireEvent.keyDown(first, { key: "ArrowDown" });
    expect(document.activeElement).toBe(second);
    const view = queue({ projects: ["acme_billing"], kinds: [] });
    triageResolve.mockResolvedValue(found(view, "lint-error"));
    fireEvent.click(second);
    const lint = view.groups[0]?.copies[0]?.copy;
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBe(77));
    expect(triageResolve).toHaveBeenCalledWith(expect.objectContaining({ project: "acme_billing", spec: "ACME-101-invoice-retry", copy: lint?.identity.copy }));
    expect(useSpecView.getState()).toMatchObject({ chosen: { 77: 78 }, requestedTab: "tasks.md", flashLine: 42 });
    // App opens the selected spec: it is marked as opened from the queue (SEEN-01).
    await useSpecView.getState().open(77);
    expect(useSpecView.getState().origin).toBe("queue");
    unmount();

    fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBeNull());
    render(<QueueView />);
    expect(projectButton().textContent).toContain("acme_billing");
    expect(document.activeElement?.getAttribute("aria-label")).toContain("Erro de estrutura");
    uninstall();
  });

  it("combines the project and kind filters, shows them as chips and clears them (QUE-03)", async () => {
    render(<QueueView />);
    await screen.findByRole("heading", { name: /Repetir cobrança/ });
    pickProject(/^acme_billing/);
    await waitFor(() => expect(rows()).toHaveLength(3));
    fireEvent.click(screen.getByRole("radio", { name: /Gate falhou/ }));
    await waitFor(() => expect(triageQueue).toHaveBeenLastCalledWith({ projects: ["acme_billing"], kinds: ["gate-failed"] }));
    await waitFor(() => expect(rows()).toHaveLength(1));
    expect(rows()[0]?.textContent).toContain("Gate falhou");
    const chips = screen.getByRole("group", { name: "Filtros ativos" });
    expect(within(chips).getByRole("button", { name: "Remover filtro acme_billing" })).toBeTruthy();
    fireEvent.click(within(chips).getByRole("button", { name: "Remover filtro Gate falhou" }));
    await waitFor(() => expect(triageQueue).toHaveBeenLastCalledWith({ projects: ["acme_billing"], kinds: [] }));
    fireEvent.click(screen.getByRole("radio", { name: /Bloqueada/ }));
    await waitFor(() => expect(rows()).toHaveLength(1));
    fireEvent.click(within(screen.getByRole("group", { name: "Filtros ativos" })).getByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(triageQueue).toHaveBeenLastCalledWith(NO_FILTER));
    await waitFor(() => expect(screen.queryByRole("group", { name: "Filtros ativos" })).toBeNull());
  });

  it("picks the project from an app-drawn menu, by keyboard as well (QUE-03)", async () => {
    render(<QueueView />);
    await screen.findByRole("heading", { name: /Repetir cobrança/ });
    expect(screen.queryByRole("combobox")).toBeNull();
    const button = projectButton();
    // The name says the field and its value; the menu is a popup of the button.
    expect(button.getAttribute("aria-labelledby")?.split(" ").map((id) => document.getElementById(id)?.textContent).join(" ")).toBe("Projeto Todos os projetos");
    expect(button.getAttribute("aria-haspopup")).toBe("menu");
    expect(button.getAttribute("aria-expanded")).toBe("false");
    // `/` goes to it from anywhere but a text field.
    fireEvent.keyDown(document.body, { key: "/" });
    expect(document.activeElement).toBe(button);
    // ↓ opens on the checked item.
    fireEvent.keyDown(button, { key: "ArrowDown" });
    const menu = screen.getByRole("menu", { name: "Projeto" });
    expect(button.getAttribute("aria-expanded")).toBe("true");
    expect(button.getAttribute("aria-controls")).toBe(menu.id);
    const items = within(menu).getAllByRole("menuitemradio");
    expect(items.map((i) => i.textContent)).toEqual(["Todos os projetos", "acme_billing (2)", "acme_portal (2)", "acme_infra (2)"]);
    expect(items[0]?.getAttribute("aria-checked")).toBe("true");
    expect(document.activeElement).toBe(items[0]);
    // Esc closes and gives the focus back, picking nothing.
    fireEvent.keyDown(items[0] as HTMLElement, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(button);
    // ↑ opens on the last; the arrows move; Enter (a click on a button) picks.
    fireEvent.keyDown(button, { key: "ArrowUp" });
    const again = within(screen.getByRole("menu")).getAllByRole("menuitemradio");
    expect(document.activeElement).toBe(again[3]);
    fireEvent.keyDown(again[3] as HTMLElement, { key: "ArrowUp" });
    expect(document.activeElement).toBe(again[2]);
    fireEvent.click(again[2] as HTMLElement);
    await waitFor(() => expect(triageQueue).toHaveBeenLastCalledWith({ projects: ["acme_portal"], kinds: [] }));
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(button);
    await waitFor(() => expect(button.textContent).toContain("acme_portal"));
    // Reopened, the checked project has the focus; a click outside closes it.
    fireEvent.click(button);
    const checked = within(screen.getByRole("menu")).getByRole("menuitemradio", { checked: true });
    expect(checked.textContent).toBe("acme_portal (2)");
    expect(document.activeElement).toBe(checked);
    fireEvent.pointerDown(document.body);
    expect(screen.queryByRole("menu")).toBeNull();
  });

  describe("tells its states apart (QUE-04)", () => {
    it("loading", () => {
      triageQueue.mockReturnValue(new Promise(() => undefined));
      useWorkspace.setState({ scan: { phase: "scanning", found: 4, processed: 0, total: 0, errors: [], message: null, code: null } });
      render(<QueueView />);
      expect(screen.getByRole("status").textContent).toContain("Montando a fila… 4 specs encontradas até agora");
    });

    it("loading, held by ?demo=queueloading for as long as the page is open", async () => {
      useQueue.setState({ view: queue() });
      const stop = holdQueueLoading();
      try {
        render(<QueueView />);
        const status = screen.getByRole("status");
        expect(status.textContent).toContain(`Montando a fila… ${LOADING_FOUND} specs encontradas até agora`);
        expect(status.querySelectorAll(".animate-pulse").length).toBeGreaterThan(0);
        // A real scan round ending, or the queue asked again, does not end it.
        act(() => useWorkspace.setState({ scan: { phase: "done", found: 3, processed: 3, total: 3, errors: [], message: null, code: null } }));
        await act(async () => {
          void useQueue.getState().load();
          await new Promise((r) => setTimeout(r, 20));
        });
        expect(useQueue.getState().view).toBeNull();
        expect(screen.getByRole("status").textContent).toContain(`${LOADING_FOUND} specs encontradas até agora`);
        expect(triageQueue).not.toHaveBeenCalled();
      } finally {
        stop();
        setQueueSource(null);
      }
    });

    it("no workspace", async () => {
      triageQueue.mockResolvedValue({ ...queue(), roots: [], groups: [] });
      render(<QueueView />);
      expect(await screen.findByText("Nenhuma pasta de busca configurada")).toBeTruthy();
      fireEvent.click(screen.getByRole("button", { name: /Abrir Preferências/ }));
      expect(useWorkspace.getState().prefsOpen).toBe(true);
    });

    describe("a config that cannot be read (MSG-01)", () => {
      const BROKEN: ConfigView = {
        path: "/home/dev/.config/quire/config.toml",
        error: { code: "config_preset_cycle", message: 'config.toml line 7, column 11: preset inheritance cycle: "a" -> "b" -> "a"' },
        errorAt: { line: 7, column: 11 },
        scanPaths: [],
        pollIntervalMs: 3000,
        projects: [],
        presets: ["generic", "sdd"],
        theme: null,
        language: "pt-BR",
        scanPathStatus: [],
        editable: false,
        rememberSeen: true,
        onOpen: "home",
        recents: 8,
      };

      beforeEach(() => {
        reloadConfig.mockReset();
        triageQueue.mockResolvedValue({ ...queue(), roots: [], groups: [] });
        useWorkspace.setState({ config: BROKEN });
      });

      it("shows the cause, the file and the line in place of the empty state", async () => {
        render(<QueueView before={<p>Continuar</p>} />);
        expect(await screen.findByRole("heading", { level: 2, name: "Não deu para ler a configuração" })).toBeTruthy();
        const alert = screen.getByRole("alert");
        expect(alert.textContent).toContain("config.toml com presets que herdam um do outro em círculo");
        expect(within(alert).getByText("/home/dev/.config/quire/config.toml")).toBeTruthy();
        expect(alert.textContent).toContain("linha 7, coluna 11");
        // The English text of the backend is only the folded detail.
        expect(within(alert).getByText(/preset inheritance cycle/).closest("details")?.open).toBe(false);
        await waitFor(() => expect(useQueue.getState().view).not.toBeNull());
        expect(screen.queryByText("Nenhuma pasta de busca configurada")).toBeNull();
        expect(screen.queryByText("Continuar")).toBeNull();
      });

      it("says nothing about a line it does not know", async () => {
        const { errorAt: _, ...rest } = BROKEN;
        useWorkspace.setState({ config: { ...rest, error: { code: "config_denied", message: "cannot read config.toml: Permission denied (os error 13)" } } });
        render(<QueueView />);
        const alert = await screen.findByRole("alert");
        expect(alert.textContent).toContain("sem permissão para ler ou gravar o config.toml");
        expect(alert.textContent).toContain("/home/dev/.config/quire/config.toml");
        expect(alert.textContent).not.toMatch(/linha/);
      });

      it("offers no new read when no file was read (a relative QUIRE_CONFIG)", async () => {
        const { errorAt: _, ...rest } = BROKEN;
        useWorkspace.setState({ config: { ...rest, path: null, error: { code: "config_env_relative", message: "QUIRE_CONFIG must be an absolute path, got quire.toml" } } });
        render(<QueueView />);
        expect((await screen.findByRole("alert")).textContent).toContain("QUIRE_CONFIG precisa ser um caminho absoluto");
        expect(screen.queryByRole("button", { name: "Tentar de novo" })).toBeNull();
      });

      it("reads the file again: says when it is still wrong, and goes away once it is fixed", async () => {
        render(<QueueView />);
        const retry = await screen.findByRole("button", { name: "Tentar de novo" });
        reloadConfig.mockResolvedValueOnce({ ...BROKEN, error: { code: "config_parse", message: "config.toml line 2, column 1: x" }, errorAt: { line: 2, column: 1 } });
        fireEvent.click(retry);
        expect(await screen.findByText(/linha 2, coluna 1/)).toBeTruthy();
        expect(screen.getByRole("status").textContent).toBe("O arquivo foi lido de novo e ainda não dá para usar.");

        const { errorAt: _, ...rest } = BROKEN;
        reloadConfig.mockResolvedValueOnce({ ...rest, error: null, editable: true, scanPaths: ["/home/dev/acme"] });
        triageQueue.mockResolvedValue(demoView("queueempty", NO_FILTER, NOW));
        fireEvent.click(retry);
        expect(await screen.findByText("Nada precisa de você")).toBeTruthy();
        expect(screen.queryByText("Não deu para ler a configuração")).toBeNull();
        expect(document.activeElement).toBe(screen.getByRole("heading", { level: 1 }));
      });
    });

    it("no root readable", async () => {
      triageQueue.mockResolvedValue(demoView("queueroot", NO_FILTER, NOW));
      render(<QueueView />);
      expect(await screen.findByText("Não deu para ler as pastas de busca")).toBeTruthy();
      expect(screen.getByText(/pasta não encontrada/)).toBeTruthy();
      expect(screen.queryByText("Nada precisa de você")).toBeNull();
    });

    it("partial: the rest of the queue, with the unreadable root named", async () => {
      triageQueue.mockResolvedValue(demoView("queuepartial", NO_FILTER, NOW));
      render(<QueueView />);
      expect(await screen.findByText(/1 pasta não pôde ser lida/)).toBeTruthy();
      expect(screen.getByText(/\/mnt\/acme_share: sem permissão para ler a pasta/)).toBeTruthy();
      expect(rows().length).toBeGreaterThan(0);
    });

    it("a refused spec folder is named with its reason (ESC-03)", async () => {
      const path = "/w/acme/.specs/features/spec-x";
      const pathErrors = [{ path, code: "folder_outside", message: "x" }];
      triageQueue.mockResolvedValue({ ...queue(), pathErrors });
      render(<QueueView />);
      expect(await screen.findByText(new RegExp(`${path}.*a pasta aponta para fora da worktree`))).toBeTruthy();
      expect(screen.queryByText(/folder_outside/)).toBeNull();
    });

    it("no match for the filters", async () => {
      useQueue.setState({ filter: { projects: ["acme_portal"], kinds: ["blocked"] } });
      render(<QueueView />);
      expect(await screen.findByText("Nada com estes filtros")).toBeTruthy();
      expect(screen.getByText("Sem filtros, 6 specs precisam de você.")).toBeTruthy();
      expect(screen.queryByText("Nada precisa de você")).toBeNull();
    });

    it("verified empty", async () => {
      triageQueue.mockResolvedValue(demoView("queueempty", NO_FILTER, NOW));
      render(<QueueView />);
      expect(await screen.findByText("Nada precisa de você")).toBeTruthy();
      expect(screen.getByText("Verificadas 14 specs em 3 projetos, há 3 min.")).toBeTruthy();
    });
  });

  it("drops an older answer and one for another filter (QUE-05)", async () => {
    const pending: Array<(v: View) => void> = [];
    triageQueue.mockImplementation(() => new Promise<View>((resolve) => pending.push(resolve)));
    const a = { projects: ["acme_billing"], kinds: [] };
    const b = { projects: ["acme_infra"], kinds: [] };
    useQueue.getState().setFilter(a);
    useQueue.getState().setFilter(b);
    await act(async () => pending[1]?.(queue(b)));
    await act(async () => pending[0]?.(queue(a)));
    expect(useQueue.getState().view?.filter).toEqual(b);
    // A late answer echoing another filter is dropped too.
    void useQueue.getState().load();
    await act(async () => pending[2]?.(queue(a)));
    expect(useQueue.getState().view?.filter).toEqual(b);
  });

  it("an unknown state is never a row; it is summed up apart (QUE-06)", async () => {
    render(<QueueView />);
    await screen.findByRole("heading", { name: /Repetir cobrança/ });
    expect(screen.getByText("1 cópia sem estado reconhecido")).toBeTruthy();
    expect(screen.getByText("sem summary.md, sem tasks.md")).toBeTruthy();
    expect(rows().some((r) => r.textContent?.includes("ACME-099"))).toBe(false);
  });

  it("moves with the arrows, / goes to the filters, and names spec, reason and copy (QUE-07)", async () => {
    render(<QueueView />);
    await screen.findByRole("heading", { name: /Repetir cobrança/ });
    const list = rows();
    expect(list.filter((r) => r.tabIndex === 0)).toHaveLength(1);
    list[0]?.focus();
    fireEvent.keyDown(list[0] as HTMLElement, { key: "ArrowDown" });
    expect(document.activeElement).toBe(list[1]);
    fireEvent.keyDown(list[1] as HTMLElement, { key: "ArrowUp" });
    expect(document.activeElement).toBe(list[0]);
    expect(list[0]?.getAttribute("aria-label")).toBe(
      "ACME-101 Repetir cobrança de fatura: Gate falhou, review, linha 14 de gates.jsonl, na cópia feat/invoice-retry · acme_billing-wt/invoice-retry, há 1 hora",
    );
    fireEvent.keyDown(list[0] as HTMLElement, { key: "/" });
    expect(document.activeElement).toBe(projectButton());
  });

  it("keeps the filters accessible by the queue shortcut in a short window (T31)", async () => {
    vi.stubGlobal("innerHeight", 400); // 960×600 at 150%.
    try {
      render(<QueueView />);
      await screen.findByRole("heading", { name: /Repetir cobrança/ });
      const toggle = screen.getByRole("button", { name: "Filtros da fila" });
      expect(toggle.getAttribute("aria-expanded")).toBe("false");
      expect(screen.queryByRole("group", { name: "Filtros da fila" })).toBeNull();
      fireEvent.keyDown(rows()[0]!, { key: "/" });
      expect(document.activeElement).toBe(toggle);
      fireEvent.click(toggle);
      expect(toggle.getAttribute("aria-expanded")).toBe("true");
      fireEvent.keyDown(toggle, { key: "/" });
      expect(document.activeElement).toBe(projectButton());
      fireEvent.click(toggle);
      expect(screen.queryByRole("group", { name: "Filtros da fila" })).toBeNull();
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("a reason gone from its copy warns, refreshes and opens nothing (R4)", async () => {
    render(<QueueView />);
    await screen.findByRole("heading", { name: /Repetir cobrança/ });
    triageResolve.mockResolvedValue({ resolution: { kind: "gone" }, specId: null, instanceId: null });
    const calls = triageQueue.mock.calls.length;
    fireEvent.click(rows()[0] as HTMLElement);
    expect(await screen.findByText(/Esse motivo não está mais lá/)).toBeTruthy();
    expect(triageQueue.mock.calls.length).toBeGreaterThan(calls);
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    // The user stays in the queue, on that row or the nearest one.
    await waitFor(() => expect(rows()).toContain(document.activeElement));
    triageResolve.mockResolvedValue({ resolution: { kind: "ambiguous", candidates: [] }, specId: null, instanceId: null });
    fireEvent.click(rows()[0] as HTMLElement);
    expect(await screen.findByText(/aparece em mais de um lugar/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Fechar aviso" }));
    expect(screen.queryByText(/aparece em mais de um lugar/)).toBeNull();
  });

  it("a copy gone or copies equal again between showing and clicking open nothing, refresh and keep the focus in the queue (A2a)", async () => {
    useQueue.setState({ filter: INFRA });
    render(<QueueView />);
    await screen.findByRole("heading", { name: /Métricas da fila/ });
    const [[main], [wt]] = (queue(INFRA).groups.find((g) => g.divergence)?.divergence as Divergence).versions as [CopyRef[], CopyRef[]];
    // The worktree copy went away after the queue was shown: the command says so.
    triageCompare.mockResolvedValue({ resolution: { kind: "gone" }, pair: null });
    triageQueue.mockResolvedValue(withDivergence(() => null));
    const calls = triageQueue.mock.calls.length;
    // The row is a native button: Enter on it is this click.
    divergedRow().focus();
    fireEvent.click(divergedRow());
    expect(await screen.findByText(/Uma dessas cópias não está mais lá/)).toBeTruthy();
    expect(triageCompare).toHaveBeenCalledWith({ project: "acme_infra", spec: "ACME-322-queue-metrics", a: main?.identity.copy, b: wt?.identity.copy });
    expect(triageQueue.mock.calls.length).toBeGreaterThan(calls);
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    // The row left; the focus is on the nearest row still in the queue.
    await waitFor(() => expect(rows().some((r) => r.textContent?.includes("Cópias divergem"))).toBe(false));
    await waitFor(() => expect(rows()).toContain(document.activeElement));
    cleanup();

    // Both copies are the same again: the same outcome, its own words.
    triageQueue.mockImplementation(async (f: QueueFilter) => queue(f));
    useQueue.setState({ view: null, notice: null });
    render(<QueueView />);
    await screen.findByRole("heading", { name: /Métricas da fila/ });
    triageCompare.mockResolvedValue({ resolution: { kind: "converged" }, pair: null });
    triageQueue.mockResolvedValue(withDivergence(() => null));
    fireEvent.click(divergedRow());
    expect(await screen.findByText(/Essas cópias agora estão iguais/)).toBeTruthy();
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    await waitFor(() => expect(rows()).toContain(document.activeElement));
    cleanup();

    // Still different: they open, as the command found them.
    triageQueue.mockImplementation(async (f: QueueFilter) => queue(f));
    useQueue.setState({ view: null, notice: null });
    render(<QueueView />);
    await screen.findByRole("heading", { name: /Métricas da fila/ });
    triageCompare.mockResolvedValue({ resolution: { kind: "diverged", a: main?.identity, b: wt?.identity }, pair: [main, wt] });
    fireEvent.click(divergedRow());
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBe(main?.specId));
    expect(screen.queryByRole("status")?.textContent ?? "").not.toMatch(/não está mais lá|agora estão iguais/);
  });

  it("with three versions or more, two are picked with their boxes and compared once checked again (A2b)", async () => {
    const three = withDivergence((d) => {
      const wt = d.versions[1]?.[0] as CopyRef;
      return { ...d, versions: [...d.versions, [thirdCopy(wt)]], pair: null };
    });
    const [[v1], [v2], [v3]] = (three.groups.find((g) => g.divergence)?.divergence as Divergence).versions as [CopyRef[], CopyRef[], CopyRef[]];
    triageQueue.mockResolvedValue(three);
    useQueue.setState({ filter: INFRA });
    render(<QueueView />);
    await screen.findByRole("heading", { name: /Métricas da fila/ });
    const row = divergedRow();
    expect(row.textContent).toContain("Escolher");
    expect(row.getAttribute("aria-expanded")).toBe("false");
    // Enter on the row (a native button, so a click) shows the versions; nothing is asked of the core yet.
    row.focus();
    fireEvent.click(row);
    const picker = await screen.findByRole("group", { name: "Versões para comparar" });
    expect(row.getAttribute("aria-expanded")).toBe("true");
    expect(row.getAttribute("aria-controls")).toBe(picker.id);
    expect(triageCompare).not.toHaveBeenCalled();
    expect(within(picker).getByText(/Há mais de duas versões/)).toBeTruthy();
    const boxes = within(picker).getAllByRole("checkbox") as HTMLInputElement[];
    expect(boxes).toHaveLength(3);
    expect(boxes[2]?.getAttribute("aria-label")).toMatch(/^Comparar a versão 3 \(feat\/queue-metrics-b/);
    const compare = within(picker).getByRole("button", { name: "Comparar as duas" }) as HTMLButtonElement;
    expect(compare.disabled).toBe(true);
    // Two at most: a third pick lets the oldest go.
    fireEvent.click(boxes[2] as HTMLElement);
    expect(compare.disabled).toBe(true);
    fireEvent.click(boxes[0] as HTMLElement);
    expect(compare.disabled).toBe(false);
    fireEvent.click(boxes[1] as HTMLElement);
    expect(boxes.map((b) => b.checked)).toEqual([true, true, false]);
    // Each version can still be opened as it is.
    expect(within(picker).getAllByRole("button", { name: /^Abrir / })).toHaveLength(3);

    // Between showing and comparing, version 2 went away: nothing opens, the queue is refreshed.
    triageCompare.mockResolvedValueOnce({ resolution: { kind: "gone" }, pair: null });
    const two = withDivergence((d) => ({ ...d, versions: [[v1 as CopyRef], [v3 as CopyRef]], pair: [v1 as CopyRef, v3 as CopyRef] }));
    triageQueue.mockResolvedValue(two);
    fireEvent.click(compare);
    expect(await screen.findByText(/Uma dessas cópias não está mais lá/)).toBeTruthy();
    // In the order of the versions, whatever the order of the picks.
    expect(triageCompare).toHaveBeenLastCalledWith({ project: "acme_infra", spec: "ACME-322-queue-metrics", a: v1?.identity.copy, b: v2?.identity.copy });
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    await waitFor(() => expect(screen.queryByRole("group", { name: "Versões para comparar" })).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(divergedRow()));

    // Back to three; the picks start over and the two still different open.
    triageQueue.mockResolvedValue(three);
    useQueue.setState({ notice: null });
    await act(() => useQueue.getState().load());
    const again = await screen.findByRole("group", { name: "Versões para comparar" });
    const boxes2 = within(again).getAllByRole("checkbox") as HTMLInputElement[];
    expect(boxes2.map((b) => b.checked)).toEqual([false, false, false]);
    // Native boxes: Tab reaches each one and Space checks it.
    expect(boxes2.every((b) => b.tabIndex === 0)).toBe(true);
    fireEvent.click(boxes2[1] as HTMLElement);
    fireEvent.click(boxes2[2] as HTMLElement);
    triageCompare.mockResolvedValueOnce({ resolution: { kind: "diverged", a: v2?.identity, b: v3?.identity }, pair: [v2, v3] });
    fireEvent.click(within(again).getByRole("button", { name: "Comparar as duas" }));
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBe(v2?.specId));
    expect(triageCompare).toHaveBeenLastCalledWith({ project: "acme_infra", spec: "ACME-322-queue-metrics", a: v2?.identity.copy, b: v3?.identity.copy });
  });

  it("every row that opens something ends with an arrow; one that shows its versions points down and up (FIL-01)", async () => {
    const three = withDivergence((d) => ({ ...d, versions: [...d.versions, [thirdCopy(d.versions[1]?.[0] as CopyRef)]], pair: null }));
    const all = queue();
    triageQueue.mockResolvedValue({ ...all, groups: [...all.groups.filter((g) => !g.divergence), ...three.groups.filter((g) => g.divergence)] });
    useQueue.setState({ waitingOpen: true });
    render(<QueueView />);
    await screen.findByRole("button", { name: /tarefa T3 espera outra coisa/ });
    const arrowOf = (r: Element) => {
      const arrow = r.querySelector("[data-row-arrow]");
      expect(arrow, r.getAttribute("aria-label") ?? "").toBe(r.lastElementChild);
      // Decoration: the button already says what it does.
      expect(arrow?.getAttribute("aria-hidden")).toBe("true");
      return arrow?.getAttribute("data-row-arrow");
    };
    const row = divergedRow();
    const others = [...document.querySelectorAll("[data-row]")].filter((r) => r !== row);
    expect(others.length).toBeGreaterThan(5);
    expect(new Set(others.map(arrowOf))).toEqual(new Set(["open"]));
    expect(arrowOf(row)).toBe("expand");
    fireEvent.click(row);
    expect(arrowOf(divergedRow())).toBe("collapse");
  });

  it("the versions just shown scroll clear of the status bar, and coming back does not move the list (LZO-05)", async () => {
    triageQueue.mockResolvedValue(withDivergence((d) => ({ ...d, versions: [...d.versions, [thirdCopy(d.versions[1]?.[0] as CopyRef)]], pair: null })));
    useQueue.setState({ filter: INFRA });
    // 960x600: the list ends at the status bar, 560 px; the row is at 300 and its versions end at 590.
    const at = (el: Element) => (el.hasAttribute("data-queue-scroller") ? [40, 560] : el.getAttribute("role") === "group" && el.id ? [350, 590] : [300, 590]);
    const rect = vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const [top, bottom] = at(this) as [number, number];
      return { top, bottom, left: 0, right: 0, width: 0, height: bottom - top, x: 0, y: top, toJSON: () => null };
    });
    try {
      const first = render(<QueueView />);
      await screen.findByRole("heading", { name: /Métricas da fila/ });
      const scroller = () => document.querySelector("[data-queue-scroller]") as HTMLElement;
      const before = scroller().scrollTop;
      fireEvent.click(divergedRow());
      // 30 px past the edge, and 16 px of room (at least 8 asked).
      expect(scroller().scrollTop - before).toBe(46);
      first.unmount();
      useQueue.setState({ scrollTop: 0 });
      render(<QueueView />);
      await screen.findByRole("group", { name: "Versões para comparar" });
      expect(scroller().scrollTop).toBe(0);
      // At the end of the list the section leaves its own room, 96 px.
      expect(scroller().querySelector("section")?.className.split(" ")).toContain("pb-24");
    } finally {
      rect.mockRestore();
    }
  });

  it("lists what waits for something else apart, opening its task where it is now (R4)", async () => {
    render(<QueueView />);
    const toggle = await screen.findByRole("button", { name: "Esperando outra coisa (1)" });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(toggle);
    const [item] = queue().waiting as [WaitingView];
    expect(item.line).toBe(29);
    // An edit moved the task two lines down after the queue was shown: the command finds it by
    // its id in the same copy and the new line opens, never the one of the listing.
    triageResolve.mockResolvedValue({ resolution: { kind: "moved", from: { kind: "task", id: "T3", line: 29, requirements: [] }, to: { kind: "task", id: "T3", line: 31, requirements: [] } }, specId: 77, instanceId: 78 });
    fireEvent.click(screen.getByRole("button", { name: /tarefa T3 espera outra coisa/ }));
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBe(77));
    expect(triageResolve).toHaveBeenCalledWith({ project: "acme_portal", spec: item.copy.identity.spec, copy: item.copy.identity.copy, key: item.key });
    expect(useSpecView.getState()).toMatchObject({ requestedTab: "tasks.md", flashLine: 31 });
  });

  it("a waiting task that stopped waiting or is now in two places warns, refreshes, opens nothing and keeps the focus in the queue (R4)", async () => {
    useQueue.setState({ waitingOpen: true });
    render(<QueueView />);
    const waitingRow = () => screen.getAllByRole("button", { name: /tarefa T3 espera outra coisa/ });
    await waitFor(() => expect(waitingRow()).toHaveLength(1));
    const [item] = queue().waiting as [WaitingView];

    // The id is now in two waiting tasks, neither on its line: nothing opens, and the focus goes
    // to one of the two the refreshed queue lists.
    const twice = { ...queue(), waiting: [{ ...item, key: "k31", line: 31 }, { ...item, key: "k40", line: 40 }] };
    triageQueue.mockResolvedValue(twice);
    triageResolve.mockResolvedValue({ resolution: { kind: "ambiguous", candidates: [] }, specId: null, instanceId: null });
    let calls = triageQueue.mock.calls.length;
    const row = waitingRow()[0] as HTMLElement;
    row.focus();
    fireEvent.click(row);
    expect(await screen.findByText(/aparece em mais de um lugar/)).toBeTruthy();
    expect(triageResolve).toHaveBeenLastCalledWith(expect.objectContaining({ key: item.key }));
    expect(triageQueue.mock.calls.length).toBeGreaterThan(calls);
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    expect(useSpecView.getState().requestedTab).toBeNull();
    await waitFor(() => expect(waitingRow()).toHaveLength(2));
    await waitFor(() => expect(waitingRow()).toContain(document.activeElement));

    // It no longer waits: the same notice as a reason gone, the section goes away and the focus
    // goes to the nearest row left.
    triageQueue.mockResolvedValue({ ...queue(), waiting: [] });
    triageResolve.mockResolvedValue({ resolution: { kind: "gone" }, specId: null, instanceId: null });
    calls = triageQueue.mock.calls.length;
    fireEvent.click(waitingRow()[1] as HTMLElement);
    expect(await screen.findByText(/Esse motivo não está mais lá/)).toBeTruthy();
    expect(triageResolve).toHaveBeenLastCalledWith(expect.objectContaining({ key: "k40" }));
    expect(triageQueue.mock.calls.length).toBeGreaterThan(calls);
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    await waitFor(() => expect(screen.queryByRole("button", { name: /Esperando outra coisa/ })).toBeNull());
    await waitFor(() => expect(rows()).toContain(document.activeElement));
  });

  it("a refresh by the watcher while a waiting task is being opened still warns and opens nothing (119d)", async () => {
    useQueue.setState({ waitingOpen: true });
    render(<QueueView />);
    const waitingRow = () => screen.queryByRole("button", { name: /tarefa T3 espera outra coisa/ });
    await waitFor(() => expect(waitingRow()).not.toBeNull());
    let answer: (r: ReasonResolution) => void = () => undefined;
    triageResolve.mockReturnValue(new Promise<ReasonResolution>((resolve) => (answer = resolve)));
    const row = waitingRow() as HTMLElement;
    row.focus();
    fireEvent.click(row);
    // The edit that ended the wait reaches the watcher first: the queue loses the row (and the
    // section) while the command is still reading the copy.
    triageQueue.mockResolvedValue({ ...queue(), waiting: [] });
    await act(() => useQueue.getState().load());
    expect(waitingRow()).toBeNull();
    await act(async () => answer({ resolution: { kind: "gone" }, specId: null, instanceId: null }));
    expect(await screen.findByText(/Esse motivo não está mais lá/)).toBeTruthy();
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    expect(useSpecView.getState().requestedTab).toBeNull();
    await waitFor(() => expect(rows()).toContain(document.activeElement));
    // The notice stays on screen however far down the list was scrolled.
    const notice = screen.getByText(/Esse motivo não está mais lá/);
    expect(notice.closest("[data-queue-top]")?.className).toContain("sticky");
  });

  it("a refresh by the watcher that takes away the focused row moves the focus to the nearest row left (119d)", async () => {
    useQueue.setState({ waitingOpen: true });
    render(<QueueView />);
    const waitingRow = () => screen.queryByRole("button", { name: /tarefa T3 espera outra coisa/ });
    await waitFor(() => expect(waitingRow()).not.toBeNull());
    (waitingRow() as HTMLElement).focus();
    // The task stopped waiting before any key: no action, so no notice, but the focus stays in
    // the queue, where Return still does something, instead of falling to the page.
    triageQueue.mockResolvedValue({ ...queue(), waiting: [] });
    await act(() => useQueue.getState().load());
    expect(waitingRow()).toBeNull();
    expect(rows()).toContain(document.activeElement);
    expect(screen.queryByText(/Esse motivo não está mais lá/)).toBeNull();
  });

  /** Opens the waiting task T3 from the queue, then leaves the queue as opening a spec does. */
  async function openWaitingAndLeave(): Promise<{ item: WaitingView; uninstall: () => void }> {
    const uninstall = installNavigationKeys(window);
    useQueue.setState({ waitingOpen: true });
    const { unmount } = render(<QueueView />);
    const row = await screen.findByRole("button", { name: /tarefa T3 espera outra coisa/ });
    const [item] = queue().waiting as [WaitingView];
    triageResolve.mockResolvedValue({ resolution: { kind: "found", origin: { kind: "task", id: "T3", line: item.line, requirements: [] } }, specId: 77, instanceId: 78 });
    row.focus();
    fireEvent.click(row);
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBe(77));
    await useSpecView.getState().open(77);
    unmount();
    return { item, uninstall };
  }

  async function comeBack(): Promise<void> {
    fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBeNull());
    render(<QueueView />);
    await screen.findByRole("heading", { name: /Repetir cobrança/ });
  }

  it("Alt+← back to a waiting task whose line moved while its spec was open puts the focus back on it, and opening it opens it (119d)", async () => {
    const { item, uninstall } = await openWaitingAndLeave();
    // A note added above the task while its spec was open: the watcher refreshes the queue, and
    // the task is now a line down.
    triageQueue.mockResolvedValue({ ...queue(), waiting: [{ ...item, line: item.line + 1 }] });
    await act(() => useQueue.getState().load());

    await comeBack();
    const row = screen.getByRole("button", { name: /tarefa T3 espera outra coisa/ });
    await waitFor(() => expect(document.activeElement).toBe(row));
    // The cause is gone by the time of the key: the notice, not silence.
    triageResolve.mockClear();
    triageResolve.mockResolvedValue({ resolution: { kind: "gone" }, specId: null, instanceId: null });
    fireEvent.click(document.activeElement as HTMLElement);
    expect(await screen.findByText(/Esse motivo não está mais lá/)).toBeTruthy();
    expect(triageResolve).toHaveBeenCalledWith(expect.objectContaining({ key: item.key }));
    uninstall();
  });

  it("a waiting task that moves a line while it has the focus keeps it (119d)", async () => {
    useQueue.setState({ waitingOpen: true });
    render(<QueueView />);
    const waitingRow = () => screen.getByRole("button", { name: /tarefa T3 espera outra coisa/ });
    await waitFor(() => expect(waitingRow()).toBeTruthy());
    const [item] = queue().waiting as [WaitingView];
    waitingRow().focus();
    triageQueue.mockResolvedValue({ ...queue(), waiting: [{ ...item, line: item.line + 1 }] });
    await act(() => useQueue.getState().load());
    expect(document.activeElement).toBe(waitingRow());
  });

  it("Alt+← back to a queue that lost the row that was opened puts the focus on the nearest row left (119d)", async () => {
    const { uninstall } = await openWaitingAndLeave();
    triageQueue.mockResolvedValue({ ...queue(), waiting: [] });
    await act(() => useQueue.getState().load());

    await comeBack();
    expect(screen.queryByRole("button", { name: /tarefa T3 espera outra coisa/ })).toBeNull();
    await waitFor(() => expect(rows()).toContain(document.activeElement));
    expect(useQueue.getState().focused).not.toMatch(/^waiting/);
    uninstall();
  });
});
