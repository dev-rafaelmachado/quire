// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ProjectSummary, SpecDetail, SpecSummary } from "../../lib/ipc";

let queue: unknown = null;
const onTriage = new Set<() => void>();
const triageQueue = vi.fn(async () => queue);
const cliOpen: { send: ((open: unknown) => void) | null } = { send: null };

vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => ({ code: "x", message: String(e) }),
  commands: { getSpec: async () => null, takeCliOpen: async () => null, triageQueue: () => triageQueue() },
  events: {
    cliOpen: {
      listen: async (fn: (e: unknown) => void) => {
        cliOpen.send = (open) => fn({ payload: { open } });
        return () => undefined;
      },
    },
    triageChanged: {
      listen: async (fn: () => void) => {
        onTriage.add(fn);
        return () => onTriage.delete(fn);
      },
    },
  },
}));

const { applyCliOpen, useCliNavigation } = await import("./cli");
const { Notice } = await import("../spec-view/Notice");
const { useNavigation } = await import("../navigation/store");
const { useSearch } = await import("../search/store");
const { useQueueActions } = await import("../queue/actions");
const { useEditor } = await import("../editor/store");
const { useUnsaved } = await import("../unsaved/store");
const { CliPicker } = await import("./CliPicker");
const { Sidebar } = await import("./Sidebar");
const { useWorkspace } = await import("./store");
const { useSpecView } = await import("../spec-view/store");

const spec = (id: number, folder: string, key: string): SpecSummary => ({
  id,
  folder,
  issueKey: key,
  instances: [
    {
      id: id * 10,
      path: `/ws/p/.specs/features/${folder}`,
      repoRoot: "/ws/p",
      branch: "main",
      kind: "checkout",
      mtimeMs: 1,
      sameAsDefault: true,
      contentHash: "h",
      title: `${key} — Título ${id}`,
      status: null,
      issueUrl: null,
      progress: null,
    },
  ],
  defaultIndex: 0,
  versionsBadge: null,
});
const project = (id: number, name: string, specs: SpecSummary[]): ProjectSummary => ({
  id,
  key: `/ws/${name}/.git`,
  name,
  alias: null,
  preset: "sdd",
  suggestedPreset: null,
  gitWarning: null,
  specs,
});

beforeEach(() => {
  useWorkspace.setState({
    projects: [project(1, "acme_gateway", [spec(1, "acme-200-auth", "ACME-200"), spec(2, "acme-142-x", "ACME-142")]), project(2, "acme_billing", [spec(3, "acme-200-auth", "ACME-200")])],
    loaded: true,
    selectedSpecId: null,
    highlight: null,
    pick: null,
    text: "",
    status: "all",
    collapsed: {},
    config: null,
    scan: null,
  });
  useSpecView.setState({ chosen: {}, notice: null });
});
afterEach(cleanup);

