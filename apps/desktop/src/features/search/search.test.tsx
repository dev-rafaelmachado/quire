// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ProjectSummary, SearchResults } from "../../lib/ipc";

const search = vi.fn();
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => e,
  commands: { search: (...a: unknown[]) => search(...a), getSpec: async () => null },
  events: {},
}));

const { snippetParts } = await import("./Snippet");
const { findTerms } = await import("./highlight");
const { useSearch } = await import("./store");
const { SearchPanel } = await import("./SearchPanel");
const { useWorkspace } = await import("../workspace/store");
const { useSpecView } = await import("../spec-view/store");
const { useEditor } = await import("../editor/store");

const RESULTS: SearchResults = {
  truncated: false,
  terms: ["integracoes"],
  groups: [
    {
      specId: 6,
      folder: "acme-142-service-tokens",
      issueKey: "ACME-142",
      title: "ACME-142 — Tokens de serviço",
      projectId: 1,
      project: "acme_gateway",
      hits: [{ instanceId: 12, file: "spec.md", heading: "Problema", line: 14, snippet: "Usam \u0002integrações\u0003 <b>não</b>", branch: null }],
    },
  ],
};

/** The workspace knows spec 6 and its copy 12, where the result is. */
const PROJECTS: ProjectSummary[] = [
  {
    id: 1,
    key: "k",
    name: "acme_gateway",
    alias: null,
    preset: "sdd",
    suggestedPreset: null,
    gitWarning: null,
    specs: [
      {
        id: 6,
        folder: "acme-142-service-tokens",
        issueKey: "ACME-142",
        instances: [{ id: 12, path: "/p", repoRoot: "/r", branch: "main", kind: "checkout", mtimeMs: 1, sameAsDefault: true, contentHash: "h", title: "ACME-142 — Tokens de serviço", status: null, issueUrl: null, progress: null }],
        defaultIndex: 0,
        versionsBadge: null,
      },
    ],
  },
];

/** A promise resolved by hand, to answer requests out of order. */
function deferred<T>() {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}

const withHit = (line: number, extra: Partial<SearchResults["groups"][number]["hits"][number]>[] = []): SearchResults => {
  const group = RESULTS.groups[0] as SearchResults["groups"][number];
  const hit = group.hits[0] as SearchResults["groups"][number]["hits"][number];
  return { ...RESULTS, groups: [{ ...group, hits: [{ ...hit, line }, ...extra.map((e) => ({ ...hit, ...e }))] }] };
};

/** The section, at the same line, but only in copy `instanceId`. */
const onlyIn = (instanceId: number): SearchResults => {
  const { groups } = withHit(14);
  const group = groups[0] as SearchResults["groups"][number];
  return { ...RESULTS, groups: [{ ...group, hits: group.hits.map((h) => ({ ...h, instanceId })) }] };
};

beforeEach(() => {
  search.mockReset();
  useSearch.setState({ open: true, text: "", projectId: null, file: null, inSpec: false, results: null, loading: false, error: null, terms: [], notice: null });
  useWorkspace.setState({ projects: [], selectedSpecId: null, config: null });
  useSpecView.setState({ specId: null, detail: null, chosen: {}, requestedTab: null, pendingLine: null });
  useEditor.setState({ dirty: false, buffer: null });
});
afterEach(cleanup);

