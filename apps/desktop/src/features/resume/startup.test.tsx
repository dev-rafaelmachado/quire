// @vitest-environment jsdom
// "Ao abrir" at startup (RES-02) on the whole app with a mocked IPC: until the recents answer
// arrives the center column is empty, so neither "Vazio" nor the last spec is preceded by a flash
// of the home screen; a failed or missing answer still ends on the home screen.
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConfigView, ResumeView } from "../../lib/ipc";

const config: ConfigView = {
  path: "/cfg/config.toml",
  error: null,
  scanPaths: ["/ws"],
  pollIntervalMs: 3000,
  projects: [],
  presets: [],
  theme: null,
  language: null,
  scanPathStatus: [],
  editable: true,
  rememberSeen: true,
  onOpen: "home",
  recents: 8,
};

/** The answer to `getResume`, settled by each test. */
let resume: Promise<ResumeView> = new Promise(() => undefined);
const handlers: Record<string, (...a: unknown[]) => unknown> = {
  getConfig: () => config,
  getWatchStatus: () => ({ repos: 1, native: 1, polled: 0, pollIntervalMs: 3000, fallbacks: [], refused: [], error: null }),
  getUserStateStatus: () => ({ warning: null }),
  getNavigation: () => ({ recents: [], filters: {}, collapsed: [], palette: [], layout: { sidebarCollapsed: false, rightCollapsed: false } }),
  listProjects: () => [],
  getResume: () => resume,
};
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy({}, { get: (_, name: string) => async (...a: unknown[]) => handlers[name]?.(...a) ?? null }),
  events: new Proxy({}, { get: () => ({ listen: async () => () => undefined }) }),
}));

const { App } = await import("../../App");
const { RESTORE_WAIT, resetResume, restoreState, useResume } = await import("./store");
const { applyCliOpen } = await import("../workspace/cli");
const { useWorkspace } = await import("../workspace/store");

function deferred(): { promise: Promise<ResumeView>; resolve: (v: ResumeView) => void; reject: (e: unknown) => void } {
  let resolve: (v: ResumeView) => void = () => undefined;
  let reject: (e: unknown) => void = () => undefined;
  const promise = new Promise<ResumeView>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const home = () => screen.queryByRole("heading", { name: "Precisa de mim" });
const continuar = () => screen.queryByRole("heading", { name: "Continuar" });

/** Renders the app and waits until the startup asked for the recents. */
async function start(answer: Promise<ResumeView>): Promise<void> {
  resume = answer;
  render(<App />);
  await waitFor(() => expect(useWorkspace.getState().loaded).toBe(true));
  await act(async () => {
    await new Promise((r) => setTimeout(r, 20));
  });
}

beforeEach(() => {
  resetResume();
  useWorkspace.setState({ selectedSpecId: null, prefsOpen: false, highlight: null });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("Ao abrir at startup (RES-02)", () => {
  it.each(["home", "empty"] as const)("shows no home screen before the answer, then follows \"Ao abrir: %s\"", async (onOpen) => {
    const answer = deferred();
    await start(answer.promise);
    expect(restoreState()).toBe("pending");
    expect(document.querySelector("[data-starting]")).not.toBeNull();
    expect(home()).toBeNull();
    expect(continuar()).toBeNull();
    expect(screen.queryByText("Nada aberto")).toBeNull();

    await act(async () => answer.resolve({ items: [], onOpen }));
    if (onOpen === "home") {
      expect(await screen.findByRole("heading", { name: "Precisa de mim" })).toBeTruthy();
      expect(await screen.findByRole("heading", { name: "Continuar" })).toBeTruthy();
      expect(useResume.getState().blank).toBe(false);
    } else {
      expect(await screen.findByText("Nada aberto")).toBeTruthy();
      expect(home()).toBeNull();
      expect(continuar()).toBeNull();
    }
    expect(document.querySelector("[data-starting]")).toBeNull();
  });

  it("a failed answer falls back to the home screen", async () => {
    const answer = deferred();
    await start(answer.promise);
    expect(home()).toBeNull();
    await act(async () => answer.reject({ code: "io", message: "acme_disk_error" }));
    expect(await screen.findByRole("heading", { name: "Precisa de mim" })).toBeTruthy();
    expect(restoreState()).toBe("done");
  });

  it("quire . while the answer is pending shows the home screen with the highlight at once", async () => {
    const answer = deferred();
    await start(answer.promise);
    expect(home()).toBeNull();
    act(() => applyCliOpen({ kind: "highlight", query: "/ws/acme_billing", specIds: [] }));
    expect(await screen.findByRole("heading", { name: "Precisa de mim" })).toBeTruthy();
    expect(restoreState()).toBe("cancelled");
    // The late answer changes nothing.
    await act(async () => answer.resolve({ items: [], onOpen: "empty" }));
    expect(home()).not.toBeNull();
    expect(useResume.getState().blank).toBe(false);
  });

  it("an answer that never comes ends on the home screen after a while", async () => {
    vi.useFakeTimers();
    resume = new Promise(() => undefined);
    render(<App />);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(RESTORE_WAIT - 100);
    });
    expect(home()).toBeNull();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(200);
    });
    expect(home()).not.toBeNull();
    expect(restoreState()).toBe("cancelled");
  });
});
