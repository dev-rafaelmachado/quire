// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LintReport, SpecDetail, SpecStatus } from "../../lib/ipc";

type Pending = { id: number; resolve: (s: SpecStatus) => void; reject: (e: unknown) => void };
let pending: Pending[] = [];
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: {
    getSpecStatus: (id: number) => new Promise<SpecStatus>((resolve, reject) => pending.push({ id, resolve, reject })),
    openExternal: async () => null,
  },
}));

const { StatusStrip, ITEM, NEXT_ITEM, FIT_ITEM, FIT_TEXT, FIT_WORD, NEXT_TITLE, NEXT_TITLE_TEXT, shortHead } = await import("./StatusStrip");
const { SpecHeader } = await import("./SpecHeader");
const { useSpecStatus } = await import("./store");
const { useProblems } = await import("../problems/store");
const { useSpecView } = await import("../spec-view/store");
const { useTasks } = await import("../tasks-view/store");
const { useExport } = await import("../export/store");
const { useSeen } = await import("../seen/store");
const { tipOf } = await import("../../ui/tooltip.testing");

const HEAD = "0f3c2a9e5b7d41c8a6e2f90b1d3c5e7a9b0c2d4e";

function read(over: Partial<SpecStatus> = {}): SpecStatus {
  return {
    tasks: { kind: "read", done: 7, total: 8, next: { id: "T8", title: "Medir o limite por cliente", line: 40 } },
    gate: { kind: "read", runs: 3, last: { line: 3, outcome: "failed", ts: "2026-11-30T10:00:00Z", level: "bill", head: HEAD, cmd: "cargo test", status: "fail" } },
    ...over,
  };
}

function lint(errors: number, warnings: number): LintReport {
  return { problems: [], warnings: [], files: [], errorCount: errors, warningCount: warnings };
}

function detail(over: Partial<SpecDetail> = {}): SpecDetail {
  return {
    project: { id: 1, name: "acme_gateway", displayName: "acme_gateway", preset: "sdd", issueUrlBase: "https://tracker.example/browse/" },
    spec: {
      id: 1,
      folder: "acme-170-rate-limit",
      issueKey: "ACME-170",
      instances: [
        {
          id: 9,
          path: "/ext/acme-170/acme_gateway/.specs/features/acme-170-rate-limit",
          repoRoot: "/ext/acme-170/acme_gateway",
          branch: "feat/acme-170-rate-limit",
          kind: "worktree",
          mtimeMs: 1,
          sameAsDefault: true,
          contentHash: "h",
          title: null,
          status: null,
          issueUrl: null,
          progress: [7, 8],
        },
      ],
      defaultIndex: 0,
      versionsBadge: null,
    },
    instanceIndex: 0,
    files: [],
    tabs: ["spec.md", "tasks.md", "gates.jsonl"],
    others: [],
    excluded: [],
    header: [{ key: "Status", value: "Em andamento", text: "Em andamento", url: null, line: 3 }],
    headerFiles: ["spec.md"],
    missingFiles: [],
    statusTone: "active",
    blockers: { kind: "unknown" },
    ...over,
  } as SpecDetail;
}

/** The strip of copy 9, with what each store holds. */
function show(status: SpecStatus | null, report: LintReport | null, lintError: { code: string; message: string } | null = null) {
  useSpecStatus.setState({ instanceId: 9, status, error: null });
  useProblems.setState({ instanceId: 9, report, error: lintError });
  return render(<StatusStrip instanceId={9} tabs={["spec.md", "tasks.md", "gates.jsonl"]} />);
}

const strip = () => screen.getByRole("group", { name: "Estado da spec" });
const items = () => [...strip().querySelectorAll<HTMLElement>("[data-status-item]")];

beforeEach(() => {
  pending = [];
  useSpecStatus.setState({ instanceId: null, status: null, error: null, metaChoice: null });
  useProblems.setState({ instanceId: null, report: null, error: null, open: false });
});
afterEach(cleanup);

