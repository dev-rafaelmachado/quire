import { beforeEach, describe, expect, it, vi } from "vitest";

type Handler = (e: { payload: unknown }) => void;
const handlers: Record<string, Handler> = {};
const calls: string[] = [];
let lists: unknown[][] = [];
const OFF = { repos: 0, native: 0, polled: 0, pollIntervalMs: 3000, fallbacks: [], refused: [], error: null };
const ON = { repos: 5, native: 10, polled: 0, pollIntervalMs: 3000, fallbacks: [], refused: [], error: null };
let watchAnswer: () => Promise<unknown> = async () => OFF;

/** A promise to settle by hand, like an IPC answer that arrives late. */
function later<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}

vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => ({ code: "x", message: String(e) }),
  commands: {
    getConfig: async () => {
      calls.push("getConfig");
      return { path: null, error: null, scanPaths: ["/ws"], pollIntervalMs: 3000, projects: [], presets: [] };
    },
    listProjects: async () => {
      calls.push("listProjects");
      return lists.shift() ?? [];
    },
    getWatchStatus: () => {
      calls.push("getWatchStatus");
      return watchAnswer();
    },
    getUserStateStatus: async () => ({ warning: null }),
    startScan: async () => {
      calls.push("startScan");
      return null;
    },
  },
  events: {
    scanProgress: { listen: async (h: Handler) => void (handlers["scan"] = h) },
    specsChanged: { listen: async (h: Handler) => void (handlers["changed"] = h) },
    watchStatus: { listen: async (h: Handler) => void (handlers["watch"] = h) },
    userStateStatus: { listen: async (h: Handler) => void (handlers["userState"] = h) },
  },
}));

const { useWorkspace } = await import("./store");

describe("workspace store", () => {
  beforeEach(() => {
    calls.length = 0;
    watchAnswer = async () => OFF;
  });

  it("lists from the cache first, then scans, and reloads as the scan reports (DSC-04)", async () => {
    vi.useFakeTimers();
    lists = [[{ id: 1, name: "cached" }], [{ id: 1 }, { id: 2 }]];
    await useWorkspace.getState().init();
    expect(calls).toEqual(["getConfig", "getWatchStatus", "listProjects", "startScan"]);
    expect(useWorkspace.getState().projects).toHaveLength(1);

    handlers["scan"]?.({ payload: { phase: "indexing", found: 2, processed: 1, total: 2, errors: [], message: null, code: null } });
    expect(useWorkspace.getState().scan?.phase).toBe("indexing");
    handlers["changed"]?.({ payload: null });
    handlers["changed"]?.({ payload: null }); // throttled into one reload
    await vi.advanceTimersByTimeAsync(200);
    expect(calls.filter((c) => c === "listProjects")).toHaveLength(2);
    expect(useWorkspace.getState().projects).toHaveLength(2);
    vi.useRealTimers();
  });

  // About 40% of the screenshot launches kept "Watcher desligado": the store asked for the
  // status when the scan said "done", before that round had started the watcher, and the late
  // answer replaced the `watch://status` event that said it was on.
  it("keeps the watcher event over an older answer when a scan ends (WAT-03)", async () => {
    await useWorkspace.getState().init();
    const answer = later<unknown>();
    watchAnswer = () => answer.promise;
    handlers["scan"]?.({ payload: { phase: "done", found: 2, processed: 2, total: 2, errors: [], message: null, code: null } });
    handlers["watch"]?.({ payload: ON });
    answer.resolve(OFF);
    await Promise.resolve();
    await new Promise((r) => setTimeout(r, 0));
    expect(useWorkspace.getState().watch?.repos).toBe(5);
  });

  it("keeps a watcher event that arrives while the first answer is on its way", async () => {
    vi.resetModules();
    const fresh = (await import("./store")).useWorkspace;
    const answer = later<unknown>();
    watchAnswer = () => answer.promise;
    const run = fresh.getState().init();
    await vi.waitFor(() => expect(calls).toContain("getWatchStatus"));
    handlers["watch"]?.({ payload: ON });
    answer.resolve(OFF);
    await run;
    expect(fresh.getState().watch?.repos).toBe(5);
  });
});
