// Loading and failure of the gates and lessons store (TSK-06, UX-09): each file fails on its own,
// and an answer that comes back after a newer one never replaces it.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { GatesView } from "../../lib/ipc";

const getGates = vi.fn();
const getLessons = vi.fn();
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => e,
  commands: {
    getGates: (...a: unknown[]) => getGates(...a),
    getLessons: (...a: unknown[]) => getLessons(...a),
  },
}));

const { useLogs } = await import("./store");

const gates = (n: number): GatesView => ({ runs: [], missing: false, counts: { runs: n, passed: n, failed: 0, unknown: 0 }, skipped: 0, skippedLines: [] });
const lessons = { lessons: [], skipped: 0, skippedLines: [] };
const both = { gates: true, lessons: true };

beforeEach(() => {
  getGates.mockReset();
  getLessons.mockReset();
  useLogs.setState({ instanceId: null, files: { gates: false, lessons: false }, gates: null, lessons: null, loading: false, gatesError: null, lessonsError: null, open: new Set() });
});

describe("logs store (TSK-06)", () => {
  it("is loading until both files answer", async () => {
    let answer!: (v: GatesView) => void;
    getGates.mockReturnValue(new Promise((res) => (answer = res)));
    getLessons.mockResolvedValue(lessons);
    const done = useLogs.getState().load(7, both);
    expect(useLogs.getState()).toMatchObject({ instanceId: 7, loading: true });
    answer(gates(1));
    await done;
    expect(useLogs.getState()).toMatchObject({ loading: false, gatesError: null });
    expect(useLogs.getState().gates?.counts.runs).toBe(1);
  });

  it("unreadable gates leave the lessons readable; retry reads again", async () => {
    getGates.mockRejectedValueOnce({ code: "io", message: "denied" });
    getLessons.mockResolvedValue(lessons);
    await useLogs.getState().load(7, both);
    expect(useLogs.getState()).toMatchObject({ gates: null, gatesError: { code: "io" }, lessons, lessonsError: null });
    getGates.mockResolvedValueOnce(gates(2));
    await useLogs.getState().retry();
    expect(useLogs.getState()).toMatchObject({ gatesError: null });
    expect(useLogs.getState().gates?.counts.runs).toBe(2);
  });

  it("a failed copy is read again when its tab opens again", async () => {
    getGates.mockRejectedValueOnce({ code: "io", message: "denied" }).mockResolvedValueOnce(gates(3));
    getLessons.mockResolvedValue(lessons);
    await useLogs.getState().load(7, both);
    await useLogs.getState().load(7, both);
    expect(useLogs.getState().gates?.counts.runs).toBe(3);
  });

  it("an answer that comes back after a newer one is dropped", async () => {
    let late!: (v: GatesView) => void;
    getGates.mockReturnValueOnce(new Promise((res) => (late = res))).mockResolvedValueOnce(gates(8));
    getLessons.mockResolvedValue(lessons);
    const first = useLogs.getState().load(7, both);
    await useLogs.getState().load(8, both);
    late(gates(7));
    await first;
    expect(useLogs.getState().instanceId).toBe(8);
    expect(useLogs.getState().gates?.counts.runs).toBe(8);
  });

  it("a reload that fails keeps what is on screen", async () => {
    getGates.mockResolvedValueOnce(gates(4)).mockRejectedValueOnce({ code: "io", message: "busy" });
    getLessons.mockResolvedValue(lessons);
    await useLogs.getState().load(7, both);
    await useLogs.getState().reload();
    expect(useLogs.getState().gates?.counts.runs).toBe(4);
    expect(useLogs.getState().gatesError).toBeNull();
  });
});
