// Loading, failure and reveal of the tasks store (TSK-04, TSK-06): an answer that comes back after
// a newer one never replaces it (UX-09), and unreadable gates leave the tasks readable.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { TasksView } from "../../lib/ipc";

const getTasks = vi.fn();
const getGates = vi.fn();
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => e,
  commands: {
    getTasks: (...a: unknown[]) => getTasks(...a),
    getGates: (...a: unknown[]) => getGates(...a),
  },
}));

const { useTasks } = await import("./store");

const task = (id: string, done: boolean) => ({ id, title: id, done, commits: [], note: null, notes: [], category: null, requirements: [], line: 1 });
function view(next: string | null, title = "Base"): TasksView {
  const tasks = [task("T1", true), task("T2", next === null)];
  return {
    structured: true,
    done: next === null ? 2 : 1,
    total: 2,
    next,
    fingerprint: "1-a",
    checkbox: false,
    locked: null,
    details: [],
    phases: [
      { number: 1, title, repo: null, diagram: [], tasks: [tasks[0]!], line: 1, done: 1, total: 1, state: "complete" },
      { number: 2, title: "Dois", repo: null, diagram: [], tasks: [tasks[1]!], line: 2, done: next === null ? 1 : 0, total: 1, state: next === null ? "complete" : "pending" },
    ],
  } as TasksView;
}

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

beforeEach(() => {
  getTasks.mockReset();
  getGates.mockReset();
  getGates.mockResolvedValue({ runs: [] });
  useTasks.setState({ instanceId: null, view: null, gates: [], gatesError: null, loading: false, error: null, selected: null, reveal: null, filter: "all", expanded: new Set() });
});

describe("tasks store (TSK-06)", () => {
  it("is loading until the answer arrives, then selects R1", async () => {
    const answer = deferred<TasksView>();
    getTasks.mockReturnValue(answer.promise);
    const done = useTasks.getState().load(7);
    expect(useTasks.getState()).toMatchObject({ instanceId: 7, loading: true, view: null });
    answer.resolve(view("T2"));
    await done;
    expect(useTasks.getState()).toMatchObject({ loading: false, selected: "T2", error: null });
  });

  it("a failure says why and stops loading; retry reads again", async () => {
    getTasks.mockRejectedValueOnce({ code: "io", message: "denied" });
    await useTasks.getState().load(7);
    expect(useTasks.getState()).toMatchObject({ loading: false, view: null, error: { code: "io" } });
    getTasks.mockResolvedValueOnce(view("T2"));
    await useTasks.getState().retry();
    expect(useTasks.getState()).toMatchObject({ error: null, selected: "T2" });
    expect(getTasks).toHaveBeenLastCalledWith(7);
  });

  it("an answer that comes back after a newer one is dropped, failures included", async () => {
    const slow = deferred<TasksView>();
    getTasks.mockReturnValueOnce(slow.promise).mockResolvedValueOnce(view("T2", "Nova"));
    const first = useTasks.getState().load(7);
    await useTasks.getState().load(8);
    slow.reject({ code: "io", message: "late" });
    await first;
    expect(useTasks.getState()).toMatchObject({ instanceId: 8, error: null });
    expect(useTasks.getState().view?.phases[0]?.title).toBe("Nova");
  });

  it("unreadable gates keep the tasks and say so", async () => {
    getTasks.mockResolvedValue(view("T2"));
    getGates.mockRejectedValue({ code: "io", message: "denied" });
    await useTasks.getState().load(7);
    expect(useTasks.getState()).toMatchObject({ error: null, gates: [], gatesError: { code: "io" } });
    expect(useTasks.getState().view).not.toBeNull();
    getGates.mockResolvedValue({ runs: [] });
    await useTasks.getState().reload();
    expect(useTasks.getState().gatesError).toBeNull();
  });
});

describe("reveal (TSK-04)", () => {
  it("a reveal asked before the tasks arrive keeps its task and opens its phase", async () => {
    const answer = deferred<TasksView>();
    getTasks.mockReturnValue(answer.promise);
    const done = useTasks.getState().load(7);
    useTasks.getState().revealTask("T1");
    answer.resolve(view("T2"));
    await done;
    expect(useTasks.getState().selected).toBe("T1");
    expect(useTasks.getState().expanded.has("f1")).toBe(true);
    expect(useTasks.getState().reveal?.id).toBe("T1");
  });

  it("once the list scrolled to it, the request is done and a later load selects R1 again", async () => {
    getTasks.mockResolvedValue(view("T2"));
    useTasks.getState().revealTask("T1");
    const seq = useTasks.getState().reveal?.seq ?? -1;
    useTasks.getState().revealed(seq);
    expect(useTasks.getState().reveal).toBeNull();
    await useTasks.getState().load(7);
    expect(useTasks.getState().selected).toBe("T2");
  });

  it("clearSelection leaves no task selected (the summary of TSK-01)", () => {
    useTasks.setState({ selected: "T2" });
    useTasks.getState().clearSelection();
    expect(useTasks.getState().selected).toBeNull();
  });
});
