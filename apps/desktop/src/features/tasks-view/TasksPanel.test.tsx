// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { TasksView } from "../../lib/ipc";
import { TaskDetailPanel } from "./TaskDetailPanel";
import { TasksPanel } from "./TasksPanel";
import { tipOf } from "../../ui/tooltip.testing";
import { useTasks } from "./store";
import { defaultExpanded } from "./model";
import type { GateRun, NoteCategory, SpecStatus } from "../../lib/ipc";
import { useSpecStatus } from "../spec-status/store";
import { scrollWithin } from "../spec-view/scrollWithin";
import { en } from "../../lib/i18n/en";

vi.mock("../spec-view/scrollWithin", async (actual) => ({ ...(await actual<typeof import("../spec-view/scrollWithin")>()), scrollWithin: vi.fn() }));

/** The row button of a task (the toolbar's "Ir para a próxima (T4)" names a task too). */
function row(id: string): HTMLElement {
  const el = document.querySelector<HTMLElement>(`[data-task-id="${id}"]`);
  if (!el) throw new Error(`no row for ${id}`);
  return el;
}

const gateRun = (over: Partial<GateRun>): GateRun => ({ ts: "2026-11-20T10:00:00Z", repo: null, level: "fase", cmd: null, cwd: null, head: null, exit: 0, status: "pass", duration_s: null, tail: [], outcome: "passed", ...over });

const task = (id: string, done: boolean, hash: string | null = null, requirements: string[] = [], note: string | null = null, category: NoteCategory | null = note ? "review" : null) => ({
  id,
  title: `Tarefa ${id}`,
  done,
  commits: hash === null ? [] : hash.split(","),
  note,
  notes: note ? [note] : [],
  category,
  requirements,
  line: 1,
});

const view: TasksView = {
  structured: true,
  done: 3,
  total: 5,
  next: "T4",
  fingerprint: "1-00000000000000000000000000000000",
  checkbox: false,
  locked: null,
  phases: [
    { number: 1, title: "Fundações", repo: null, diagram: [["T1", "T2"]], tasks: [task("T1", true, "a1b2c3d"), task("T2", true, "79ae831,36609d2", [], "gate passou, aguardando revisão visual")], line: 1, done: 2, total: 2, state: "complete" },
    { number: 2, title: "Emissão", repo: null, diagram: [["T3", "T4"], ["T3", "T5"]], tasks: [task("T3", true, "e5f6a7b", ["TOK-01"]), task("T4", false, null, ["TOK-03"]), task("T5", false)], line: 5, done: 1, total: 3, state: "inProgress" },
  ],
  details: [
    {
      id: "T4",
      title: "Revogação",
      line: 20,
      fields: [
        { name: "Onde", text: "`src/tokens/api.ts`", items: [] },
        { name: "Depende de", text: "T3", items: [] },
        { name: "Requirement", text: "TOK-03", items: [] },
        { name: "Pronto quando", text: "", items: ["Falha em até 5 s", "Cache invalidado"] },
        { name: "Testes", text: "integration", items: [] },
        { name: "Gate", text: "fase", items: [] },
      ],
    },
  ],
};

beforeEach(() => {
  useTasks.setState({ instanceId: 7, view, gates: [], gatesError: null, loading: false, error: null, reveal: null, selected: view.next, expanded: defaultExpanded(view.phases), filter: "all" });
  useSpecStatus.setState({ instanceId: null, status: null, error: null });
  vi.mocked(scrollWithin).mockClear();
});
afterEach(cleanup);

