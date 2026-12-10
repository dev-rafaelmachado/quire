// @vitest-environment jsdom
// Layout review of v0.3 (RL-08, RL-09, RL-19) on the whole app with a mocked IPC: the window
// never scrolls as a whole, the reading column takes the keys, and the opening header lines of
// a spec stay one per line.
import { readFileSync } from "node:fs";
import { cleanup, fireEvent, render, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ConfigView, ProjectSummary, SpecDetail } from "../lib/ipc";

const SPEC = "# ACME-7 — Layout\n\n**Idioma:** pt-BR\n\n**Repositório:** `acme`\n**Data:** 2026-11-16\n**Status:** aprovada\n\n## Problema\n\nTexto.\n";

const instance = {
  id: 10,
  path: "/ws/acme/.specs/features/acme-7-layout",
  repoRoot: "/ws/acme",
  branch: "main",
  kind: "checkout" as const,
  mtimeMs: 1,
  sameAsDefault: true,
  contentHash: "h",
  title: "ACME-7 — Layout",
  status: null,
  issueUrl: null,
  progress: null,
};
const projects: ProjectSummary[] = [
  {
    id: 1,
    key: "k",
    name: "acme",
    alias: null,
    preset: "exban",
    suggestedPreset: null,
    gitWarning: null,
    specs: [{ id: 5, folder: "acme-7-layout", issueKey: "ACME-7", instances: [instance], defaultIndex: 0, versionsBadge: null }],
  },
];
const detail: SpecDetail = {
  project: { id: 1, name: "acme", displayName: "acme", preset: "exban", issueUrlBase: null },
  spec: projects[0]!.specs[0]!,
  instanceIndex: 0,
  files: [],
  tabs: ["spec.md"],
  others: [],
  excluded: [],
  header: [],
  headerFiles: [],
  missingFiles: [],
  statusTone: null,
  blockers: { kind: "unknown" },
};
const config: ConfigView = {
  path: "/cfg/config.toml",
  error: null,
  scanPaths: ["/ws"],
  pollIntervalMs: 3000,
  projects: [],
  presets: ["exban"],
  theme: null,
  language: null,
  scanPathStatus: [],
  editable: true,
  rememberSeen: true,
};
const handlers: Record<string, (...a: unknown[]) => unknown> = {
  getConfig: () => config,
  getWatchStatus: () => ({ repos: 1, native: 1, polled: 0, pollIntervalMs: 3000, fallbacks: [], error: null }),
  listProjects: () => projects,
  getSpec: () => detail,
  readFile: (_id, file) => ({ name: file, kind: "markdown", size: SPEC.length, text: SPEC, large: false }),
  referencesAt: () => [],
  orphanTemps: () => [],
};
vi.mock("../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy({}, { get: (_, name: string) => async (...a: unknown[]) => handlers[name]?.(...a) ?? null }),
  events: new Proxy({}, { get: () => ({ listen: async () => () => undefined }) }),
}));
vi.mock("../lib/markdown/highlight", () => ({ highlight: async () => null, cachedHighlight: () => undefined, canHighlight: () => false }));

const { App } = await import("../App");
const { useWorkspace } = await import("../features/workspace/store");

afterEach(cleanup);

// jsdom gives `import.meta.url` an http scheme: the file is read from the package root.
const css = readFileSync(`${process.cwd()}/src/index.css`, "utf8");

describe("layout review (v0.3)", () => {
  it("the document never scrolls; only columns do (RL-08)", () => {
    expect(css).toMatch(/html,\s*body\s*\{\s*overflow:\s*hidden;\s*\}/);
  });

  it("long words and URLs wrap in the reading column (RL-09)", () => {
    const md = /\n\s*\.md\s*\{([^}]*)\}/.exec(css)?.[1] ?? "";
    expect(md).toContain("overflow-wrap: break-word");
  });

  it("the reading column takes the focus, so PageDown scrolls it and not the window (RL-08)", async () => {
    useWorkspace.setState({ selectedSpecId: 5 });
    const { container } = render(<App />);
    const panel = await waitFor(() => {
      const el = container.querySelector<HTMLElement>("[role=tabpanel]");
      expect(el?.querySelector("h2")).toBeTruthy();
      return el as HTMLElement;
    });
    expect(panel.tabIndex).toBe(-1);
    await waitFor(() => expect(document.activeElement).toBe(panel));
    const page = document.scrollingElement ?? document.documentElement;
    const before = page.scrollTop;
    fireEvent.keyDown(document.activeElement as Element, { key: "PageDown" });
    expect(page.scrollTop).toBe(before);
  });

  it("the opening field lines stay one per line (RL-19)", async () => {
    useWorkspace.setState({ selectedSpecId: 5 });
    const { container } = render(<App />);
    const para = await waitFor(() => {
      const p = [...container.querySelectorAll(".md p")].find((x) => x.textContent?.includes("Data:"));
      expect(p).toBeTruthy();
      return p as HTMLElement;
    });
    expect(para.querySelectorAll("br")).toHaveLength(2);
  });
});