describe("command line navigation", () => {
  it("opens a spec in the requested instance (CLI-03)", () => {
    applyCliOpen({ kind: "spec", specId: 2, instanceId: 20, file: "design.md" });
    expect(useWorkspace.getState().selectedSpecId).toBe(2);
    expect(useSpecView.getState().chosen).toEqual({ 2: 20 });
    expect(useSpecView.getState().requestedTab).toBe("design.md");
  });

  it("highlights the specs of the worktree (CLI-01)", () => {
    applyCliOpen({ kind: "highlight", query: "/ws/p", specIds: [1, 2] });
    render(<Sidebar />);
    expect(screen.getByRole("status").textContent).toContain("2 specs nesta worktree");
    fireEvent.click(screen.getByRole("button", { name: "Limpar destaque" }));
    expect(useWorkspace.getState().highlight).toBeNull();
  });

  it("asks which spec when a key is in two projects (CLI-02)", () => {
    applyCliOpen({ kind: "pick", query: "acme-200", specIds: [1, 3] });
    render(<CliPicker />);
    expect(screen.getByRole("dialog", { name: "Mais de uma spec para acme-200" })).toBeTruthy();
    expect(screen.getByText("acme_billing")).toBeTruthy();
    fireEvent.click(screen.getByText("Título 3"));
    expect(useWorkspace.getState().selectedSpecId).toBe(3);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("a new request closes a picker left open", () => {
    applyCliOpen({ kind: "pick", query: "acme-200", specIds: [1, 3] });
    applyCliOpen({ kind: "spec", specId: 2, instanceId: null, file: null });
    expect(useWorkspace.getState().pick).toBeNull();
  });

  it("says when nothing matches", () => {
    applyCliOpen({ kind: "notFound", query: "NOPE-1" });
    expect(useSpecView.getState().notice).toBe("Nenhuma spec encontrada para NOPE-1.");
  });

  it("does not say nothing matches when the config could not be read: the home screen says why (MSG-01)", () => {
    const config = { path: "/home/dev/.config/quire/config.toml", error: { code: "config_parse", message: "config.toml line 2, column 1: x" }, scanPaths: [], pollIntervalMs: 3000, projects: [], presets: [], theme: null, language: null, scanPathStatus: [], editable: false, rememberSeen: true, onOpen: "home" as const, recents: 8 };
    useWorkspace.setState({ projects: [], config });
    applyCliOpen({ kind: "notFound", query: "ACME-200" });
    expect(useSpecView.getState().notice).toBeNull();
    useWorkspace.setState({ config: { ...config, error: null } });
    applyCliOpen({ kind: "notFound", query: "ACME-200" });
    expect(useSpecView.getState().notice).toBe("Nenhuma spec encontrada para ACME-200.");
  });
});

describe("the banner of a request with no match leaves at the first event (FIL-04)", () => {
  const banner = () => screen.queryByText(/Nenhuma spec encontrada/)?.textContent ?? null;
  const TEXT = "Nenhuma spec encontrada para NOPE-1.";
  const view = (over: object) => ({ generation: 1, computedAt: 1, total: 1, groups: [{ spec: "acme-142-x", at: 5 }], waiting: [], unrecognized: [], ...over });
  const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 0))));
  const scanned = async (next: unknown) => {
    queue = next;
    for (const fn of [...onTriage]) fn();
    await settle();
  };
  /** The banner on screen, with the queue already answered once. */
  const shown = async () => {
    render(<Notice />);
    act(() => applyCliOpen({ kind: "notFound", query: "NOPE-1" }));
    await settle();
    expect(banner()).toBe(TEXT);
  };
  const open = { id: 2, tabs: ["spec.md", "design.md"], others: [], excluded: [], missingFiles: [], headerFiles: [], instanceIndex: 0, spec: { id: 2, instances: [{ id: 20 }, { id: 21 }] } } as unknown as SpecDetail;

  beforeEach(() => {
    queue = view({});
    useNavigation.setState({ back: [], forward: [] });
    useWorkspace.setState({ prefsOpen: false });
    useSpecView.setState({ specId: null, detail: null, tab: null, file: null });
  });
  afterEach(() => {
    act(() => useSpecView.setState({ notice: null }));
    expect(onTriage.size, "nothing keeps listening once the banner is gone").toBe(0);
  });

  it("closing it", async () => {
    await shown();
    fireEvent.click(screen.getByRole("button"));
    expect(banner()).toBeNull();
  });

  it("navigating: another spec, the preferences, the search, a tab, a copy or a place in the same spec", async () => {
    const moves: Record<string, () => void> = {
      spec: () => useWorkspace.getState().select(2),
      preferences: () => useWorkspace.getState().setPrefsOpen(true),
      search: () => useSearch.setState({ open: true }),
      tab: () => useSpecView.setState({ tab: "design.md" }),
      copy: () => useSpecView.setState({ detail: { ...open, instanceIndex: 1 } }),
      place: () => useNavigation.setState({ back: [{ specId: 2, instanceId: 20, file: "spec.md", line: null, anchor: null, scrollTop: 0 }] }),
    };
    for (const [name, move] of Object.entries(moves)) {
      useWorkspace.setState({ selectedSpecId: null, prefsOpen: false });
      useSearch.setState({ open: false });
      useSpecView.setState({ specId: 2, detail: open, tab: "spec.md", file: "spec.md" });
      await shown();
      act(move);
      expect(banner(), name).toBeNull();
      cleanup();
    }
    useSearch.setState({ open: false });
  });

  it("the queue changing, after a scan or by a skipped item", async () => {
    await shown();
    await scanned(view({ generation: 2, groups: [] , total: 0 }));
    expect(banner()).toBeNull();
    cleanup();
    await shown();
    act(() => useQueueActions.setState({ skips: { x: "1" } }));
    expect(banner()).toBeNull();
    useQueueActions.setState({ skips: {} });
  });

  it("a new request to open, also one the unsaved changes hold back", async () => {
    await shown();
    act(() => applyCliOpen({ kind: "highlight", query: "/ws/p", specIds: [1] }));
    expect(banner()).toBeNull();
    cleanup();

    const Listener = () => {
      useCliNavigation();
      return null;
    };
    render(<Listener />);
    await shown();
    useEditor.setState({ dirty: true, buffer: { instanceId: 1, name: "spec.md" } as never });
    act(() => cliOpen.send?.({ kind: "spec", specId: 1, instanceId: null, file: null }));
    expect(useWorkspace.getState().selectedSpecId, "held by the guard").toBeNull();
    expect(banner()).toBeNull();
    useEditor.setState({ dirty: false, buffer: null });
    useUnsaved.setState(useUnsaved.getInitialState());
  });

  it("another request with no match keeps one banner, with the new name", async () => {
    await shown();
    act(() => applyCliOpen({ kind: "notFound", query: "NOPE-2" }));
    await settle();
    expect(banner()).toBe("Nenhuma spec encontrada para NOPE-2.");
    expect(onTriage.size).toBe(1);
  });

  it("stays with time, after a scan that changed nothing, and while a spec loads", async () => {
    vi.useFakeTimers();
    try {
      render(<Notice />);
      act(() => applyCliOpen({ kind: "notFound", query: "NOPE-1" }));
      await act(() => vi.advanceTimersByTimeAsync(24 * 60 * 60 * 1000));
      expect(banner()).toBe(TEXT);
    } finally {
      vi.useRealTimers();
    }
    await scanned(view({ generation: 9, computedAt: 99 }));
    expect(banner()).toBe(TEXT);
    act(() => useSpecView.setState({ detail: open, tab: "spec.md", file: "spec.md" }));
    expect(banner()).toBe(TEXT);
  });

  it("a queue not computed yet is not a change: its first answer is the one to compare with", async () => {
    queue = null;
    await shown();
    await scanned(view({}));
    expect(banner()).toBe(TEXT);
    await scanned(view({ total: 2 }));
    expect(banner()).toBeNull();
  });

  it("leaves the other notices of the strip alone", async () => {
    await shown();
    act(() => useSpecView.getState().setNotice("A cópia aberta foi removida."));
    act(() => useWorkspace.getState().select(2));
    act(() => applyCliOpen({ kind: "highlight", query: "/ws/p", specIds: [1] }));
    expect(useSpecView.getState().notice).toBe("A cópia aberta foi removida.");
  });
});