describe("search (SRC-03..06)", () => {
  it("turns markers into <mark> and keeps any HTML of the file as text", () => {
    expect(snippetParts("a \u0002b\u0003 c")).toEqual([
      { text: "a ", mark: false },
      { text: "b", mark: true },
      { text: " c", mark: false },
    ]);
    search.mockResolvedValue(RESULTS);
    useSearch.setState({ results: RESULTS, text: "integracoes" });
    const { container } = render(<SearchPanel />);
    expect(container.querySelector("mark")?.textContent).toBe("integrações");
    expect(container.querySelector("b")).toBeNull();
    expect(screen.getByText(/<b>não<\/b>/)).toBeTruthy();
  });

  it("does not say there is no result while the config could not be read (MSG-01)", () => {
    const config = { path: "/home/dev/.config/quire/config.toml", error: { code: "config_parse", message: "config.toml line 2, column 1: x" }, scanPaths: [], pollIntervalMs: 3000, projects: [], presets: [], theme: null, language: null, scanPathStatus: [], editable: false, rememberSeen: true, onOpen: "home" as const, recents: 8 };
    search.mockResolvedValue({ ...RESULTS, groups: [] });
    useWorkspace.setState({ config });
    useSearch.setState({ results: { ...RESULTS, groups: [] }, text: "integracoes" });
    render(<SearchPanel />);
    expect(screen.getByRole("status").textContent).toBe("Não deu para ler a configuração");
    act(() => useWorkspace.setState({ config: { ...config, error: null } }));
    expect(screen.getByRole("status").textContent).toBe("Nenhum resultado.");
  });

  it("finds the terms in the rendered text ignoring case and accents", () => {
    expect(findTerms("Integrações e INTEGRACOES", ["integracoes"])).toEqual([
      [0, 11],
      [14, 25],
    ]);
    expect(findTerms("nada aqui", ["xyz"])).toEqual([]);
  });

  it("searches with the filters after a pause in typing", async () => {
    search.mockResolvedValue(RESULTS);
    useSpecView.setState({ specId: 6 });
    useSearch.setState({ inSpec: true, file: "spec.md" });
    useSearch.getState().setText("integra");
    await waitFor(() => expect(search).toHaveBeenCalledWith({ text: "integra", projectId: null, file: "spec.md", specId: 6 }));
    expect(useSearch.getState().results).toEqual(RESULTS);
  });

  it("opening a result opens that copy, that tab and that section, checked first in that copy (FND-05, R4)", async () => {
    search.mockResolvedValue(RESULTS);
    useWorkspace.setState({ projects: PROJECTS });
    useSearch.setState({ results: RESULTS, text: "integracoes" });
    render(<SearchPanel />);
    fireEvent.click(screen.getByRole("button", { name: /Problema/ }));
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBe(6));
    expect(search).toHaveBeenCalledWith({ text: "integracoes", projectId: null, file: "spec.md", specId: 6 });
    expect(useSpecView.getState()).toMatchObject({ chosen: { 6: 12 }, requestedTab: "spec.md", pendingLine: 14 });
    expect(useSearch.getState()).toMatchObject({ open: false, terms: ["integracoes"] });
  });

  it("a section that moved in the same copy opens where it is now (FND-05, R4)", async () => {
    search.mockResolvedValue(withHit(20));
    useWorkspace.setState({ projects: PROJECTS });
    useSearch.setState({ results: RESULTS, text: "integracoes" });
    render(<SearchPanel />);
    fireEvent.click(screen.getByRole("button", { name: /Problema/ }));
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBe(6));
    expect(useSpecView.getState()).toMatchObject({ chosen: { 6: 12 }, pendingLine: 20 });
  });

  it.each([
    ["gone from the copy", () => ({ ...RESULTS, groups: [] }), "Esse trecho não está mais nesta cópia"],
    ["there twice now", () => withHit(20, [{ line: 40 }]), "Esse trecho agora aparece mais de uma vez nesta cópia"],
    // Never silently another copy: the same section in copy 99 does not count.
    ["only in another copy", () => onlyIn(99), "Esse trecho não está mais nesta cópia"],
  ])("a result %s opens nothing, says so and searches again (FND-05, R4)", async (_name, answer, text) => {
    search.mockResolvedValue(answer());
    useWorkspace.setState({ projects: PROJECTS });
    useSearch.setState({ results: RESULTS, text: "integracoes" });
    render(<SearchPanel />);
    fireEvent.click(screen.getByRole("button", { name: /Problema/ }));
    expect((await screen.findByRole("alert")).textContent).toContain(text);
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    expect(useSpecView.getState().chosen).toEqual({});
    expect(useSearch.getState().open).toBe(true);
    // The list is asked again for the same text and filters.
    await waitFor(() => expect(search).toHaveBeenLastCalledWith({ text: "integracoes", projectId: null, file: null, specId: null }));
  });

  it("only the answer for the current text and filters is shown, whatever order they come back in (FND-03)", async () => {
    const first = deferred<SearchResults>();
    const second = deferred<SearchResults>();
    search.mockResolvedValue(RESULTS);
    search.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    useSearch.getState().setText("token");
    await waitFor(() => expect(search).toHaveBeenCalledTimes(1));
    // The project filter changes while "token" is still on its way.
    useSearch.getState().setFilters({ projectId: 1 });
    await waitFor(() => expect(search).toHaveBeenCalledTimes(2));
    second.resolve(RESULTS);
    await waitFor(() => expect(useSearch.getState().results).toBe(RESULTS));
    first.resolve({ ...RESULTS, groups: [] });
    await new Promise((r) => setTimeout(r, 20));
    expect(useSearch.getState().results).toBe(RESULTS);
    // A new text drops the answer on its way at once, before its own pause ends.
    const third = deferred<SearchResults>();
    search.mockReturnValueOnce(third.promise);
    useSearch.getState().setText("tokens");
    await waitFor(() => expect(search).toHaveBeenCalledTimes(3));
    useSearch.getState().setText("integra");
    third.resolve({ ...RESULTS, groups: [] });
    await new Promise((r) => setTimeout(r, 20));
    expect(useSearch.getState().results).toBe(RESULTS);
  });
});
