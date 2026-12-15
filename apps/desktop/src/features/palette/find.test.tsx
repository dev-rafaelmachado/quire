// @vitest-environment jsdom
// B2, "Busca única na barra superior" (FND-01..FND-05): the top bar's field, the palette that
// finds specs, commands and the content, its states, and opening a snippet after R4.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ProjectSummary, SearchResults, SpecSummary } from "../../lib/ipc";

const search = vi.fn();
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => e,
  commands: { search: (...a: unknown[]) => search(...a), getSpec: async () => null },
  events: {},
}));

const { Palette, usePaletteShortcut } = await import("./Palette");
const { CONTENT_MIN, contentTerm, useContent, setContentSource } = await import("./content");
const { usePalette } = await import("./store");
const { useWorkspace } = await import("../workspace/store");
const { useEditor } = await import("../editor/store");
const { useSearch } = await import("../search/store");
const { useSpecView } = await import("../spec-view/store");
const { TopBar } = await import("../../app/TopBar");
const { L2 } = await import("../../app/columns");
const { TooltipLayer } = await import("../../ui");
const { tipOf } = await import("../../ui/tooltip.testing");

const spec = (id: number, folder: string, key: string, title: string, instances: number[]): SpecSummary => ({
  id,
  folder,
  issueKey: key,
  instances: instances.map((i, n) => ({ id: i, path: `/p${n}`, repoRoot: "/r", branch: n === 0 ? "main" : `feat/${n}`, kind: "checkout" as const, mtimeMs: 1, sameAsDefault: n === 0, contentHash: "h", title: `${key} — ${title}`, status: null, issueUrl: null, progress: null })),
  defaultIndex: 0,
  versionsBadge: null,
});
const PROJECTS: ProjectSummary[] = [
  {
    id: 1,
    key: "k",
    name: "acme_gateway",
    alias: null,
    preset: "sdd",
    suggestedPreset: null,
    gitWarning: null,
    specs: [spec(1, "acme-142-service-tokens", "ACME-142", "Tokens de serviço", [10, 11]), spec(2, "acme-170-rate-limit", "ACME-170", "Limite de taxa por cliente", [20])],
  },
];

type Group = SearchResults["groups"][number];
type Hit = Group["hits"][number];
const hit = (over: Partial<Hit> = {}): Hit => ({ instanceId: 11, file: "design.md", heading: "Rotação do token", line: 30, snippet: "girar o \u0002token\u0003 a cada 24 h", branch: "feat/1", ...over });
const group = (over: Partial<Group> = {}): Group => ({ specId: 1, folder: "acme-142-service-tokens", issueKey: "ACME-142", title: "ACME-142 — Tokens de serviço", projectId: 1, project: "acme_gateway", hits: [hit()], ...over });
const answer = (groups: Group[], terms = ["token"]): SearchResults => ({ truncated: false, terms, groups });
const EMPTY = answer([]);
const TOKEN = answer([group(), group({ specId: 2, folder: "acme-170-rate-limit", issueKey: "ACME-170", title: null, hits: [hit({ instanceId: 20, file: "spec.md", heading: "Escopo", line: 8, snippet: "por \u0002token\u0003 de cliente", branch: null })] })]);

/** A promise resolved by hand, to answer requests out of order. */
function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

/** The content searches (all projects, no filter), apart from the checks before opening. */
const contentCalls = () => search.mock.calls.filter(([a]) => (a as { specId: number | null }).specId === null);

function Harness({ withTopBar = false }: { withTopBar?: boolean }) {
  usePaletteShortcut();
  return (
    <>
      {withTopBar ? (
        <header className="@container">
          <TopBar onFind={() => usePalette.getState().setOpen(true)} />
        </header>
      ) : null}
      <Palette />
      <TooltipLayer />
    </>
  );
}

const field = () => screen.getByRole("combobox", { name: "Comando, spec ou / para buscar no conteúdo" });
const type = (text: string) => fireEvent.change(field(), { target: { value: text } });
const footer = () => (screen.getByRole("status").textContent ?? "").trim();

