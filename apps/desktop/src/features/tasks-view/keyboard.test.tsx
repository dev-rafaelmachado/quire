// @vitest-environment jsdom
// Keyboard of the task list (B4c): KTS-01 (↑/↓, Home/End, Enter, `n`) and KTS-02 (Space is
// exactly the checkbox click, and writes nothing when it may not). The backend is a fake
// tasks.md in memory with the core's rules (fingerprint, the task still on its line), and the
// file is compared by its SHA-256 before and after (TEC-07b).
import { createHash } from "node:crypto";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { TasksView } from "../../lib/ipc";

const BASE = ["# Tasks", "", "## Fase 1: Base", "", "- [x] T1 Tarefa T1", "- [ ] T2 Tarefa T2", "- [ ] T3 Tarefa T3", ""].join("\n");
let file = BASE;
let checkbox = true;

const sha = (text: string) => createHash("sha256").update(text).digest("hex");
const fingerprint = (text: string) => `${text.length}-${sha(text).slice(0, 8)}`;

/** The view the core would give of `file`. */
function parse(): TasksView {
  const tasks = file
    .split("\n")
    .map((l, i) => ({ l, line: i + 1, m: /^- \[( |x)\] (T\d+) (.*)$/.exec(l) }))
    .filter((x) => x.m)
    .map(({ line, m }) => ({ id: m?.[2] ?? "", title: m?.[3] ?? "", done: m?.[1] === "x", commits: [], note: null, notes: [], category: null, requirements: [], line }));
  const done = tasks.filter((x) => x.done).length;
  return {
    structured: true,
    done,
    total: tasks.length,
    fingerprint: fingerprint(file),
    checkbox,
    locked: null,
    details: [],
    next: tasks.find((x) => !x.done)?.id ?? null,
    phases: [{ number: 1, title: "Base", repo: null, diagram: [], tasks, line: 3, done, total: tasks.length, state: done === tasks.length ? "complete" : "inProgress" }],
  } as unknown as TasksView;
}

/** `toggle_task` of the core: refuses when off, when the file is not the one the view showed
 *  or the task left its line; otherwise flips only that box. */
const toggleTask = vi.fn(async (_instance: number, id: string, line: number, done: boolean, base: string) => {
  if (!checkbox) throw { code: "checkbox_off", message: "off" };
  if (base !== fingerprint(file)) throw { code: "write_conflict", message: "changed" };
  const lines = file.split("\n");
  const want = `- [${done ? "x" : " "}] ${id} `;
  if (!lines[line - 1]?.startsWith(want)) throw { code: "toggle_moved", message: "moved" };
  lines[line - 1] = `- [${done ? " " : "x"}]${lines[line - 1]?.slice(5)}`;
  file = lines.join("\n");
  return parse();
});
const getTasks = vi.fn(async () => parse());

vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => e,
  commands: {
    toggleTask: (...a: Parameters<typeof toggleTask>) => toggleTask(...a),
    getTasks: () => getTasks(),
    getGates: async () => ({ runs: [] }),
    updateNavigation: async () => undefined,
    getNavigation: async () => null,
  },
}));

const { TasksPanel } = await import("./TasksPanel");
const { useTasks } = await import("./store");
const { useEditor } = await import("../editor/store");
const { useColumns } = await import("../../app/columns");
const { tipOf } = await import("../../ui/tooltip.testing");
const { Shell } = await import("../../app/Shell");

beforeEach(() => {
  file = BASE;
  checkbox = true;
  toggleTask.mockClear();
  getTasks.mockClear();
  useEditor.setState({ dirty: false, buffer: null });
  useColumns.setState({ open: null, collapsed: { side: false, right: false } });
  useTasks.setState({ instanceId: 7, view: parse(), selected: "T2", expanded: new Set(["f1"]), filter: "all", toggling: null, changedNotice: false, toggleError: null, reveal: null });
  window.innerWidth = 1440;
});
afterEach(() => {
  cleanup();
  document.body.innerHTML = "";
});

function Panel() {
  const view = useTasks((s) => s.view);
  return view ? <TasksPanel view={view} /> : null;
}

const row = (id: string) => document.querySelector<HTMLButtonElement>(`[data-task-id="${id}"]`) as HTMLButtonElement;
const live = () => document.querySelector("[data-tasks-live]")?.textContent ?? "";
const key = (el: Element, k: string, init: KeyboardEventInit = {}) => fireEvent.keyDown(el, { key: k, ...init });