describe("status strip", () => {
  it("shows progress, the next task (R1), the last gate (R2) and the problems, each leading to its place (BAR-01)", async () => {
    const selectTab = vi.fn(async (_tab: string) => undefined);
    useSpecView.setState({ selectTab });
    show(read(), lint(1, 2));
    expect(items().map((i) => i.dataset["statusItem"])).toEqual(["progress", "next", "gate", "problems"]);
    expect(strip().textContent).toContain("7/8 tarefas");
    expect(strip().textContent).toContain("Próxima T8Medir o limite por cliente");
    expect(strip().textContent).toContain("Último gate");
    expect(strip().textContent).toContain("falho");
    // The counts are split at their numbers, the spaces being margins (T23): "1 erro", "2 avisos".
    expect(strip().querySelector("[data-status-item=problems]")!.textContent).toBe("1erro2avisos");

    fireEvent.click(screen.getByRole("button", { name: "Próxima tarefa: T8, Medir o limite por cliente. Abrir no tasks.md" }));
    await waitFor(() => expect(useTasks.getState().selected).toBe("T8"));
    expect(selectTab).toHaveBeenLastCalledWith("tasks.md");

    fireEvent.click(screen.getByRole("button", { name: /^Último gate: falho .* Abrir o gates.jsonl$/ }));
    await waitFor(() => expect(selectTab).toHaveBeenLastCalledWith("gates.jsonl"));

    fireEvent.click(screen.getByRole("button", { name: "1 erro e 2 avisos de estrutura. Abrir o painel de problemas" }));
    expect(useProblems.getState().open).toBe(true);
  });

  it("shows the next task's title after its code, cut with an ellipsis and whole in the tooltip (BAR-01, BAR-06)", () => {
    const long = "Medir o limite por cliente e por rota, com janela deslizante e alerta no painel";
    show(read({ tasks: { kind: "read", done: 7, total: 8, next: { id: "T8", title: long, line: 40 } } }), lint(0, 0));
    const next = screen.getByRole("button", { name: `Próxima tarefa: T8, ${long}. Abrir no tasks.md` });
    expect(next.textContent).toBe(`Próxima T8${long}`);
    expect(within(next).getByText("Próxima T8").className).toContain("flex-none");
    // The title is what shrinks: it truncates, may shrink to nothing and never grows past a cap.
    const title = within(next).getByText(long);
    expect(title.className).toBe(NEXT_TITLE_TEXT);
    expect(NEXT_TITLE_TEXT).toContain("truncate");
    expect(NEXT_TITLE_TEXT).toMatch(/max-w-\[\d+ch\]/);
    expect(title.parentElement!.className).toBe(NEXT_TITLE);
    expect(tipOf(next)).toBe(`T8: ${long}`);
    // The item keeps the fixed height of the others.
    expect(next.closest("[data-status-item=next]")!.className).toBe(NEXT_ITEM);
    expect(NEXT_ITEM).toContain("h-6");
  });

  // jsdom has no layout: these two pin the CSS that makes the browser do it (measured in the app,
  // WebKitGTK, at 960x700 in 100%, 150% and 200%: rodada2/README.md of the T16 review).
  it("lets the next task's title give way before any item wraps (T16 review, round 2)", () => {
    const long = "Medir o limite por cliente no acme_gateway";
    show(read({ tasks: { kind: "read", done: 5, total: 9, next: { id: "T6", title: long, line: 40 } } }), lint(1, 2));
    const item = strip().querySelector<HTMLElement>("[data-status-item=next]")!;
    const classes = item.className.split(" ");
    // The line breaks on the item's width without the title: `basis-0` and no `min-w-0`, so its
    // floor is its min-content ("Próxima T6", which never breaks)...
    expect(classes).toContain("basis-0");
    expect(classes).not.toContain("min-w-0");
    expect(within(item).getByText("Próxima T6").className.split(" ")).toEqual(expect.arrayContaining(["flex-none", "whitespace-nowrap"]));
    // ...where the title counts for nothing: its box is a grid column of minmax(0, max-content).
    const box = item.querySelector<HTMLElement>("[data-next-title]")!;
    expect(box.className.split(" ")).toEqual(expect.arrayContaining(["grid", "min-w-0", "grid-cols-[minmax(0,max-content)]"]));
    // Then the item takes what is left of the line, up to its natural width (title included).
    // The gate and the problems grow too, but a thousand times faster, so the free space goes to
    // them first and the title is what gives way first (T23); the progress never grows.
    expect(classes).toEqual(expect.arrayContaining(["grow", "max-w-[max-content]"]));
    const [progress, gate, problems] = items().filter((i) => i !== item);
    expect(progress!.className).toBe(ITEM);
    expect(progress!.className).toContain("flex-none");
    for (const other of [gate, problems]) {
      expect(other!.className).toBe(FIT_ITEM);
      expect(other!.className.split(" ")).toEqual(expect.arrayContaining(["grow-[1000]", "basis-0", "max-w-[max-content]"]));
    }
    // Hidden or cut, the title stays whole in the tooltip and in the accessible name.
    const button = within(item).getByRole("button", { name: `Próxima tarefa: T6, ${long}. Abrir no tasks.md` });
    expect(tipOf(button)).toBe(`T6: ${long}`);
    // The skeleton of the item follows the same rule, so it wraps like the item does (BAR-03).
    cleanup();
    show(null, null);
    const skeleton = strip().querySelector<HTMLElement>("[data-status-item=next]")!;
    expect(skeleton.className).toBe(NEXT_ITEM);
    expect(skeleton.querySelector("[data-next-title]")!.className).toBe(NEXT_TITLE);
  });

  it("wraps the items only when they do not fit even without the title (T16 review, round 2)", () => {
    show(read(), lint(1, 2));
    // The strip wraps whole items (BAR-06)...
    expect(strip().className.split(" ")).toEqual(expect.arrayContaining(["flex", "flex-wrap"]));
    const [progress, next, gate, problems] = items();
    // ...and the line-breaking width of "next" is its floor, not its natural width: a long title
    // never sends an item to the next line. "Próxima T8" and the progress stay whole.
    expect(next!.className).toContain("basis-0");
    expect(progress!.className).toContain("flex-none");
    expect(within(next!).getByText("Próxima T8").className).toContain("flex-none");
    // The gate and the problems break the line on a small floor too (`basis-0` and their
    // min-content), so with "···" the strip keeps one line down to about 400 px (T23)...
    for (const item of [gate, problems]) {
      expect(item!.className.split(" ")).toEqual(expect.arrayContaining(["basis-0", "grow-[1000]", "max-w-[max-content]"]));
      expect(item!.className).not.toMatch(/flex-none|min-w-/);
    }
    // ...where their texts count for little: the gate's text sits in a box of minmax(0,
    // max-content) held at `min-w-8` (three letters and the ellipsis), cut with an ellipsis.
    expect(FIT_TEXT.split(" ")).toEqual(expect.arrayContaining(["grid", "min-w-8", "grid-cols-[minmax(0,max-content)]", "overflow-hidden"]));
    const gateText = within(gate!).getByText("Último gate", { exact: false });
    expect(gateText.className).toContain("truncate");
    expect(gateText.parentElement!.className).toBe(FIT_TEXT);
    // The counts keep their numbers whole; the words after them may go entirely (`min-w-0`).
    expect(FIT_WORD.split(" ")).toEqual(expect.arrayContaining(["grid", "min-w-0", "grid-cols-[minmax(0,max-content)]", "overflow-hidden"]));
    for (const [n, word] of [["1", "erro"], ["2", "avisos"]] as const) {
      expect(within(problems!).getByText(n).className).toContain("flex-none");
      const text = within(problems!).getByText(word);
      expect(text.className).toContain("truncate");
      expect(text.parentElement!.className.split(" ")).toEqual(expect.arrayContaining([...FIT_WORD.split(" "), "ml-1"]));
    }
    // The skeletons have the same boxes, so the strip wraps alike before and after they load.
    cleanup();
    show(null, null);
    for (const item of ["gate", "problems"]) {
      const skeleton = strip().querySelector<HTMLElement>(`[data-status-item=${item}]`)!;
      expect(skeleton.className).toBe(FIT_ITEM);
      expect(skeleton.querySelector(`[class="${FIT_TEXT}"]`)).toBeTruthy();
    }
    // Wrapped or not, every item keeps the 24 px box (BAR-03).
    for (const item of items()) expect(item.className).toContain("h-6");
  });

  it("says in plain words that the project has no progress to show, never the preset's jargon (BAR-01)", async () => {
    const selectTab = vi.fn(async (_tab: string) => undefined);
    useSpecView.setState({ selectTab });
    show(read({ tasks: { kind: "notApplicable" } }), lint(0, 0));
    expect(items().map((i) => i.dataset["statusItem"])).toEqual(["progress", "gate", "problems"]);
    const progress = screen.getByRole("button", { name: "progresso indisponível neste projeto" });
    expect(progress.textContent).toBe("progresso indisponível neste projeto");
    expect(tipOf(progress)).toBe("Neste projeto o tasks.md é texto livre: o Quire não conta as tarefas nem aponta a próxima.");
    expect(strip().textContent).not.toMatch(/fases|preset/);
    expect(tipOf(progress)).not.toMatch(/fases|preset/);
    fireEvent.click(progress);
    await waitFor(() => expect(selectTab).toHaveBeenLastCalledWith("tasks.md"));
  });

  it("says concluído when nothing is pending, with an icon and a word (BAR-01)", () => {
    show(read({ tasks: { kind: "read", done: 8, total: 8, next: null } }), lint(0, 0));
    const done = screen.getByRole("button", { name: "Todas as tarefas concluídas. Abrir o tasks.md" });
    expect(done.textContent).toBe("concluído");
    expect(done.querySelector("svg")).not.toBeNull();
    expect(screen.getByRole("button", { name: /Nenhum problema de estrutura/ }).textContent).toBe("sem problemas");
  });

  it("drops an answer for the copy left behind (BAR-02)", async () => {
    const { load } = useSpecStatus.getState();
    void load(9);
    void load(12);
    expect(pending.map((p) => p.id)).toEqual([9, 12]);
    // The old copy answers last: ignored.
    await act(async () => pending[1]!.resolve(read({ tasks: { kind: "missing" } })));
    await act(async () => pending[0]!.resolve(read()));
    expect(useSpecStatus.getState().instanceId).toBe(12);
    expect(useSpecStatus.getState().status?.tasks.kind).toBe("missing");
    // The old copy answers first: still ignored, the new one keeps its skeletons until it answers.
    void load(9);
    void load(12);
    await act(async () => pending[2]!.resolve(read()));
    expect(useSpecStatus.getState()).toMatchObject({ instanceId: 12, status: null, error: null });
    await act(async () => pending[3]!.resolve(read({ gate: { kind: "missing" } })));
    expect(useSpecStatus.getState().status?.gate.kind).toBe("missing");
    // A failure of the old copy does not land on the new one either.
    void load(9);
    void load(30);
    await act(async () => pending[5]!.reject({ code: "instance_gone", message: "" }));
    await act(async () => pending[4]!.reject({ code: "io", message: "" }));
    expect(useSpecStatus.getState()).toMatchObject({ instanceId: 30, status: null, error: { code: "instance_gone" } });
    // A reload of the same copy keeps what is shown until the answer, then replaces it.
    await act(async () => {
      void load(30);
      pending[6]!.resolve(read());
    });
    expect(useSpecStatus.getState()).toMatchObject({ instanceId: 30, error: null, status: { tasks: { kind: "read" } } });
  });

  it("gives each item its own skeleton and the same box loaded or not (BAR-03)", () => {
    const view = show(null, null);
    expect(strip().getAttribute("aria-busy")).toBe("true");
    const loading = items();
    expect(loading.map((i) => i.dataset["statusItem"])).toEqual(["progress", "next", "gate", "problems"]);
    const box = (i: HTMLElement) => ({ next: NEXT_ITEM, gate: FIT_ITEM, problems: FIT_ITEM })[i.dataset["statusItem"] ?? ""] ?? ITEM;
    expect(loading.every((i) => i.hasAttribute("data-loading") && i.className === box(i))).toBe(true);
    const boxBefore = strip().className;
    // Only the lint is still on its way: the other items are there, the problems keep a skeleton.
    act(() => useSpecStatus.setState({ status: read() }));
    expect(items().filter((i) => i.hasAttribute("data-loading")).map((i) => i.dataset["statusItem"])).toEqual(["problems"]);
    act(() => useProblems.setState({ report: lint(0, 1) }));
    const loaded = items();
    expect(loaded.map((i) => i.dataset["statusItem"])).toEqual(["progress", "next", "gate", "problems"]);
    expect(loaded.every((i) => !i.hasAttribute("data-loading") && i.className === box(i))).toBe(true);
    expect(strip().className).toBe(boxBefore);
    expect(strip().hasAttribute("aria-busy")).toBe(false);
    // The item box has a fixed height; what is inside never sets it.
    expect(ITEM).toContain("h-6");
    view.unmount();
  });

  it("says what failed in each item while the others keep working (BAR-04)", () => {
    show(read({ tasks: { kind: "missing" } }), lint(0, 0));
    expect(strip().textContent).toContain("sem tasks");
    expect(strip().textContent).toContain("falho");
    cleanup();

    show(read({ gate: { kind: "missing" } }), lint(0, 0));
    expect(strip().textContent).toContain("nenhum gate registrado");
    expect(strip().textContent).toContain("Próxima T8");
    cleanup();

    show(read({ gate: { kind: "empty" } }), lint(0, 0));
    expect(strip().textContent).toContain("nenhum gate registrado");
    cleanup();

    show(read({ gate: { kind: "unreadable", reason: "permissão negada" } }), lint(0, 0));
    const gate = screen.getByRole("button", { name: "gates.jsonl ilegível: permissão negada. Abrir o gates.jsonl" });
    expect(gate.textContent).toBe("gates ilegíveis");
    expect(tipOf(gate)).toBe("Gates ilegíveis: permissão negada");
    expect(strip().textContent).toContain("Próxima T8");
    cleanup();

    // MSG-04: what Quire refused comes as a code, and is said in words.
    show(read({ tasks: { kind: "unreadable", reason: "special_file" }, gate: { kind: "unreadable", reason: "special_file" } }), lint(0, 0));
    expect(screen.getByRole("button", { name: "gates.jsonl ilegível: arquivo especial, não lido. Abrir o gates.jsonl" })).toBeTruthy();
    expect(screen.getByRole("button", { name: /tasks\.md.*arquivo especial, não lido/ })).toBeTruthy();
    cleanup();

    show(read(), null, { code: "index_busy", message: "" });
    expect(strip().textContent).toContain("lint indisponível");
    expect(strip().textContent).toContain("Próxima T8");
    expect(strip().textContent).toContain("falho");
    // A failure is not an error count: it never takes the error colour.
    expect(strip().querySelector("[data-status-item=problems] .text-err")).toBeNull();
  });

  it("keeps long hashes short on screen and whole in the tooltip and the name (BAR-06, UX-08)", () => {
    show(read(), lint(0, 0));
    const gate = screen.getByRole("button", { name: /Último gate/ });
    expect(gate.getAttribute("aria-label")).toContain(HEAD);
    expect(tipOf(gate)).toContain(HEAD);
    // At most 9 characters on screen, at the end of the gate's one line, which an ellipsis cuts
    // from its end: the commit gives way before the outcome (T23).
    const hash = within(gate).getByText("0f3c2a9e…");
    expect(hash.closest(".truncate")).toBe(within(gate).getByText("Último gate", { exact: false }));
    expect(shortHead("abc1234")).toBe("abc1234");
    expect(shortHead("abc123456")).toBe("abc123456");
    expect(shortHead(HEAD)).toBe("0f3c2a9e…");
    // Items wrap as whole units and shrink inside, never cut at the edge.
    expect(strip().className).toContain("flex-wrap");
    // "next", the gate and the problems grow up to their natural width; the progress has a cap.
    for (const item of items()) expect(item.className).toContain(item.dataset["statusItem"] === "progress" ? "max-w-full" : "max-w-[max-content]");
    // The app's tooltip only.
    expect(strip().querySelector("[title]")).toBeNull();
  });
});