describe("tasks view", () => {
  it("lists phases with count, bar and state (TSK-01)", () => {
    render(<TasksPanel view={view} />);
    expect(screen.getByRole("button", { name: "Expandir Fase 1: Fundações" })).toBeTruthy();
    expect(screen.getByText("completa")).toBeTruthy();
    expect(screen.getByText("em andamento")).toBeTruthy();
    expect(screen.getByRole("progressbar", { name: "Progresso: 1 de 3 tarefas" })).toBeTruthy();
  });

  it("shows the dependency chains and task rows with ids, hash and requirements (TSK-02, TSK-03)", () => {
    render(<TasksPanel view={view} />);
    const diagram = screen.getByRole("group", { name: "Dependências da fase" });
    expect(within(diagram).getAllByText("T3")).toHaveLength(2);
    expect(screen.getByText("e5f6a7b")).toBeTruthy();
    expect(screen.getAllByText("TOK-03").length).toBeGreaterThan(0);
    expect(screen.getByText("Requisitos: TOK-03")).toBeTruthy();
    expect(screen.getByRole("img", { name: "próxima" })).toBeTruthy();
  });

  it("shows commits as chips and the note as a badge, apart from the title", () => {
    render(<TasksPanel view={view} />);
    fireEvent.click(screen.getByRole("button", { name: "Expandir Fase 1: Fundações" }));
    const t2 = row("T2");
    expect(within(t2).getByText("Tarefa T2")).toBeTruthy();
    expect(within(t2).getByText("79ae831")).toBeTruthy();
    expect(within(t2).getByText("36609d2")).toBeTruthy();
    expect(within(t2).getByText("gate passou, aguardando revisão visual")).toBeTruthy();
    expect(within(t2).getByText("Nota (espera pessoa):")).toBeTruthy();
  });

  it("selects a task and shows its detail; everything is read-only (TSK-04, TSK-05)", () => {
    render(
      <>
        <TasksPanel view={view} />
        <TaskDetailPanel />
      </>,
    );
    const detail = screen.getByRole("region", { name: "Detalhe da tarefa" });
    expect(within(detail).getByText("src/tokens/api.ts")).toBeTruthy();
    expect(within(detail).getByText("integration")).toBeTruthy();
    const boxes = within(detail).getAllByRole("checkbox") as HTMLInputElement[];
    expect(boxes).toHaveLength(2);
    expect(boxes.every((b) => b.disabled)).toBe(true);
    expect(within(detail).getByText(/Quem marca é o agente/)).toBeTruthy();
    fireEvent.click(screen.getByText("Tarefa T5"));
    expect(useTasks.getState().selected).toBe("T5");
    expect(screen.getByText("Sem detalhamento para T5 no tasks.md.")).toBeTruthy();
  });

  it("renders Markdown marks in titles, never the raw asterisks or backticks (RL-04)", () => {
    const marked: TasksView = {
      ...view,
      phases: [{ ...view.phases[1]!, tasks: [{ ...task("T4", false), title: "Pagar **após a compra** em `STATE.md`" }] }],
      details: [],
    };
    useTasks.setState({ view: marked, selected: "T4" });
    render(
      <>
        <TasksPanel view={marked} />
        <TaskDetailPanel />
      </>,
    );
    const t4 = row("T4");
    expect(t4.textContent).toContain("Pagar após a compra em STATE.md");
    expect(t4.textContent).not.toContain("**");
    expect(tipOf(t4.querySelector("[data-title]") as HTMLElement)).toBe("Pagar após a compra em STATE.md");
    const detail = screen.getByRole("region", { name: "Detalhe da tarefa" });
    expect(within(detail).getByText("após a compra").tagName).toBe("STRONG");
    expect(within(detail).getByText("STATE.md").tagName).toBe("CODE");
  });

  it("long requirement sentences count only in +N; short ids stay chips (RL-01)", () => {
    const long = "Pagamento confirmado antes do envio da nota";
    const v: TasksView = { ...view, phases: [{ ...view.phases[1]!, tasks: [task("T4", false, null, ["TOK-03", long])] }] };
    render(<TasksPanel view={v} />);
    const t4 = row("T4");
    expect(within(t4).queryByText(long)).toBeNull();
    expect(within(t4).getByText(`Requisitos: TOK-03, ${long}`)).toBeTruthy();
  });

  it("keeps each chip with its arrow in the dependency chain (RL-11)", () => {
    render(<TasksPanel view={view} />);
    const diagram = screen.getByRole("group", { name: "Dependências da fase" });
    const t3 = within(diagram).getAllByText("T3")[0]!;
    const unit = t3.closest("span.flex") as HTMLElement;
    // The arrow is inside the chip's unit, after it; the last id has none.
    expect(unit.querySelector("svg")).not.toBeNull();
    const last = within(diagram).getAllByText("T4")[0]!.closest("span.flex") as HTMLElement;
    expect(last.querySelector("svg")).toBeNull();
  });

  it("when every task is done, the right column says so with the last gate by R2 (RL-13)", () => {
    const done: TasksView = { ...view, done: 2, total: 2, next: null, phases: [view.phases[0]!] };
    useTasks.setState({ view: done, selected: done.next });
    useSpecStatus.setState({ instanceId: 7, status: status({ kind: "read", runs: 3, last: { line: 3, outcome: "passed", ts: null, level: "full", head: "79ae8310ff", cmd: null, status: "pass" } }), error: null });
    render(<TaskDetailPanel />);
    expect(screen.getByText("Todas as tarefas concluídas")).toBeTruthy();
    expect(screen.getByText("Último gate registrado: full no commit 79ae831, aprovado.")).toBeTruthy();
  });

  it("filters pending tasks", () => {
    render(<TasksPanel view={view} />);
    fireEvent.click(screen.getByRole("radio", { name: "Pendentes" }));
    expect(screen.queryByText("Tarefa T3")).toBeNull();
    expect(screen.getByText("Tarefa T4")).toBeTruthy();
  });
});

