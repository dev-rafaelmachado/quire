// @vitest-environment jsdom
import { act, cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { SpecDetail } from "../lib/ipc";

vi.mock("../lib/ipc", () => ({
  asCmdError: (e: unknown) => e,
  commands: new Proxy({}, { get: () => async () => null }),
  events: new Proxy({}, { get: () => ({ listen: async () => () => undefined }) }),
}));

const { startDevHooks } = await import("./devHooks");
const { StatusStrip } = await import("../features/spec-status/StatusStrip");
const { useSpecStatus } = await import("../features/spec-status/store");
const { useProblems } = await import("../features/problems/store");
const { useSpecView } = await import("../features/spec-view/store");
const { tipOf } = await import("../ui/tooltip.testing");

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("dev hooks", () => {
  it("?demo=statuserror shows the status strip with the whole status call failed, the problems still there (T23)", () => {
    vi.useFakeTimers();
    window.history.replaceState(null, "", "/?demo=statuserror");
    startDevHooks();
    const detail = { spec: { instances: [{ id: 9 }], defaultIndex: 0 }, instanceIndex: 0 } as unknown as SpecDetail;
    act(() => useSpecView.setState({ detail, doc: {} as never }));
    act(() => void vi.advanceTimersByTime(600));
    expect(useSpecStatus.getState()).toMatchObject({ instanceId: 9, status: null, error: { code: "index_busy" } });
    expect(useProblems.getState()).toMatchObject({ instanceId: 9, error: null, report: { errorCount: 1, warningCount: 2 } });
    // The demo holds: a reload of the copy does not replace it.
    void useSpecStatus.getState().load(9);
    expect(useSpecStatus.getState().error).not.toBeNull();

    render(<StatusStrip instanceId={9} tabs={["spec.md", "tasks.md", "gates.jsonl"]} />);
    const strip = screen.getByRole("group", { name: "Estado da spec" });
    const failed = within(strip).getAllByRole("img", { name: /^Estado indisponível: / });
    expect(failed.map((i) => i.closest("[data-status-item]")!.getAttribute("data-status-item"))).toEqual(["progress", "gate"]);
    for (const item of failed) {
      expect(item.textContent).toBe("estado indisponível");
      expect(tipOf(item)).toMatch(/^Estado indisponível: /);
    }
    expect(within(strip).getByRole("button", { name: "1 erro e 2 avisos de estrutura. Abrir o painel de problemas" })).toBeTruthy();
    expect(strip.hasAttribute("aria-busy")).toBe(false);
  });
});
