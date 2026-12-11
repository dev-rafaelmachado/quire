// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { TasksView } from "../../lib/ipc";
import { TaskDetailPanel } from "./TaskDetailPanel";
import { TasksPanel } from "./TasksPanel";
import { tipOf } from "../../ui/tooltip.testing";
import { useTasks } from "./store";
import { defaultExpanded, nextTaskId } from "./model";
import type { NoteCategory } from "../../lib/ipc";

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
  useTasks.setState({ view, gates: [], selected: nextTaskId(view.phases), expanded: defaultExpanded(view.phases), filter: "all" });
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
    const row = screen.getByRole("button", { name: /T2/ });
    expect(within(row).getByText("Tarefa T2")).toBeTruthy();
    expect(within(row).getByText("79ae831")).toBeTruthy();
    expect(within(row).getByText("36609d2")).toBeTruthy();
    expect(within(row).getByText("gate passou, aguardando revisão visual")).toBeTruthy();
    expect(within(row).getByText("Nota (espera pessoa):")).toBeTruthy();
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
    const row = screen.getByRole("button", { name: /T4/ });
    expect(row.textContent).toContain("Pagar após a compra em STATE.md");
    expect(row.textContent).not.toContain("**");
    expect(tipOf(row.querySelector(".truncate") as HTMLElement)).toBe("Pagar após a compra em STATE.md");
    const detail = screen.getByRole("region", { name: "Detalhe da tarefa" });
    expect(within(detail).getByText("após a compra").tagName).toBe("STRONG");
    expect(within(detail).getByText("STATE.md").tagName).toBe("CODE");
  });

  it("long requirement sentences count only in +N; short ids stay chips (RL-01)", () => {
    const long = "Pagamento confirmado antes do envio da nota";
    const v: TasksView = { ...view, phases: [{ ...view.phases[1]!, tasks: [task("T4", false, null, ["TOK-03", long])] }] };
    render(<TasksPanel view={v} />);
    const row = screen.getByRole("button", { name: /T4/ });
    expect(within(row).queryByText(long)).toBeNull();
    expect(within(row).getByText(`Requisitos: TOK-03, ${long}`)).toBeTruthy();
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

  it("when every task is done, the right column says so with the last gate (RL-13)", () => {
    const done: TasksView = { ...view, done: 2, total: 2, phases: [view.phases[0]!] };
    useTasks.setState({
      view: done,
      selected: nextTaskId(done.phases),
      gates: [{ ts: "2026-11-20T10:00:00Z", repo: null, level: "full", cmd: null, cwd: null, head: "79ae8310ff", exit: 0, status: "pass", duration_s: null, tail: [], outcome: "passed" }],
    });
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
