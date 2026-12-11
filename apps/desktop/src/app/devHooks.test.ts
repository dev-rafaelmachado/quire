// @vitest-environment jsdom
// `?demo=gateserror` must show the error on the gates tab, which has no markdown doc, and keep
// it when the real read answers (T23: a review rig showed the real gates instead).
import { describe, expect, it, vi } from "vitest";
import type { SpecDetail } from "../lib/ipc";

const getGates = vi.fn();
vi.mock("../lib/ipc", async (orig) => {
  const real = await orig<typeof import("../lib/ipc")>();
  return { ...real, commands: { ...real.commands, getGates: (...a: unknown[]) => getGates(...a), getLessons: () => Promise.resolve(null) } };
});

window.history.replaceState(null, "", "/?demo=gateserror&tab=gates.jsonl");
const { startDevHooks } = await import("./devHooks");
const { useSpecView } = await import("../features/spec-view/store");
const { useLogs } = await import("../features/logs-view/store");

describe("?demo=gateserror (dev only)", () => {
  it("shows the error with no doc on screen and holds it through the real read", async () => {
    getGates.mockResolvedValue({ runs: [], missing: false, counts: { runs: 4, passed: 4, failed: 0, unknown: 0 }, skipped: 0, skippedLines: [] });
    startDevHooks();
    const detail = { spec: { instances: [{ id: 7 }] }, instanceIndex: 0, tabs: ["gates.jsonl", "spec.md"] } as unknown as SpecDetail;
    useSpecView.setState({ detail, tab: "gates.jsonl", file: "gates.jsonl", doc: null });
    expect(useLogs.getState()).toMatchObject({ instanceId: 7, gates: null, loading: false, gatesError: { code: "io" } });
    await useLogs.getState().load(7, { gates: true, lessons: false });
    await useLogs.getState().reload();
    expect(useLogs.getState()).toMatchObject({ gates: null, gatesError: { code: "io" } });
    expect(getGates).not.toHaveBeenCalled();
    await useLogs.getState().retry();
    expect(useLogs.getState().gates?.counts.runs).toBe(4);
  });
});
