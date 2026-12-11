// @vitest-environment jsdom
// What the tasks tab shows while the tasks load or fail (TSK-06, UX-09): a skeleton, never the raw
// markdown flashing first; a failure in `--warn` with a retry, never colour alone.
import { cleanup, fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpecStatus, TasksView } from "../../lib/ipc";

const getTasks = vi.fn();
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => e,
  commands: {
    getTasks: (...a: unknown[]) => getTasks(...a),
    getGates: async () => ({ runs: [] }),
  },
}));

const { useTasks } = await import("./store");
const { useSpecStatus } = await import("../spec-status/store");
const { TasksLoadError, TasksSkeleton, useTasksSurface } = await import("./states");

const view = (structured: boolean) => ({ structured }) as TasksView;
const surface = (id: number | undefined) => renderHook(() => useTasksSurface(id)).result.current;

beforeEach(() => {
  getTasks.mockReset();
  useTasks.setState({ instanceId: null, view: null, gates: [], gatesError: null, loading: false, error: null, selected: null, reveal: null });
  useSpecStatus.setState({ instanceId: null, status: null, error: null });
});
afterEach(cleanup);

describe("tasks surface (TSK-06)", () => {
  it("is loading until the tasks of this instance arrive", () => {
    expect(surface(7)).toBe("loading");
    useTasks.setState({ instanceId: 7, loading: true });
    expect(surface(7)).toBe("loading");
    useTasks.setState({ instanceId: 3, loading: false, view: view(true) });
    expect(surface(7)).toBe("loading");
  });

  it("shows the phases, the failure or the plain markdown once they arrive", () => {
    useTasks.setState({ instanceId: 7, view: view(true) });
    expect(surface(7)).toBe("structured");
    useTasks.setState({ view: view(false) });
    expect(surface(7)).toBe("plain");
    useTasks.setState({ view: null, error: { code: "io", message: "Permission denied (os error 13)" } });
    expect(surface(7)).toBe("error");
  });

  it("never flashes a skeleton when the preset reads no phases", () => {
    useSpecStatus.setState({ instanceId: 7, status: { tasks: { kind: "notApplicable" } } as unknown as SpecStatus });
    expect(surface(7)).toBe("plain");
    expect(surface(undefined)).toBe("plain");
  });

  it("says it is loading to assistive technology, with a busy region", () => {
    render(<TasksSkeleton />);
    expect(screen.getByRole("status").textContent).toBe("Carregando tarefas…");
    expect(document.querySelector("[data-tasks-loading]")!.getAttribute("aria-busy")).toBe("true");
    // The skeleton has the shape of the list it stands for, at the same width (RL-12).
    expect(document.querySelector("[data-tasks-loading] .mx-auto")?.className).toContain("max-w-[784px]");
  });

  it("says what failed in --warn, with words, and retries", async () => {
    getTasks.mockResolvedValue({ structured: true, done: 0, total: 0, next: null, fingerprint: "0", checkbox: false, locked: null, details: [], phases: [] });
    useTasks.setState({ instanceId: 7, view: null, error: { code: "io", message: "Permission denied (os error 13)" } });
    render(<TasksLoadError />);
    const alert = screen.getByRole("alert");
    expect(alert.className).toContain("text-warn");
    expect(alert.className).not.toContain("text-err");
    expect(alert.textContent).toMatch(/tarefas/i);
    fireEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(getTasks).toHaveBeenCalledWith(7);
    await waitFor(() => expect(useTasks.getState().error).toBeNull());
  });
});