describe("task list keys (KTS-01)", () => {
  it("one tab stop on the selected task; ↑/↓, Home and End move the focus, without wrapping", () => {
    render(<Panel />);
    expect(["T1", "T2", "T3"].map((id) => row(id).tabIndex)).toEqual([-1, 0, -1]);
    // The checkboxes leave the tab order: the row is the one stop, Space is its checkbox.
    for (const box of screen.getAllByRole("checkbox")) expect((box as HTMLInputElement).tabIndex).toBe(-1);
    row("T2").focus();
    key(row("T2"), "ArrowDown");
    expect(document.activeElement).toBe(row("T3"));
    key(row("T3"), "ArrowDown");
    expect(document.activeElement).toBe(row("T3"));
    key(row("T3"), "Home");
    expect(document.activeElement).toBe(row("T1"));
    key(row("T1"), "ArrowUp");
    expect(document.activeElement).toBe(row("T1"));
    key(row("T1"), "End");
    expect(document.activeElement).toBe(row("T3"));
    key(row("T3"), "ArrowUp");
    expect(document.activeElement).toBe(row("T2"));
    // The tab stop follows the focus; the selection does not move with the arrows.
    expect(row("T2").tabIndex).toBe(0);
    expect(useTasks.getState().selected).toBe("T2");
  });

  it("skips the tasks of a collapsed phase and the ones the filter hides", () => {
    useTasks.setState({ filter: "pending" });
    render(<Panel />);
    expect(row("T1")).toBeNull();
    row("T2").focus();
    key(row("T2"), "Home");
    expect(document.activeElement).toBe(row("T2"));
    key(row("T2"), "End");
    expect(document.activeElement).toBe(row("T3"));
  });

  it("Enter opens the detail: selects the task, and below L1 opens the right column", () => {
    window.innerWidth = 900;
    render(<Panel />);
    row("T3").focus();
    // Enter is the button's own: nothing prevents it, so the browser clicks the row.
    expect(key(row("T3"), "Enter")).toBe(true);
    fireEvent.click(row("T3"));
    expect(useTasks.getState().selected).toBe("T3");
    expect(useColumns.getState().open).toBe("right");
  });

  it("below L1 the detail panel opened by Enter gives the focus back to the task on Esc", async () => {
    window.innerWidth = 900;
    render(<Shell top={null} side={null} main={<Panel />} right={<button type="button">detalhe</button>} rightWidth={320} status={null} />);
    row("T3").focus();
    fireEvent.click(row("T3"));
    const panel = document.getElementById("shell-right") as HTMLElement;
    await waitFor(() => expect(panel.getAttribute("aria-modal")).toBe("true"));
    expect(panel.contains(document.activeElement)).toBe(true);
    fireEvent.keyDown(document.activeElement as Element, { key: "Escape" });
    await waitFor(() => expect(useColumns.getState().open).toBeNull());
    expect(document.activeElement).toBe(row("T3"));
  });

  it("Enter with the right column docked only selects (the detail is already there)", () => {
    render(<Panel />);
    fireEvent.click(row("T3"));
    expect(useTasks.getState().selected).toBe("T3");
    expect(useColumns.getState().open).toBeNull();
  });

  it("n goes to the next pending task (R1) and focuses it; with none it says so", async () => {
    useTasks.setState({ selected: "T1" });
    render(<Panel />);
    row("T1").focus();
    expect(key(row("T1"), "n")).toBe(false);
    await waitFor(() => expect(document.activeElement).toBe(row("T2")));
    expect(useTasks.getState().selected).toBe("T2");

    file = BASE.replace("- [ ] T2", "- [x] T2").replace("- [ ] T3", "- [x] T3");
    act(() => useTasks.setState({ view: parse() }));
    key(row("T2"), "N", { shiftKey: true });
    expect(live()).toBe("Não há task pendente.");
  });

  it("n with Ctrl, Alt or Meta is not the shortcut", () => {
    useTasks.setState({ selected: "T1" });
    render(<Panel />);
    row("T1").focus();
    for (const mod of [{ ctrlKey: true }, { altKey: true }, { metaKey: true }]) expect(key(row("T1"), "n", mod)).toBe(true);
    expect(useTasks.getState().selected).toBe("T1");
  });
});