beforeEach(() => {
  search.mockReset();
  search.mockResolvedValue(EMPTY);
  setContentSource(null);
  useContent.getState().clear();
  usePalette.setState({ open: false, query: "", recent: [] });
  useWorkspace.setState({ projects: PROJECTS, selectedSpecId: null, prefsOpen: false, scan: null, config: null });
  useEditor.setState({ dirty: false, buffer: null, mode: "read" });
  useSearch.setState({ open: false, text: "", results: null, terms: [], notice: null });
  useSpecView.setState({ specId: null, detail: null, chosen: {}, requestedTab: null, pendingLine: null });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("the top bar's search field (FND-01)", () => {
  it("is a named button with the app's tooltip and Ctrl+K, and opens the palette", () => {
    render(<Harness withTopBar />);
    const button = screen.getByRole("button", { name: "Buscar spec ou texto" });
    expect(button.textContent).toContain("Buscar spec ou texto…");
    expect(button.textContent).toContain("Ctrl K");
    expect(button.getAttribute("aria-keyshortcuts")).toBe("Control+K");
    expect(button.getAttribute("aria-haspopup")).toBe("dialog");
    // The app's tooltip, never the native `title` (tipOf checks it is absent).
    expect(tipOf(button)).toBe("Buscar spec ou texto (Ctrl+K)");
    fireEvent.click(button);
    expect(screen.getByRole("dialog", { name: "Paleta de comandos" })).toBeTruthy();
    expect(document.activeElement).toBe(field());
    // Esc gives the focus back to the field.
    fireEvent.keyDown(field(), { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(button);
  });

  it("below L2 of the header's own width it is an icon, still named; the shortcut shows from 1100 px (T23)", () => {
    render(<Harness withTopBar />);
    const button = screen.getByRole("button", { name: "Buscar spec ou texto" });
    const classes = (el: Element) => el.getAttribute("class")?.split(" ") ?? [];
    // Container queries: the header is the container (`@container` in Shell), so 150% zoom at
    // 960 px (640 px CSS) is narrow, whatever the window's device width.
    expect(L2).toBe(800);
    expect(button.closest(".\\@container")).not.toBeNull();
    expect(classes(button)).toEqual(expect.arrayContaining(["@max-[800px]:w-7", "@max-[800px]:px-0", "@max-[800px]:border-transparent"]));
    expect(classes(button.querySelector("[data-find-text]") as Element)).toContain("@max-[800px]:hidden");
    expect(classes(button.querySelector("[data-find-keys]") as Element)).toEqual(expect.arrayContaining(["hidden", "@[1100px]:inline", "@max-[800px]:hidden"]));
    // The name does not depend on the text shown.
    expect(button.getAttribute("aria-label")).toBe("Buscar spec ou texto");
    expect(button.querySelector("svg")?.getAttribute("aria-hidden")).toBe("true");
  });

  it("Ctrl+K with the focus on nothing gives it to the field when the palette closes", () => {
    render(<Harness withTopBar />);
    (document.activeElement as HTMLElement | null)?.blur();
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    fireEvent.keyDown(field(), { key: "Escape" });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Buscar spec ou texto" }));
  });
});

describe("specs, commands and snippets in one list (FND-02)", () => {
  it(`waits for ${CONTENT_MIN} letters, or "/", before searching the content`, () => {
    expect(CONTENT_MIN).toBe(3);
    expect(contentTerm("to")).toBeNull();
    expect(contentTerm("tok")).toBe("tok");
    expect(contentTerm(" t-o ")).toBeNull();
    expect(contentTerm("/")).toBe("");
    expect(contentTerm("/t")).toBe("t");
    expect(contentTerm("açã")).toBe("açã");
  });

  it("N−1 letters: specs and commands only, no content search", async () => {
    vi.useFakeTimers();
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type("ac");
    act(() => vi.advanceTimersByTime(500));
    expect(search).not.toHaveBeenCalled();
    expect(screen.getByRole("listbox", { name: "Specs e comandos" })).toBeTruthy();
    expect(footer()).toBe("Digite 3 letras, ou / antes, para buscar também no conteúdo.");
  });

  it("N letters: the matching specs and commands first, then snippets grouped by spec", async () => {
    search.mockResolvedValue(TOKEN);
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type("tok");
    await waitFor(() => expect(search).toHaveBeenCalledWith({ text: "tok", projectId: null, file: null, specId: null }));
    const list = screen.getByRole("listbox", { name: "Specs, comandos e trechos" });
    const first = await within(list).findByRole("group", { name: "ACME-142 · Tokens de serviço · acme_gateway" });
    const groups = within(list).getAllByRole("group");
    expect(groups.map((g) => g.getAttribute("aria-label"))).toEqual(["Specs e comandos", "ACME-142 · Tokens de serviço · acme_gateway", "ACME-170 · Limite de taxa por cliente · acme_gateway"]);
    // The spec ACME-142 ("Tokens…") is found by name above its own snippets.
    expect(within(groups[0] as HTMLElement).getAllByRole("option")[0]?.textContent).toContain("ACME-142");
    const snippet = within(first).getByRole("option");
    expect(snippet.textContent).toContain("design.md · Rotação do token");
    expect(snippet.textContent).toContain("feat/1");
    expect(snippet.querySelector("mark")?.textContent).toBe("token");
    // One flow: the arrows go from the items into the snippets.
    const options = within(list).getAllByRole("option");
    expect(options.map((o) => o.id)).toEqual(options.map((_, i) => `palette-opt-${i}`));
  });

  it('"/" searches the content from the first letter, snippets only', async () => {
    search.mockResolvedValue(TOKEN);
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type("/t");
    await waitFor(() => expect(search).toHaveBeenCalledWith({ text: "t", projectId: null, file: null, specId: null }));
    const list = screen.getByRole("listbox", { name: "Resultados da busca" });
    await within(list).findByRole("group", { name: /^ACME-142/ });
    expect(within(list).queryByRole("group", { name: "Specs e comandos" })).toBeNull();
  });

  it("the full-screen search stays one command away, with its shortcut (Ctrl+Shift+F)", async () => {
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type("tela cheia");
    const option = screen.getAllByRole("option")[0] as HTMLElement;
    expect(option.textContent).toContain("Abrir a busca em tela cheia");
    expect(option.textContent).toContain("Ctrl+Shift+F");
    fireEvent.keyDown(field(), { key: "Enter" });
    await waitFor(() => expect(useSearch.getState().open).toBe(true));
    expect(usePalette.getState().open).toBe(false);
    // The palette left the full-screen search's text and filters alone.
    expect(useSearch.getState().text).toBe("");
  });
});

describe("only the current query fills the list (FND-03)", () => {
  it("a fast change of term: the older answer, back last, is dropped", async () => {
    const tok = deferred<SearchResults>();
    const rate = deferred<SearchResults>();
    search.mockImplementation(({ text }: { text: string }) => (text === "token" ? tok.promise : rate.promise));
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type("token");
    await waitFor(() => expect(contentCalls()).toHaveLength(1));
    type("rate");
    await waitFor(() => expect(contentCalls()).toHaveLength(2));
    await act(async () => rate.resolve(answer([group({ specId: 2, folder: "acme-170-rate-limit", issueKey: "ACME-170", hits: [hit({ instanceId: 20, file: "spec.md", heading: "Limite" })] })], ["rate"])));
    await screen.findByRole("group", { name: /^ACME-170/ });
    await act(async () => tok.resolve(TOKEN));
    expect(screen.queryByRole("group", { name: /^ACME-142 ·/ })).toBeNull();
    expect(useContent.getState().term).toBe("rate");
  });

  it("an answer still on its way when the term changes is dropped at once, before the next pause ends", async () => {
    const tok = deferred<SearchResults>();
    search.mockReturnValueOnce(tok.promise);
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type("token");
    await waitFor(() => expect(contentCalls()).toHaveLength(1));
    type("tokens");
    await act(async () => tok.resolve(TOKEN));
    expect(useContent.getState().results).toBeNull();
    expect(screen.queryByRole("group", { name: /^ACME-142 ·/ })).toBeNull();
  });

  it("the projects change: the same term again, and the answer for the old index is dropped", async () => {
    const before = deferred<SearchResults>();
    const after = deferred<SearchResults>();
    search.mockReturnValueOnce(before.promise).mockReturnValueOnce(after.promise);
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type("token");
    await waitFor(() => expect(contentCalls()).toHaveLength(1));
    // A project removed (or a scan that changed the index) while "token" is on its way.
    act(() => useWorkspace.setState({ projects: [{ ...(PROJECTS[0] as ProjectSummary), specs: [spec(2, "acme-170-rate-limit", "ACME-170", "Limite de taxa por cliente", [20])] }] }));
    await waitFor(() => expect(contentCalls()).toHaveLength(2));
    expect(contentCalls()[1]?.[0]).toEqual({ text: "token", projectId: null, file: null, specId: null });
    await act(async () => after.resolve(answer([group({ specId: 2, folder: "acme-170-rate-limit", issueKey: "ACME-170", hits: [hit({ instanceId: 20 })] })])));
    await screen.findByRole("group", { name: /^ACME-170/ });
    await act(async () => before.resolve(TOKEN));
    expect(screen.queryByRole("group", { name: /^ACME-142 ·/ })).toBeNull();
  });

  it("closing the palette drops what was on its way", async () => {
    const tok = deferred<SearchResults>();
    search.mockReturnValueOnce(tok.promise);
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type("token");
    await waitFor(() => expect(contentCalls()).toHaveLength(1));
    act(() => usePalette.getState().setOpen(false));
    await act(async () => tok.resolve(TOKEN));
    expect(useContent.getState()).toMatchObject({ term: "", results: null, loading: false });
  });
});

describe("states of the list (FND-04)", () => {
  it("index updating: says so and shows what is already there", async () => {
    search.mockResolvedValue(TOKEN);
    useWorkspace.setState({ scan: { phase: "indexing", found: 12, processed: 5, total: 12, errors: [], message: null, code: null } });
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type("token");
    await screen.findByRole("group", { name: /^ACME-142 ·/ });
    expect(footer()).toContain("Índice atualizando… mostrando o que já foi lido.");
    // The scan ends: the note goes and the list is asked again.
    act(() => useWorkspace.setState({ scan: { phase: "done", found: 12, processed: 12, total: 12, errors: [], message: null, code: null }, projects: [...PROJECTS] }));
    expect(footer()).not.toContain("Índice atualizando");
    await waitFor(() => expect(contentCalls()).toHaveLength(2));
  });

  it("nothing found: says so with a way out", async () => {
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type("/xyzzy");
    await waitFor(() => expect(footer()).toBe("Nada encontrado. Confira a grafia, use menos palavras ou abra a busca em tela cheia (Ctrl+Shift+F)."));
    expect(screen.queryAllByRole("option")).toHaveLength(0);
  });

  it.each(["/xyzzy", "tema"])("a config that was not read: '%s' does not say there is nothing (MSG-01)", async (query) => {
    const config = { path: "/home/dev/.config/quire/config.toml", error: { code: "config_parse", message: "config.toml line 2, column 1: x" }, scanPaths: [], pollIntervalMs: 3000, projects: [], presets: [], theme: null, language: null, scanPathStatus: [], editable: false, rememberSeen: true, onOpen: "home" as const, recents: 8 };
    useWorkspace.setState({ projects: [], config });
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type(query);
    await waitFor(() => expect(useContent.getState().results).not.toBeNull());
    expect(footer()).toBe("Não deu para ler a configuração");
    act(() => useWorkspace.setState({ config: { ...config, error: null } }));
    await waitFor(() => expect(footer()).toMatch(/^(Nada encontrado|Nenhum trecho)/));
  });

  it("specs found but no snippet: the items stay and the line says the content has none", async () => {
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type("acme");
    await waitFor(() => expect(footer()).toBe("Nenhum trecho do conteúdo tem esse texto."));
    expect(screen.getAllByRole("option").length).toBeGreaterThan(0);
  });

  it("an error: the message and 'Tentar de novo', which searches again", async () => {
    search.mockRejectedValueOnce({ code: "index_busy", message: "index busy: database is locked" }).mockResolvedValueOnce(TOKEN);
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type("token");
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("A busca no conteúdo falhou:");
    expect(alert.textContent).toContain("o índice está ocupado por outra operação");
    // The specs and commands that match are still there.
    expect(screen.getAllByRole("option").length).toBeGreaterThan(0);
    fireEvent.click(within(alert).getByRole("button", { name: "Tentar de novo" }));
    await screen.findByRole("group", { name: /^ACME-142 ·/ });
    expect(screen.queryByRole("alert")).toBeNull();
    expect(contentCalls()).toHaveLength(2);
  });

  it("while the first answer is on its way it says it is searching", async () => {
    setContentSource({ search: () => new Promise(() => undefined) });
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type("/token");
    await waitFor(() => expect(footer()).toBe("Buscando no conteúdo…"));
  });
});

describe("Enter on a snippet: R4 in that copy, then that copy and section (FND-05)", () => {
  const open = async () => {
    search.mockResolvedValue(TOKEN);
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    type("/token");
    const snippet = await screen.findByRole("option", { name: /design\.md · Rotação do token/ });
    fireEvent.mouseEnter(snippet);
    return snippet;
  };

  it("found where it was: opens copy 11 (not the default), design.md, line 30", async () => {
    await open();
    fireEvent.keyDown(field(), { key: "Enter" });
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBe(1));
    // The check went through the search's own path, in that spec and file.
    expect(search).toHaveBeenCalledWith({ text: "token", projectId: null, file: "design.md", specId: 1 });
    expect(useSpecView.getState()).toMatchObject({ chosen: { 1: 11 }, requestedTab: "design.md", pendingLine: 30 });
    expect(useSearch.getState()).toMatchObject({ open: false, terms: ["token"], text: "" });
    expect(usePalette.getState().open).toBe(false);
  });

  it("moved inside the same copy: opens at the new line", async () => {
    await open();
    search.mockResolvedValue(answer([group({ hits: [hit({ line: 44 })] })]));
    fireEvent.keyDown(field(), { key: "Enter" });
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBe(1));
    expect(useSpecView.getState()).toMatchObject({ chosen: { 1: 11 }, pendingLine: 44 });
  });

  it.each([
    ["gone from that copy (only in the default one now)", () => answer([group({ hits: [hit({ instanceId: 10 })] })]), "Esse trecho não está mais nesta cópia"],
    ["there twice", () => answer([group({ hits: [hit({ line: 40 }), hit({ line: 60 })] })]), "Esse trecho agora aparece mais de uma vez nesta cópia"],
  ])("%s: opens nothing, says why and lists again", async (_name, now, text) => {
    await open();
    search.mockResolvedValue(now());
    const before = contentCalls().length;
    fireEvent.keyDown(field(), { key: "Enter" });
    expect((await screen.findByRole("alert")).textContent).toContain(text);
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    expect(useSpecView.getState().chosen).toEqual({});
    expect(usePalette.getState().open).toBe(true);
    await waitFor(() => expect(contentCalls().length).toBe(before + 1));
  });

  it("the spec left the workspace: nothing opens, without even asking the index", async () => {
    await open();
    const before = search.mock.calls.length;
    act(() => useWorkspace.setState({ projects: [{ ...(PROJECTS[0] as ProjectSummary), specs: [] }] }));
    fireEvent.keyDown(field(), { key: "Enter" });
    expect((await screen.findByRole("alert")).textContent).toContain("Esse trecho não está mais nesta cópia");
    expect(search.mock.calls.slice(before).every(([a]) => (a as { specId: number | null }).specId === null)).toBe(true);
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
  });

  it("the check fails: nothing opens and the error is named", async () => {
    await open();
    search.mockRejectedValueOnce({ code: "index_busy", message: "index busy: database is locked" });
    fireEvent.keyDown(field(), { key: "Enter" });
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Não deu para conferir o trecho antes de abrir");
    expect(alert.textContent).toContain("o índice está ocupado por outra operação");
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
  });
});
