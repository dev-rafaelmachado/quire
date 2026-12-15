// @vitest-environment jsdom
// FND-06: the palette only reads. Nothing it lists or runs writes, except the explicit save of
// the editor ("Salvar o arquivo", Ctrl+S), which it already had and which is the user's own
// command; the content search and the check before opening a snippet call `search` only.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ProjectSummary, SearchResults, SpecDetail } from "../../lib/ipc";

/** Every command that writes a file, the config, the index or the local state, acts outside the
 *  app, or starts or stops work (`openForEdit` prepares an edit, `historyCancel` stops a call):
 *  counted as writers on purpose. Kept in step with `bindings.ts` by the last test. */
const WRITERS = [
  "setConfig",
  "reloadConfig",
  "startScan",
  "exportSave",
  "exportImage",
  "exportPrint",
  "openExternal",
  "openForEdit",
  "saveFile",
  "saveCopy",
  "toggleTask",
  "removeOrphanTemp",
  "createSpecFile",
  "createLock",
  "openInDefaultApp",
  "historyCancel",
  "forgetSeen",
  "forgetNavigation",
  "updateNavigation",
  "recordVisit",
  "forgetRecent",
  "markSeen",
  "markSpecUnseen",
  "markProjectSeen",
  "markFilesSeen",
  "undoSeen",
  "triageResolve",
  "triageCompare",
  "allowExternal",
  "revokeExternal",
];
const READERS = [
  "getConfig",
  "getWatchStatus",
  "takeCliOpen",
  "exportCheck",
  "listProjects",
  "getSpec",
  "readFile",
  "getTasks",
  "getGates",
  "getSpecStatus",
  "getLessons",
  "fileFingerprint",
  "orphanTemps",
  "search",
  "referencesAt",
  "referencedBy",
  "evidenceChain",
  "locateFileLine",
  "lintSpec",
  "lintSummary",
  "historyLog",
  "historyFile",
  "historyChanges",
  "historyCommit",
  "userStateInfo",
  "getNavigation",
  "getResume",
  "getUserStateStatus",
  "seenStates",
  "seenDiff",
  "changedSummary",
  "triageQueue",
  "externalLink",
  "copyContext",
  "copyContextCurrent",
  "compareRequirements",
];

const calls: string[] = [];
let detail: SpecDetail | null = null;
let searchAnswer: SearchResults = { truncated: false, terms: [], groups: [] };
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => e,
  // Every command is recorded; reads that the flow needs answer, the rest never do.
  commands: new Proxy(
    {},
    {
      get: (_t, name: string) =>
        (..._args: unknown[]) => {
          calls.push(name);
          if (name === "getSpec") return Promise.resolve(detail);
          if (name === "search") return Promise.resolve(searchAnswer);
          return new Promise(() => undefined);
        },
    },
  ),
  events: {},
}));

const { paletteItems } = await import("./items");
const { useContent } = await import("./content");
const { usePalette } = await import("./store");
const { useWorkspace } = await import("../workspace/store");
const { useSpecView } = await import("../spec-view/store");
const { useEditor } = await import("../editor/store");
const { useSearch } = await import("../search/store");
const { useUnsaved } = await import("../unsaved/store");

const here = import.meta.dirname;
const source = (file: string) => readFileSync(join(here, file), "utf8");
const ipcCalls = (text: string) => new Set([...text.matchAll(/\bcommands\.(\w+)/g)].map((m) => m[1]));

const instance = (id: number, branch: string) => ({ id, path: `/w/${branch}`, repoRoot: "/r", branch, kind: "checkout" as const, mtimeMs: 1, sameAsDefault: false, contentHash: "h", title: "ACME-142 — Tokens de serviço", status: null, issueUrl: null, progress: null });
const SPEC = { id: 1, folder: "acme-142-service-tokens", issueKey: "ACME-142", instances: [instance(10, "main"), instance(11, "feat/rotate")], defaultIndex: 0, versionsBadge: null };
const PROJECTS: ProjectSummary[] = [{ id: 1, key: "k", name: "acme_gateway", alias: null, preset: "sdd", suggestedPreset: null, gitWarning: null, specs: [SPEC] }];
const DETAIL = { spec: SPEC, instanceIndex: 0, tabs: ["spec.md", "design.md"], others: ["notes.md"], excluded: [], missingFiles: [], files: [] } as unknown as SpecDetail;
const FORMAT = { bom: false, eol: "lf", mixed: false, finalNewline: true } as const;