/** A status of copy 7 whose tasks are all done, with the given last gate (R2 from the core). */
function status(gate: SpecStatus["gate"]): SpecStatus {
  return { tasks: { kind: "read", done: 2, total: 2, next: null }, gate };
}

const allDone: TasksView = {
  ...view,
  done: 3,
  total: 3,
  next: null,
  phases: [view.phases[0]!, { number: 2, title: "Emissão", repo: null, diagram: [], tasks: [task("T3", true)], line: 5, done: 1, total: 1, state: "complete" }],
};

function regionState(): string | null {
  return screen.getByRole("region", { name: "Resumo das tarefas" }).getAttribute("data-tasks-state");
}

describe("right column with no task selected (TSK-01)", () => {
  it("all done: the summary with the last gate by R2, the commits and the tasks without one", () => {
    useTasks.setState({ view: allDone, selected: null });
    const last = { line: 4, outcome: "failed" as const, ts: null, level: "final", head: "36609d2aa1", cmd: null, status: "fail" };
    useSpecStatus.setState({ instanceId: 7, status: status({ kind: "read", runs: 4, last }), error: null });
    render(<TaskDetailPanel />);
    expect(regionState()).toBe("done");
    expect(screen.getByText("Todas as tarefas concluídas")).toBeTruthy();
    const gate = screen.getByText("Último gate registrado: final no commit 36609d2, falho.");
    // The word, the shape and `--err` only for the failure (UX-04).
    expect(gate.className).toContain("text-err");
    expect(gate.parentElement?.querySelector("svg.lucide-x")).toBeTruthy();
    expect(screen.getByText("3 commits")).toBeTruthy();
    for (const hash of ["a1b2c3d", "79ae831", "36609d2"]) expect(screen.getByRole("button", { name: new RegExp(hash) })).toBeTruthy();
    expect(screen.getByText("1 tarefa sem commit: não verificável")).toBeTruthy();
    // Never the phases overview or the empty state at the same time.
    expect(screen.queryByText("Fases")).toBeNull();
    expect(screen.queryByText("Nenhuma tarefa encontrada no tasks.md.")).toBeNull();
  });

  it("all done: says when no gate was recorded, the gates are unreadable or still on their way", () => {
    useTasks.setState({ view: allDone, selected: null });
    render(<TaskDetailPanel />);
    expect(screen.getByText("Lendo o último gate…")).toBeTruthy();
    act(() => useSpecStatus.setState({ instanceId: 7, status: status({ kind: "missing" }), error: null }));
    expect(screen.getByText("Nenhum gate registrado.")).toBeTruthy();
    act(() => useSpecStatus.setState({ instanceId: 7, status: status({ kind: "unreadable", reason: "permissão negada" }), error: null }));
    expect(screen.getByText("Gates ilegíveis: permissão negada").className).toContain("text-warn");
    act(() => useSpecStatus.setState({ instanceId: 7, status: status({ kind: "unreadable", reason: "special_file" }), error: null }));
    expect(screen.getByText("Gates ilegíveis: arquivo especial, não lido")).toBeTruthy();
    // The status of another copy is not this one's.
    act(() => useSpecStatus.setState({ instanceId: 8, status: status({ kind: "missing" }), error: null }));
    expect(screen.getByText("Lendo o último gate…")).toBeTruthy();
  });

  it("tasks pending: the phases with their counts and the way to the next one", () => {
    useTasks.setState({ selected: null });
    render(<TaskDetailPanel />);
    expect(regionState()).toBe("phases");
    const region = screen.getByRole("region", { name: "Resumo das tarefas" });
    expect(within(region).getByText("Fase 1: Fundações")).toBeTruthy();
    expect(within(region).getByText("2/2")).toBeTruthy();
    expect(within(region).getByText("1/3")).toBeTruthy();
    expect(within(region).getByRole("progressbar", { name: "Progresso: 1 de 3 tarefas" })).toBeTruthy();
    expect(within(region).getByRole("button", { name: "Ir para a próxima (T4)" })).toBeTruthy();
    expect(screen.queryByText("Todas as tarefas concluídas")).toBeNull();
  });

  it("no tasks: the empty state, in the list and in the column, and nothing else", () => {
    const empty: TasksView = { ...view, phases: [], details: [], done: 0, total: 0, next: null };
    useTasks.setState({ view: empty, selected: null });
    render(<TaskDetailPanel />);
    expect(regionState()).toBe("empty");
    expect(screen.getByText("Nenhuma tarefa encontrada no tasks.md.")).toBeTruthy();
    expect(screen.queryByText("Todas as tarefas concluídas")).toBeNull();
    expect(screen.queryByText("Fases")).toBeNull();
    cleanup();
    render(<TasksPanel view={empty} />);
    expect(screen.getByText("Nenhuma tarefa encontrada no tasks.md.")).toBeTruthy();
    expect(screen.getByText(/Uma tarefa é uma linha como/)).toBeTruthy();
  });

  it("closing the detail shows the summary; selecting a task brings the detail back", () => {
    render(
      <>
        <TasksPanel view={view} />
        <TaskDetailPanel />
      </>,
    );
    expect(screen.getByRole("region", { name: "Detalhe da tarefa" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Fechar detalhe" }));
    expect(useTasks.getState().selected).toBeNull();
    expect(regionState()).toBe("phases");
    expect(screen.queryByRole("region", { name: "Detalhe da tarefa" })).toBeNull();
    fireEvent.click(row("T5"));
    expect(screen.getByRole("region", { name: "Detalhe da tarefa" })).toBeTruthy();
    expect(screen.queryByRole("region", { name: "Resumo das tarefas" })).toBeNull();
  });

  it("while the tasks are on their way, a skeleton rather than an empty column (TSK-06)", () => {
    useTasks.setState({ view: null, loading: true });
    render(<TaskDetailPanel />);
    expect(screen.getByRole("region", { name: "Detalhe da tarefa" }).getAttribute("aria-busy")).toBe("true");
    expect(screen.getByText("Carregando tarefas…")).toBeTruthy();
  });
});

describe("gate of a task row (TSK-02)", () => {
  it("is a shape with an accessible name and a tooltip, the word in both, never colour alone", () => {
    // T3 ran a failed gate; T4 has a gate level and never ran.
    useTasks.setState({ gates: [gateRun({ head: "e5f6a7b9c1", status: "fail", exit: 1, outcome: "failed" })] });
    render(<TasksPanel view={view} />);
    const failed = within(row("T3")).getByRole("img", { name: "Gate fase: falho" });
    expect(failed.getAttribute("data-gate")).toBe("failed");
    expect(tipOf(failed)).toBe("Gate fase: falho");
    expect(failed.querySelector("svg.lucide-x")).toBeTruthy();
    const notRun = within(row("T4")).getByRole("img", { name: "Gate fase: ainda não rodou" });
    expect(tipOf(notRun)).toBe("Gate fase: ainda não rodou");
    expect(notRun.querySelector("svg.lucide-circle-dashed")).toBeTruthy();
    // A task with no gate and no run has no mark.
    expect(within(row("T5")).queryByRole("img", { name: /^Gate/ })).toBeNull();
  });

  it("follows the width of the card, not the window: icon only under 520 px, the level beside it with room", () => {
    useTasks.setState({ gates: [gateRun({ head: "e5f6a7b9c1", outcome: "passed" })] });
    render(<TasksPanel view={view} />);
    const cell = within(row("T3")).getByRole("img", { name: "Gate fase: aprovado" });
    const [icon, wide] = [...cell.children] as HTMLElement[];
    expect(icon?.className).toContain("@[520px]:hidden");
    expect(wide?.className).toMatch(/(^| )hidden( |$)/);
    expect(wide?.className).toContain("@[520px]:inline-flex");
    expect(wide?.textContent).toBe("fase");
    // The container is the card (`@container`), so the app zoom (T31) moves it as it should.
    expect(row("T3").closest(".\\@container")).toBeTruthy();
  });

  it("the detail says the outcome in words, including a gate that has not run", () => {
    const v: TasksView = { ...view, phases: [view.phases[0]!, { ...view.phases[1]!, tasks: [task("T3", true), task("T4", false, "c0ffee1")] }] };
    useTasks.setState({ view: v, selected: "T4", gates: [gateRun({ head: "c0ffee1234", status: "fail", exit: 1, outcome: "failed" })] });
    render(<TaskDetailPanel />);
    const text = screen.getByText("Último gate fase no commit c0ffee1: falho");
    expect(text.className).toContain("text-err");
    cleanup();
    useTasks.setState({ gates: [] });
    render(<TaskDetailPanel />);
    expect(screen.getByText("ainda não rodou")).toBeTruthy();
  });

  it("unreadable gates leave the tasks on screen, with the reason and a retry, in --warn (TSK-06)", () => {
    useTasks.setState({ gatesError: { code: "io", message: "permission denied" } });
    render(<TasksPanel view={view} />);
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toContain("Gates ilegíveis: erro ao ler o arquivo");
    expect(alert.textContent).toContain("As tarefas continuam aqui");
    expect(alert.className).toContain("text-warn");
    expect(alert.className).not.toContain("text-err");
    expect(within(alert).getByRole("button", { name: "Tentar de novo" })).toBeTruthy();
    expect(row("T4")).toBeTruthy();
  });

  it("ends the reason with a full stop before the hint, in both languages (T23)", () => {
    useTasks.setState({ gatesError: { code: "io", message: "permission denied" } });
    render(<TasksPanel view={view} />);
    expect(screen.getByRole("alert").textContent).toContain("Gates ilegíveis: erro ao ler o arquivo. As tarefas continuam aqui, sem o resultado do gate.");
    expect(en.tasks.gatesUnreadable).toBe("Gates unreadable: {reason}.");
    expect(`${en.tasks.gatesUnreadable.replace("{reason}", en.errors.io)} ${en.tasks.gatesUnreadableHint}`).toMatch(/\. The tasks are still here/);
  });
});

describe("title first next to a note (RL-01)", () => {
  it("puts the note under the title in a narrow card, never beside it squeezing the title", () => {
    const v: TasksView = { ...view, phases: [{ ...view.phases[1]!, tasks: [task("T4", false, null, [], "aguardando a revisão visual do relatório completo")] }] };
    render(<TasksPanel view={v} />);
    const stack = row("T4").querySelector("[data-title-stack]") as HTMLElement;
    const [title, note] = [...stack.children] as HTMLElement[];
    expect(title?.hasAttribute("data-title")).toBe(true);
    expect(title?.textContent).toBe("Tarefa T4");
    expect(note?.hasAttribute("data-note")).toBe(true);
    // Stacked by default; side by side only from a 720 px card, with the note capped.
    expect(stack.className).toMatch(/(^| )flex-col( |$)/);
    expect(stack.className).toContain("@[720px]:flex-row");
    expect(note?.className).toContain("@[720px]:max-w-[40%]");
    expect(title?.className).toContain("w-full");
    // The note is no longer a sibling that the row's flex shrinks against the title.
    expect(note?.parentElement).toBe(stack);
  });
});

describe("wide windows (RL-12)", () => {
  it("keeps the cards at the guide's reading width, centered like the other tabs", () => {
    render(<TasksPanel view={view} />);
    const column = document.querySelector("[data-tasks-list] > [data-tasks-column]") as HTMLElement;
    // 736 px of cards (the width of rendered Markdown) plus the 24 px margins, centered.
    expect(column.className).toContain("max-w-[784px]");
    expect(column.className).toContain("px-6");
    expect(column.className).toContain("mx-auto");
    expect(column.className).toContain("w-full");
    expect(column.className).not.toContain("max-w-[860px]");
  });
});

describe("Ir para a próxima (TSK-04)", () => {
  it("selects R1, opens its phase and scrolls the list to it, with scrollWithin", () => {
    useTasks.setState({ selected: "T1", expanded: new Set(["f1"]) });
    const intoView = vi.fn();
    Element.prototype.scrollIntoView = intoView;
    render(
      <>
        <TasksPanel view={view} />
        <TaskDetailPanel />
      </>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Ir para a próxima (T4)" }));
    expect(useTasks.getState().selected).toBe("T4");
    expect(useTasks.getState().expanded.has("f2")).toBe(true);
    const list = document.querySelector("[data-tasks-list]");
    expect(scrollWithin).toHaveBeenCalledWith(list, row("T4"), "center");
    expect(document.activeElement).toBe(row("T4"));
    expect(intoView).not.toHaveBeenCalled();
    expect(useTasks.getState().reveal).toBeNull();
  });

  it("shows a done task hidden by the Pendentes filter (the status strip reveals any task)", () => {
    useTasks.setState({ filter: "pending" });
    render(<TasksPanel view={view} />);
    act(() => useTasks.getState().revealTask("T2"));
    expect(useTasks.getState().filter).toBe("all");
    expect(useTasks.getState().expanded.has("f1")).toBe(true);
    expect(scrollWithin).toHaveBeenCalledWith(document.querySelector("[data-tasks-list]"), row("T2"), "center");
  });

  it("with no next task, stays focusable, aria-disabled, and says why", () => {
    useTasks.setState({ view: allDone, selected: null });
    render(<TasksPanel view={allDone} />);
    const button = screen.getByRole("button", { name: "Ir para a próxima" });
    expect(button.getAttribute("aria-disabled")).toBe("true");
    expect((button as HTMLButtonElement).disabled).toBe(false);
    button.focus();
    expect(document.activeElement).toBe(button);
    const why = document.getElementById(button.getAttribute("aria-describedby") ?? "");
    expect(why?.textContent).toBe("Todas as tarefas estão concluídas: não há próxima.");
    expect(tipOf(button)).toBe("Todas as tarefas estão concluídas: não há próxima.");
    fireEvent.click(button);
    expect(useTasks.getState().selected).toBeNull();
    expect(scrollWithin).not.toHaveBeenCalled();
  });
});

describe("phases (TSK-05)", () => {
  it("a complete phase starts collapsed; the phase in progress starts open", () => {
    render(<TasksPanel view={view} />);
    expect(screen.getByRole("button", { name: "Expandir Fase 1: Fundações" }).getAttribute("aria-expanded")).toBe("false");
    expect(screen.getByRole("button", { name: "Recolher Fase 2: Emissão" }).getAttribute("aria-expanded")).toBe("true");
    expect(document.querySelector('[data-task-id="T1"]')).toBeNull();
    expect(row("T4")).toBeTruthy();
  });

  it("every phase complete: all start collapsed", () => {
    useTasks.setState({ view: allDone, expanded: defaultExpanded(allDone.phases) });
    render(<TasksPanel view={allDone} />);
    expect(screen.getByRole("button", { name: "Expandir Fase 1: Fundações" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Expandir Fase 2: Emissão" })).toBeTruthy();
    expect(document.querySelectorAll("[data-task-id]")).toHaveLength(0);
  });
});
