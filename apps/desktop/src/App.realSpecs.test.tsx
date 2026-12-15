// @vitest-environment jsdom
// Smoke test on real specs: the whole app is mounted on a mocked IPC that reads the files of
// this repository's own `.specs/features/` (and the synthetic fixtures, for validation, gates
// and lessons), and every tab of every spec is opened in order. No tab may log an error or fall
// back to the failure message. A tab of a real spec once went white (React #137, v0.3).
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ConfigView, FileContent, ProjectSummary, ResolvedRef, SpecDetail } from "./lib/ipc";
import { stripHeaderMapped } from "./lib/markdown/header";

const ROOT = join(__dirname, "..", "..", "..");
const PRIMARY = ["spec.md", "design.md", "tasks.md", "summary.md", "validation.md", "gates.jsonl", "lessons.jsonl"];
const ID = /(?<![A-Za-z0-9_-])[A-Z][A-Z0-9]*-\d+(?![A-Za-z0-9_])/g;

interface Folder {
  id: number;
  path: string;
  name: string;
  files: string[];
}

function folders(base: string): string[] {
  try {
    return readdirSync(base)
      .map((n) => join(base, n))
      .filter((p) => statSync(p).isDirectory());
  } catch {
    return [];
  }
}

const real = folders(join(ROOT, ".specs", "features"));
const fixtures = folders(join(ROOT, "fixtures", "templates")).flatMap((p) => folders(join(p, ".specs", "features")));
const specs: Folder[] = [...real, ...fixtures].map((path, i) => ({
  id: i + 1,
  path,
  name: path.split(/[\\/]/).at(-1) ?? path,
  files: readdirSync(path).filter((f) => statSync(join(path, f)).isFile()),
}));

const read = (s: Folder, f: string) => readFileSync(join(s.path, f), "utf8");
const kindOf = (f: string): FileContent["kind"] => (f.endsWith(".md") ? "markdown" : f.endsWith(".jsonl") ? "jsonl" : f.endsWith(".json") ? "json" : "text");

function instance(s: Folder) {
  return {
    id: 100 + s.id,
    path: s.path,
    repoRoot: s.path,
    branch: "main",
    kind: "checkout" as const,
    mtimeMs: 1,
    sameAsDefault: true,
    contentHash: "h",
    title: s.name,
    status: null,
    issueUrl: null,
    progress: null,
  };
}

function summary(s: Folder) {
  return { id: s.id, folder: s.name, issueKey: null, instances: [instance(s)], defaultIndex: 0, versionsBadge: null };
}

function detail(s: Folder): SpecDetail {
  const md = s.files.filter((f) => f.endsWith(".md"));
  return {
    project: { id: 1, name: "quire", displayName: "quire", preset: "generic", issueUrlBase: null },
    spec: summary(s),
    instanceIndex: 0,
    files: s.files.map((name) => ({ name, size: read(s, name).length, mtimeMs: 1, primary: PRIMARY.includes(name) })),
    tabs: PRIMARY.filter((f) => s.files.includes(f)),
    others: s.files.filter((f) => !PRIMARY.includes(f)),
    header: [],
    headerFiles: md.filter((f) => stripHeaderMapped(read(s, f)).text !== read(s, f)),
    missingFiles: [],
    excluded: [],
    statusTone: null,
    blockers: { kind: "unknown" },
  };
}

/** The references the index reports, closely enough: `<!-- ID -->` definitions in spec.md and
 *  requirement ids cited elsewhere, with their real lines. */
function refsOf(s: Folder, file: string): ResolvedRef[] {
  if (!file.endsWith(".md")) return [];
  const target = (lines: number[]) => ({ kind: "requirement" as const, lines, specs: [], path: null, specFile: null, anchor: null, broken: null, fileLines: null });
  const defs = new Map<string, number[]>();
  if (s.files.includes("spec.md")) {
    read(s, "spec.md")
      .split("\n")
      .forEach((line, i) => {
        for (const c of line.matchAll(/<!--(.*?)-->/g)) for (const m of (c[1] ?? "").matchAll(ID)) defs.set(m[0], [...(defs.get(m[0]) ?? []), i + 1]);
      });
  }
  const out: ResolvedRef[] = [];
  read(s, file)
    .split("\n")
    .forEach((line, i) => {
      const comment = /<!--.*?-->/.test(line);
      for (const m of line.matchAll(ID)) {
        const lines = defs.get(m[0]);
        if (!lines) continue;
        out.push({ key: m[0], definition: file === "spec.md" && comment, line: i + 1, col: m.index ?? 0, target: target(lines) });
      }
    });
  return out;
}

function jsonl<T>(text: string, fill: (o: Record<string, unknown>) => T) {
  const rows: T[] = [];
  const skippedLines: number[] = [];
  text.split("\n").forEach((l, i) => {
    if (!l.trim()) return;
    try {
      rows.push(fill(JSON.parse(l) as Record<string, unknown>));
    } catch {
      skippedLines.push(i + 1);
    }
  });
  return { rows, skipped: skippedLines.length, skippedLines };
}

const str = (v: unknown) => (typeof v === "string" ? v : null);
const num = (v: unknown) => (typeof v === "number" ? v : null);
const byInstance = (id: unknown) => specs.find((s) => 100 + s.id === id);

