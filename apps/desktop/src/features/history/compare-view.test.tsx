// @vitest-environment jsdom
// T18 (HIS-07): "Comparar com a aberta" in the copy picker, on the whole app with a mocked IPC.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ConfigView, InstanceSummary, ProjectSummary, SpecDetail } from "../../lib/ipc";

const inst = (id: number, path: string, branch: string, kind: "checkout" | "worktree", hash: string): InstanceSummary => ({
  id,
  path: `${path}/.specs/features/acme-170-rate-limit`,
  repoRoot: path,
  branch,
  kind,
  mtimeMs: 1,
  sameAsDefault: hash === "h1",
  contentHash: hash,
  title: "ACME-170 — Limite",
  status: null,
  issueUrl: null,
  progress: null,
});
const main = inst(10, "/ws/projects/acme_gateway", "main", "checkout", "h1");
const wt = inst(11, "/ws/projects/.worktrees/acme-142/acme_gateway", "feat/acme-142", "worktree", "h1");
const ext = inst(12, "/ws/external/acme-170/acme_gateway", "feat/acme-170-rate-limit", "worktree", "h2");
const spec = { id: 5, folder: "acme-170-rate-limit", issueKey: "ACME-170", instances: [main, wt, ext], defaultIndex: 0, versionsBadge: 2 };
const projects: ProjectSummary[] = [
  { id: 1, key: "k", name: "acme_gateway", alias: null, preset: "sdd", suggestedPreset: null, gitWarning: null, specs: [spec] },
];
const files: Record<number, Record<string, string | null>> = {
  10: { "spec.md": "# ACME-170\n", "tasks.md": "- [x] T1: Contador\n- [ ] T2: Resposta 429 com Retry-After\n", "design.md": "# Design\n" },
  12: {
    "spec.md": "# ACME-170\n",
    "tasks.md": "- [x] T1: Contador\n- [x] T2: Resposta 429 com Retry-After (2b3c4d5)\n",
    "design.md": "# Design\n",
    "notes.md": "anotação da worktree\n",
  },
};
const detailOf = (id: number): SpecDetail => ({
  project: { id: 1, name: "acme_gateway", displayName: "acme_gateway", preset: "sdd", issueUrlBase: null },
  spec,
  instanceIndex: spec.instances.findIndex((i) => i.id === id),
  files: Object.keys(files[id] ?? files[10]!).map((name) => ({ name, size: 1, mtimeMs: 1, primary: true })),
  tabs: ["spec.md", "design.md", "tasks.md"],
  others: [],
  excluded: [],
  header: [],
  headerFiles: [],
  missingFiles: [],
  statusTone: null,
  blockers: { kind: "unknown" },
});
const config: ConfigView = {
  path: "/cfg/config.toml",
  error: null,
  scanPaths: ["/ws"],
  pollIntervalMs: 3000,
  projects: [],
  presets: ["sdd"],
  theme: null,
  language: null,
  scanPathStatus: [],
  editable: true,
  rememberSeen: true,
  onOpen: "home",
  recents: 8,
};
const called: string[] = [];
const handlers: Record<string, (...a: unknown[]) => unknown> = {
  getConfig: () => config,
  getWatchStatus: () => ({ repos: 1, native: 1, polled: 0, pollIntervalMs: 3000, fallbacks: [], refused: [], error: null }),
  listProjects: () => projects,
  getSpec: (_spec, id) => detailOf((id as number | null) ?? 10),
  readFile: (id, name) => {
    const text = files[id as number]?.[name as string] ?? null;
    return { name, kind: "markdown", size: text?.length ?? 0, text, large: false };
  },
  referencesAt: () => [],
  compareRequirements: () => ({ beforeBranch: "main", afterBranch: "feat/acme-170-rate-limit", outcome: { kind: "noIds" } }),
  orphanTemps: () => [],
};
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy(
    {},
    {
      get: (_, name: string) => async (...a: unknown[]) => {
        called.push(name);
        return handlers[name]?.(...a) ?? null;
      },
    },
  ),
  events: new Proxy({}, { get: () => ({ listen: async () => () => undefined }) }),
}));
vi.mock("../../lib/markdown/highlight", () => ({ highlight: async () => null, cachedHighlight: () => undefined, canHighlight: () => false }));
vi.mock("../../lib/diff/codemirror", () => ({
  createDiff: (parent: HTMLElement, after: string, before: string, label: string) => {
    parent.setAttribute("aria-label", label);
    parent.textContent = `ANTES[${before}] DEPOIS[${after}]`;
    return () => undefined;
  },
}));

const { App } = await import("../../App");
const { useWorkspace } = await import("../workspace/store");
const { useEditor } = await import("../editor/store");
const { useCompare } = await import("./compare");
const { tipOf } = await import("../../ui/tooltip.testing");

afterEach(() => {
  act(() => useCompare.getState().close());
  cleanup();
});