/** Everything the palette can list at once: specs, tabs, "outros", another copy, the modes and
 *  the save of an open editor. */
function fullState(): void {
  detail = DETAIL;
  usePalette.setState({ open: true, query: "", recent: [] });
  useWorkspace.setState({ projects: PROJECTS, selectedSpecId: 1, prefsOpen: false });
  useSpecView.setState({ specId: 1, detail: DETAIL, tab: "spec.md", chosen: {} });
  useEditor.setState({ buffer: { instanceId: 10, name: "spec.md", savedText: "a", base: "1-a", format: FORMAT, readOnly: false, locked: null }, mode: "edit", dirty: false, saving: false, getText: () => "a" });
  useUnsaved.setState({ pending: null });
  useSearch.setState({ open: false, text: "", results: null, terms: [], notice: null });
}

const flush = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  calls.length = 0;
  fullState();
});
afterEach(() => useContent.getState().clear());

describe("the palette only reads (FND-06)", () => {
  it("its code calls no backend command but `search`", () => {
    const files = readdirSync(here).filter((f) => /\.tsx?$/.test(f) && !/\.test\.tsx?$/.test(f));
    expect(files).toEqual(expect.arrayContaining(["Palette.tsx", "content.ts", "items.ts", "store.ts"]));
    const used = new Set(files.flatMap((f) => [...ipcCalls(source(f))]));
    expect([...used]).toEqual(["search"]);
    // Opening a snippet goes through the search's own path, whose only command is `search` too.
    expect([...ipcCalls(readFileSync(join(here, "../search/store.ts"), "utf8"))]).toEqual(["search"]);
  });

  it("no command it lists writes; the editor's own save is the one writer, and only when chosen", async () => {
    const ids = paletteItems().map((i) => i.id);
    // The state lists every kind of item.
    expect(ids).toEqual(expect.arrayContaining(["spec:k::acme-142-service-tokens", "tab:spec.md", "tab:design.md", "tab:others", "instance:/w/feat/rotate", "mode:read", "mode:edit", "mode:split", "save", "home", "search", "fullsearch", "theme", "prefs"]));
    for (const id of ids) {
      fullState();
      if (id === "save") useEditor.setState({ dirty: true });
      const item = paletteItems().find((i) => i.id === id);
      calls.length = 0;
      item?.run();
      await flush();
      await flush();
      const written = calls.filter((c) => WRITERS.includes(c));
      expect({ id, written }).toEqual({ id, written: id === "save" ? ["saveFile"] : [] });
      expect(useUnsaved.getState().pending).toBeNull();
    }
  });

  it("the content search and opening a snippet call `search` and nothing else", async () => {
    const hit = { instanceId: 11, file: "design.md", heading: "Rotação", line: 30, snippet: "\u0002token\u0003", branch: "feat/rotate" };
    searchAnswer = { truncated: false, terms: ["token"], groups: [{ specId: 1, folder: SPEC.folder, issueKey: "ACME-142", title: null, projectId: 1, project: "acme_gateway", hits: [hit] }] };
    useSpecView.setState({ specId: null, detail: null });
    useWorkspace.setState({ selectedSpecId: null });
    useContent.getState().request("token");
    useContent.getState().refresh();
    await flush();
    const group = searchAnswer.groups[0] as SearchResults["groups"][number];
    const check = await useSearch.getState().openHit(group, hit, { terms: ["token"] });
    await flush();
    expect(check).toEqual({ kind: "found", line: 30 });
    expect(useWorkspace.getState().selectedSpecId).toBe(1);
    expect(new Set(calls)).toEqual(new Set(["search"]));
  });

  it("the lists above cover every command of the bindings", () => {
    const bindings = readFileSync(join(here, "../../lib/ipc/bindings.ts"), "utf8");
    const all = [...bindings.matchAll(/^\t(\w+): \(.*__TAURI_INVOKE/gm)].map((m) => m[1]);
    expect(all.length).toBeGreaterThan(40);
    expect([...all].sort()).toEqual([...WRITERS, ...READERS].sort());
  });
});