const config: ConfigView = {
  path: "/cfg/config.toml",
  error: null,
  scanPaths: [ROOT],
  pollIntervalMs: 3000,
  projects: [],
  presets: ["sdd", "generic"],
  theme: null,
  language: null,
  scanPathStatus: [],
  editable: true,
  rememberSeen: true,
  onOpen: "home",
  recents: 8,
};
const projects: ProjectSummary[] = [
  { id: 1, key: "k", name: "quire", alias: null, preset: "generic", suggestedPreset: null, gitWarning: null, specs: specs.map(summary) },
];

const handlers: Record<string, (...a: unknown[]) => unknown> = {
  getConfig: () => config,
  getWatchStatus: () => ({ repos: 1, native: 1, polled: 0, pollIntervalMs: 3000, fallbacks: [], refused: [] }),
  listProjects: () => projects,
  startScan: () => null,
  takeCliOpen: () => null,
  orphanTemps: () => [],
  search: () => ({ groups: [], truncated: false, terms: [] }),
  getSpec: (id) => detail(specs.find((s) => s.id === id)!),
  readFile: (inst, name) => {
    const s = byInstance(inst)!;
    const text = read(s, name as string);
    return { name, kind: kindOf(name as string), size: text.length, text, large: false };
  },
  referencesAt: (inst, name) => refsOf(byInstance(inst)!, name as string),
  getTasks: () => ({ structured: false, phases: [], details: [], done: 0, total: 0, fingerprint: null, checkbox: false }),
  getGates: (inst) => {
    const s = byInstance(inst)!;
    if (!s.files.includes("gates.jsonl")) return null;
    const { rows, ...rest } = jsonl(read(s, "gates.jsonl"), (o) => ({
      ts: str(o["ts"]),
      repo: str(o["repo"]),
      level: str(o["level"]),
      cmd: str(o["cmd"]),
      cwd: str(o["cwd"]),
      head: str(o["head"]),
      exit: num(o["exit"]),
      status: str(o["status"]),
      duration_s: num(o["duration_s"]),
      tail: Array.isArray(o["tail"]) ? (o["tail"] as string[]) : [],
    }));
    const runs = rows.reverse();
    return { runs, counts: { runs: runs.length, passes: runs.filter((r) => r.status === "pass").length, fails: runs.filter((r) => r.status === "fail").length }, ...rest };
  },
  getLessons: (inst) => {
    const s = byInstance(inst)!;
    if (!s.files.includes("lessons.jsonl")) return null;
    const { rows, ...rest } = jsonl(read(s, "lessons.jsonl"), (o) => ({
      ts: str(o["ts"]),
      feature: str(o["feature"]),
      signal: str(o["signal"]),
      source: str(o["source"]),
      text: str(o["text"]),
      scope: str(o["scope"]),
    }));
    return { lessons: rows, ...rest };
  },
};
vi.mock("./lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy({}, { get: (_, name: string) => async (...a: unknown[]) => handlers[name]?.(...a) ?? null }),
  events: new Proxy({}, { get: () => ({ listen: async () => () => undefined }) }),
}));
vi.mock("./lib/markdown/highlight", () => ({ highlight: async () => null, cachedHighlight: () => undefined, canHighlight: () => false }));

const { App } = await import("./App");
const { useSpecView } = await import("./features/spec-view/store");
const { useWorkspace } = await import("./features/workspace/store");

afterEach(cleanup);

describe("every tab of every real spec renders (smoke)", () => {
  it("finds the repository's own specs", () => {
    expect(real.length).toBeGreaterThanOrEqual(3);
    expect(specs.filter((s) => s.files.includes("tasks.md")).length).toBeGreaterThanOrEqual(3);
  });

  for (const s of specs) {
    const where = real.includes(s.path) ? ".specs" : "fixtures";
    it(`${where}/${s.name}: ${detail(s).tabs.join(", ")}`, async () => {
      const errors: unknown[][] = [];
      const spy = vi.spyOn(console, "error").mockImplementation((...a: unknown[]) => void errors.push(a));
      try {
        useWorkspace.setState({ selectedSpecId: s.id });
        render(<App />);
        await waitFor(() => expect(useSpecView.getState().detail?.spec.id).toBe(s.id), { timeout: 5000 });
        // Every tab right after every other one: what the previous tab left behind (its
        // references, its scroll) must never leak into the next.
        const tabs = detail(s).tabs;
        const steps = tabs.flatMap((from) => tabs.filter((to) => to !== from).flatMap((to) => [from, to]));
        for (const tab of steps.length > 0 ? steps : tabs) {
          await act(() => useSpecView.getState().selectTab(tab));
          await waitFor(() => expect(useSpecView.getState().content?.name).toBe(tab));
          await act(async () => {
            await new Promise((r) => setTimeout(r, 0));
          });
          expect(screen.queryByText(/Esta aba não pôde ser mostrada/)).toBeNull();
          expect(screen.getAllByRole("tabpanel").length).toBeGreaterThan(0);
          expect(errors, `${s.name} ${tab}: ${String(errors[0]?.[0] ?? "")}`).toEqual([]);
        }
      } finally {
        spy.mockRestore();
      }
      // Up to 42 tab changes on a whole app; the full gate runs every suite at once.
    }, 60_000);
  }
});