describe("compare copies", () => {
  it("lists equal, different and one-copy files and diffs them from the disk, without git", async () => {
    useWorkspace.setState({ selectedSpecId: 5 });
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Trocar instância da spec (2 versões entre 3 cópias)" }, { timeout: 5000 }));
    const picker = screen.getByRole("dialog");
    expect(within(picker).getByRole("button", { name: "Comparar com a aberta" }).hasAttribute("disabled")).toBe(true);
    fireEvent.click(within(picker).getByRole("radio", { checked: false, name: /feat\/acme-170-rate-limit/ }));
    called.length = 0;
    fireEvent.click(within(picker).getByRole("button", { name: "Comparar com a aberta" }));

    const view = await screen.findByRole("region", { name: "Comparação de cópias da spec" });
    const list = within(view).getByRole("list", { name: "Arquivos das duas cópias" });
    await waitFor(() => expect(within(list).getAllByRole("button")).toHaveLength(4));
    expect(within(list).getAllByRole("button").map((b) => b.textContent)).toEqual(["tasks.md±2", "notes.mdsó na escolhida", "design.md=", "spec.md="]);
    expect(within(view).getByRole("status").textContent).toBe("1 arquivo diverge, 2 idênticos, 1 só numa cópia.");
    // Before and after name their copies in full: they wrap, never end cut (T18).
    for (const label of view.querySelectorAll("dd")) {
      expect(label.className).not.toContain("truncate");
      expect(label.getAttribute("title")).toBeTruthy();
    }
    expect(within(view).getByRole("heading", { level: 2 }).getAttribute("title")).toContain("feat/acme-170-rate-limit");
    // The first different file is open, the open copy as "before".
    const diff = await screen.findByLabelText("Diferenças em tasks.md");
    expect(diff.textContent).toContain("ANTES[- [x] T1: Contador\n- [ ] T2");
    expect(diff.textContent).toContain("DEPOIS[- [x] T1: Contador\n- [x] T2: Resposta 429 com Retry-After (2b3c4d5)");
    fireEvent.click(within(list).getByRole("button", { name: /spec\.md/ }));
    expect(await screen.findByText("spec.md é igual nas duas cópias.")).toBeTruthy();
    fireEvent.click(within(list).getByRole("button", { name: /notes\.md/ }));
    expect(await screen.findByText(/notes\.md só existe em feat\/acme-170-rate-limit/)).toBeTruthy();
    // Only disk reads: no history call, so no git.
    expect(called.filter((c) => c.startsWith("history"))).toEqual([]);
    // `recordVisit` is the resume bookkeeping (T13): it fires 600 ms after an open, so a slow
    // run sees it and a fast one does not. It writes navigation.json and never touches git.
    expect(new Set(called.filter((c) => c !== "recordVisit"))).toEqual(new Set(["getSpec", "readFile", "compareRequirements"]));
  });

  it("at 1280 px the header of the comparison still cuts the branch before the project (LZO-07)", async () => {
    const width = window.innerWidth;
    window.innerWidth = 1280;
    try {
      useWorkspace.setState({ selectedSpecId: 5 });
      render(<App />);
      const trigger = await screen.findByRole("button", { name: "Trocar instância da spec (2 versões entre 3 cópias)" }, { timeout: 5000 });
      await act(async () => useCompare.getState().show(5, main, ext));
      await screen.findByRole("region", { name: "Comparação de cópias da spec" });
      const header = document.querySelector("header") as HTMLElement;
      // Project and spec stay in the trail, which asks for its natural width; the badge is the
      // same one of the reading, and is what shrinks, down to 8 characters of the branch.
      const trail = within(header).getByRole("navigation", { name: "Localização" });
      expect(trail.textContent).toContain("acme_gateway");
      expect(trail.className.split(" ")).toEqual(expect.arrayContaining(["min-w-0", "flex-auto"]));
      const badge = [...header.children].find((el) => el.contains(trigger)) as HTMLElement;
      expect(Number(/(?:^|\s)shrink-\[(\d+)\]/.exec(badge.className)?.[1])).toBeGreaterThanOrEqual(100_000);
      const floors = [...trigger.querySelectorAll<HTMLElement>("[style*='--floor']")];
      expect(floors.length).toBeGreaterThan(0);
      expect(floors[0]?.style.getPropertyValue("--floor")).toBe(`${Math.min(8, main.branch?.length ?? 0)}ch`);
      // Both full names are in the tooltips.
      expect(tipOf(trigger)).toContain(main.branch);
      expect(tipOf(trail.querySelector('[data-crumb="project"]') as HTMLElement)).toBe("acme_gateway");
    } finally {
      window.innerWidth = width;
    }
  });

  it("warns that unsaved changes are not in the comparison", async () => {
    useWorkspace.setState({ selectedSpecId: 5 });
    render(<App />);
    await screen.findByRole("button", { name: "Trocar instância da spec (2 versões entre 3 cópias)" }, { timeout: 5000 });
    act(() => useEditor.setState({ dirty: true }));
    await act(async () => useCompare.getState().show(5, main, ext));
    expect((await screen.findByRole("note")).textContent).toContain("a comparação usa o que está em disco");
    act(() => useEditor.setState({ dirty: false }));
  });
});