describe("Space on a task (KTS-02)", () => {
  it("does exactly what the click on its checkbox does: same call, same file", async () => {
    render(<Panel />);
    fireEvent.click(screen.getByRole("checkbox", { name: "Marcar T2: Tarefa T2" }));
    await waitFor(() => expect(toggleTask).toHaveBeenCalledTimes(1));
    const byClick = { call: toggleTask.mock.calls[0], hash: sha(file) };
    cleanup();

    file = BASE;
    useTasks.setState({ view: parse(), selected: "T2" });
    render(<Panel />);
    const before = sha(file);
    row("T2").focus();
    expect(key(row("T2"), " ")).toBe(false);
    await waitFor(() => expect(toggleTask).toHaveBeenCalledTimes(2));
    expect(toggleTask.mock.calls[1]).toEqual(byClick.call);
    expect(sha(file)).toBe(byClick.hash);
    expect(sha(file)).not.toBe(before);
    expect(file).toBe(BASE.replace("- [ ] T2", "- [x] T2"));
    await waitFor(() => expect(live()).toBe("T2 marcada como feita."));
    // The focus stays on the task.
    expect(document.activeElement).toBe(row("T2"));
    // And back: Space unchecks it.
    key(row("T2"), " ");
    await waitFor(() => expect(file).toBe(BASE));
    await waitFor(() => expect(live()).toBe("T2 desmarcada."));
  });

  it("the checkbox's tooltip names the key, from the catalog", () => {
    render(<Panel />);
    const box = screen.getByRole("checkbox", { name: "Marcar T2: Tarefa T2" });
    expect(tipOf(box.parentElement as HTMLElement)).toBe("Marcar ou desmarcar (Espaço)");
    expect(row("T2").getAttribute("aria-keyshortcuts")).toBe("Space");
  });

  it("with the opt-in off the file does not change", async () => {
    checkbox = false;
    useTasks.setState({ view: parse() });
    render(<Panel />);
    const before = sha(file);
    row("T2").focus();
    key(row("T2"), " ");
    await waitFor(() => expect(live()).toBe("A edição de checkbox está desligada neste projeto."));
    expect(toggleTask).not.toHaveBeenCalled();
    expect(sha(file)).toBe(before);
    expect(row("T2").hasAttribute("aria-keyshortcuts")).toBe(false);
  });

  it("with tasks.md being edited (unsaved) the file does not change", async () => {
    useEditor.setState({ dirty: true, buffer: { instanceId: 7, name: "tasks.md", savedText: "", base: null, format: null, readOnly: false, locked: null } });
    render(<Panel />);
    const before = sha(file);
    row("T2").focus();
    key(row("T2"), " ");
    await waitFor(() => expect(live()).toMatch(/edição não salva no tasks\.md/));
    expect(toggleTask).not.toHaveBeenCalled();
    expect(sha(file)).toBe(before);
  });

  it("with a modal dialog open the file does not change", async () => {
    render(<Panel />);
    const modal = document.createElement("div");
    modal.setAttribute("role", "dialog");
    modal.setAttribute("aria-modal", "true");
    document.body.append(modal);
    const before = sha(file);
    key(row("T2"), " ");
    await Promise.resolve();
    expect(toggleTask).not.toHaveBeenCalled();
    expect(sha(file)).toBe(before);
    expect(live()).toBe("");
  });

  it("a file changed on disk under the view keeps the change: nothing written, the list reloads (CHK-03)", async () => {
    render(<Panel />);
    // Someone else edits tasks.md after the view was read.
    file = `${BASE}- [ ] T4 Tarefa T4\n`;
    const theirs = sha(file);
    row("T2").focus();
    key(row("T2"), " ");
    await waitFor(() => expect(useTasks.getState().changedNotice).toBe(true));
    expect(toggleTask).toHaveBeenCalledTimes(1);
    expect(sha(file)).toBe(theirs);
    expect(getTasks).toHaveBeenCalled();
    expect(screen.getByText("O tasks.md mudou no disco; a aba foi recarregada e nada foi gravado.")).toBeTruthy();
  });

  it("a row the filter hides once checked hands the focus to the next task", async () => {
    useTasks.setState({ filter: "pending" });
    render(<Panel />);
    row("T2").focus();
    key(row("T2"), " ");
    await waitFor(() => expect(row("T2")).toBeNull());
    expect(document.activeElement).toBe(row("T3"));
    expect(row("T3").tabIndex).toBe(0);
  });
});