describe("spec header", () => {
  it("puts Histórico, Exportar and Citado por in a keyboard menu (BAR-05)", async () => {
    useExport.getState().close();
    useSpecStatus.setState({ instanceId: 9, status: read(), error: null });
    render(<SpecHeader detail={detail()} />);
    const more = screen.getByRole("button", { name: "Mais ações" });
    expect(tipOf(more)).toBe("Mais ações");
    expect(more.getAttribute("aria-haspopup")).toBe("menu");
    // None of them stays inline in the strip.
    expect(screen.queryByRole("button", { name: "Exportar a spec" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Ver o histórico da spec" })).toBeNull();

    fireEvent.keyDown(more, { key: "ArrowDown" });
    const menu = await screen.findByRole("menu", { name: "Ações da spec" });
    const entries = within(menu).getAllByRole("menuitem");
    expect(entries.map((e) => e.textContent)).toEqual(["Ver o histórico da spec", "Exportar a spec", "Specs que citam ACME-170"]);
    await waitFor(() => expect(document.activeElement).toBe(entries[0]));
    fireEvent.keyDown(entries[0]!, { key: "ArrowDown" });
    expect(document.activeElement).toBe(entries[1]);
    fireEvent.keyDown(menu, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(more);

    fireEvent.keyDown(more, { key: "ArrowUp" });
    const last = within(await screen.findByRole("menu")).getAllByRole("menuitem").at(-1)!;
    await waitFor(() => expect(document.activeElement).toBe(last));
    fireEvent.click(within(screen.getByRole("menu")).getByRole("menuitem", { name: "Exportar a spec" }));
    expect(useExport.getState().open).toBe(true);
    expect(screen.queryByRole("menu")).toBeNull();
    useExport.getState().close();
  });

  it("moves the metadata to a line that can be closed (BAR-05)", () => {
    useSpecStatus.setState({ instanceId: 9, status: read(), error: null });
    render(<SpecHeader detail={detail()} />);
    const toggle = screen.getByRole("button", { name: "Ocultar os metadados da spec" });
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    const meta = screen.getByRole("group", { name: "Metadados da spec" });
    expect(toggle.getAttribute("aria-controls")).toBe(meta.id);
    expect(meta.textContent).toContain("Em andamento");
    fireEvent.click(toggle);
    expect(screen.queryByRole("group", { name: "Metadados da spec" })).toBeNull();
    const closed = screen.getByRole("button", { name: "Mostrar os metadados da spec" });
    expect(closed.getAttribute("aria-expanded")).toBe("false");
  });

  it("wraps the actions inside the strip and ends a long one in an ellipsis, never cut (RL-05, BAR-06)", () => {
    useSpecStatus.setState({ instanceId: 9, status: read(), error: null });
    render(<SpecHeader detail={detail()} />);
    const more = screen.getByRole("button", { name: "Mais ações" });
    const copy = screen.getByRole("button", { name: "Copiar contexto da spec" });
    // Right before "···" (SKI-44).
    expect(copy.nextElementSibling?.contains(more)).toBe(true);
    const group = more.closest("div.ml-auto") as HTMLElement;
    expect(group.className).toContain("max-w-full");
    expect(group.className).toContain("flex-wrap");
    expect(group.className).not.toContain("flex-none");
    for (const button of within(group).getAllByRole("button")) {
      expect(tipOf(button)).toBeTruthy();
      // The text actions shrink to an ellipsis; "Copiar contexto da spec" and "···" are icons of
      // fixed size.
      if (button === copy) {
        expect(button.className).toContain("flex-none");
        expect(button.textContent).toBe("");
      } else if (button !== more) {
        expect(button.className).toContain("min-w-0");
        expect(button.querySelector(".truncate")).not.toBeNull();
      }
    }
  });
});

describe("spec header in a narrow strip (T16 review)", () => {
  // jsdom has no layout: the strip, its items and its actions get the widths of a real one.
  let stripWidth = 900;
  let itemWidth = 120;
  // The width the next task's title takes on screen: "next" is `itemWidth` plus this.
  let titleWidth = 0;
  const observers: ResizeObserverCallback[] = [];
  const widthOf = (el: Element): number => {
    if (el.matches("[data-next-title]")) return titleWidth;
    if (el.matches("[data-status-item=next]")) return itemWidth + titleWidth;
    if (el.matches("[data-status-item]")) return itemWidth;
    if (el.querySelector("[data-more-menu]")) return 28;
    if (el.querySelector("[data-seen-menu]")) return 70;
    if (el.matches("button[aria-expanded]")) return 85;
    return 0;
  };
  beforeEach(() => {
    stripWidth = 900;
    itemWidth = 120;
    titleWidth = 0;
    observers.length = 0;
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
      return this.hasAttribute("data-status-strip") ? stripWidth : 0;
    });
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      return { width: widthOf(this), height: 24, x: 0, y: 0, top: 0, left: 0, right: widthOf(this), bottom: 24, toJSON: () => null } as DOMRect;
    });
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(callback: ResizeObserverCallback) {
          observers.push(callback);
        }
        observe() {}
        disconnect() {}
      },
    );
  });
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });
  const resizeStrip = (width: number) =>
    act(() => {
      stripWidth = width;
      for (const callback of observers) callback([], {} as ResizeObserver);
    });

  it("keeps Visto and Metadados inline while they fit and moves them into ··· when they would wrap", async () => {
    useSpecStatus.setState({ instanceId: 9, status: read(), error: null });
    useProblems.setState({ instanceId: 9, report: lint(0, 0), error: null });
    render(<SpecHeader detail={detail()} />);
    // 4 items of 120 px and the actions (70 + 85 + 28 px) fit in 900 px.
    const seen = screen.getByRole("button", { name: "Visto: marcar esta spec ou o projeto" });
    expect(screen.getByRole("button", { name: "Ocultar os metadados da spec" })).toBeTruthy();

    // 600 px: they would go to a second line. The focus on "Visto" moves to "···".
    act(() => seen.focus());
    resizeStrip(600);
    expect(screen.queryByRole("button", { name: /Visto/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /metadados/ })).toBeNull();
    const more = screen.getByRole("button", { name: "Mais ações" });
    expect(document.activeElement).toBe(more);
    // The decision never feeds on itself: the same width keeps the same answer.
    resizeStrip(600);
    expect(screen.queryByRole("button", { name: /Visto/ })).toBeNull();

    // Exactly the room they need: back on the line.
    resizeStrip(663);
    expect(screen.getByRole("button", { name: "Visto: marcar esta spec ou o projeto" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Mais ações" })).toBe(more);

    // An item that grows when it loads takes the room: they go into "···" before the next frame.
    itemWidth = 140;
    act(() => useProblems.setState({ report: lint(1, 2) }));
    await waitFor(() => expect(screen.queryByRole("button", { name: /Visto/ })).toBeNull());
  });

  it("counts the items without the next task's title: the title gives way before Visto and Metadados fold (T16 review, round 2)", async () => {
    useSpecStatus.setState({ instanceId: 9, status: read(), error: null });
    useProblems.setState({ instanceId: 9, report: lint(0, 0), error: null });
    // The title takes 180 px on screen; without it, the 4 items and the actions need 663 px.
    titleWidth = 180;
    stripWidth = 663;
    render(<SpecHeader detail={detail()} />);
    expect(screen.getByRole("button", { name: "Visto: marcar esta spec ou o projeto" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Ocultar os metadados da spec" })).toBeTruthy();
    // A longer or shorter title (the next task changed) never moves the actions in or out of "···".
    titleWidth = 40;
    act(() => useSpecStatus.setState({ status: read({ tasks: { kind: "read", done: 7, total: 8, next: { id: "T8", title: "Medir", line: 40 } } }) }));
    resizeStrip(663);
    expect(screen.getByRole("button", { name: /Visto/ })).toBeTruthy();
    // They fold only when even the items without the title leave them no room.
    resizeStrip(662);
    expect(screen.queryByRole("button", { name: /Visto/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /metadados/ })).toBeNull();
    expect(screen.getByRole("button", { name: "Mais ações" })).toBeTruthy();
  });

  it("counts the gate and the problems with their whole text: they are cut only after Visto and Metadados fold (T23)", () => {
    // The gate's text is cut by 30 px on screen (its box 120 px, its text 30 px wider).
    let cut = 30;
    vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockImplementation(function (this: HTMLElement) {
      return this.closest("[data-status-item=gate]") && this.matches(".truncate") ? 100 + cut : 0;
    });
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
      if (this.hasAttribute("data-status-strip")) return stripWidth;
      return this.closest("[data-status-item=gate]") && this.matches(".truncate") ? 100 : 0;
    });
    useSpecStatus.setState({ instanceId: 9, status: read(), error: null });
    useProblems.setState({ instanceId: 9, report: lint(0, 0), error: null });
    // The 4 items and the actions need 663 px, plus the 30 px cut from the gate.
    stripWidth = 692;
    render(<SpecHeader detail={detail()} />);
    expect(screen.queryByRole("button", { name: /Visto/ })).toBeNull();
    resizeStrip(693);
    expect(screen.getByRole("button", { name: "Visto: marcar esta spec ou o projeto" })).toBeTruthy();
    // Whole again, the gate leaves the same room.
    cut = 0;
    resizeStrip(663);
    expect(screen.getByRole("button", { name: /Visto/ })).toBeTruthy();
  });

  it("puts the Visto actions and the metadata toggle in ··· with the same keyboard (T16 review)", async () => {
    const unmarkSpec = vi.fn(async () => undefined);
    useSeen.setState({ unmarkSpec, busy: false });
    stripWidth = 500;
    useSpecStatus.setState({ instanceId: 9, status: read(), error: null });
    useProblems.setState({ instanceId: 9, report: lint(0, 0), error: null });
    render(<SpecHeader detail={detail()} />);
    const more = screen.getByRole("button", { name: "Mais ações" });
    // The "Visto" bar gives the focus back to the button that holds "Visto" (SEEN-07).
    expect(more.hasAttribute("data-seen-menu")).toBe(true);
    fireEvent.keyDown(more, { key: "ArrowDown" });
    const menu = await screen.findByRole("menu", { name: "Ações da spec" });
    const entries = within(menu).getAllByRole("menuitem");
    await waitFor(() => expect(document.activeElement).toBe(entries[0]));
    fireEvent.keyDown(entries[0]!, { key: "End" });
    expect(document.activeElement?.textContent).toBe("Ocultar os metadados da spec");
    fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
    expect(document.activeElement?.textContent).toBe("Marcar tudo como vistoTodas as specs de acme_gateway, nesta cópia");
    fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
    fireEvent.click(document.activeElement!);
    expect(unmarkSpec).toHaveBeenCalledWith(9);
    expect(screen.queryByRole("menu")).toBeNull();

    // The metadata line, from the menu: it closes and the focus comes back to "···".
    fireEvent.click(more);
    fireEvent.click(within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Ocultar os metadados da spec" }));
    expect(screen.queryByRole("group", { name: "Metadados da spec" })).toBeNull();
    expect(document.activeElement).toBe(more);
    expect(useSpecStatus.getState().metaChoice).toBe(false);
  });

  it("starts the metadata line closed in a short window; the reader's choice wins (T16 review)", () => {
    const height = window.innerHeight;
    try {
      window.innerHeight = 467;
      useSpecStatus.setState({ instanceId: 9, status: read(), error: null });
      const view = render(<SpecHeader detail={detail()} />);
      expect(screen.queryByRole("group", { name: "Metadados da spec" })).toBeNull();
      const toggle = screen.getByRole("button", { name: "Mostrar os metadados da spec" });
      expect(toggle.getAttribute("aria-expanded")).toBe("false");
      fireEvent.click(toggle);
      expect(screen.getByRole("group", { name: "Metadados da spec" })).toBeTruthy();
      view.unmount();
      // Another spec in the same session keeps the choice.
      render(<SpecHeader detail={detail()} />);
      expect(screen.getByRole("group", { name: "Metadados da spec" })).toBeTruthy();
    } finally {
      window.innerHeight = height;
    }
  });
});
