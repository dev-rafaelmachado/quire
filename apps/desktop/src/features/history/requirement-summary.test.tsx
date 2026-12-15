// @vitest-environment jsdom
// SKI-55 (DIF-01..DIF-07): the summary by requirement in the comparison of two copies, with a
// mocked IPC. What counts as a change is tested in the core (tests/reqdiff.rs).
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { InstanceSummary, RequirementChanges, RequirementDiff, RequirementItem } from "../../lib/ipc";

const inst = (id: number, branch: string | null): InstanceSummary => ({
  id,
  path: `/ws/acme_lab-${id}/.specs/features/acme-142-export-csv`,
  repoRoot: `/ws/acme_lab-${id}`,
  branch,
  kind: "worktree",
  mtimeMs: 1,
  sameAsDefault: false,
  contentHash: String(id),
  title: "ACME-142",
  status: null,
  issueUrl: null,
  progress: null,
});
const main = inst(10, "main");
const feat = inst(11, "feat/acme-142-csv");
const other = inst(12, "fix/csv");
const detached = inst(13, null);

let files: Record<number, Record<string, string>>;
let compare: (before: number, after: number) => RequirementDiff | Promise<RequirementDiff>;
const called: string[] = [];
const handlers: Record<string, (...a: never[]) => unknown> = {
  getSpec: (_spec: number, id: number) => ({ files: Object.keys(files[id] ?? {}).map((name) => ({ name, size: 1, mtimeMs: 1, primary: true })) }),
  readFile: (id: number, name: string) => ({ name, kind: "markdown", size: 1, text: files[id]?.[name] ?? null, large: false }),
  compareRequirements: (before: number, after: number) => compare(before, after),
};
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => (typeof e === "object" && e !== null && "code" in e ? e : { code: "x", message: String(e) }),
  commands: new Proxy(
    {},
    {
      get: (_, name: string) => async (...a: unknown[]) => {
        called.push(name);
        return (handlers[name] as ((...x: unknown[]) => unknown) | undefined)?.(...a) ?? null;
      },
    },
  ),
  events: new Proxy({}, { get: () => ({ listen: async () => () => undefined }) }),
}));
const goToPoint = vi.fn();
vi.mock("../../lib/diff/codemirror", () => ({
  createDiff: (parent: HTMLElement, _after: string, _before: string, label: string) => {
    parent.setAttribute("aria-label", label);
    return () => undefined;
  },
  goToPoint: (_host: HTMLElement, point: unknown) => goToPoint(point),
}));

const { CompareView } = await import("./CompareView");
const { useCompare } = await import("./compare");
const { setLocale } = await import("../../lib/i18n");

const at = (line: number) => ({ first: line, last: line });
const item = (id: string, text: string, before: number | null, after: number | null): RequirementItem => ({ id, text, before: before === null ? null : at(before), after: after === null ? null : at(after) });
const compared = (over: Partial<RequirementChanges>, afterBranch: string | null = "feat/acme-142-csv"): RequirementDiff => ({
  beforeBranch: "main",
  afterBranch,
  outcome: { kind: "compared", changes: { changed: [], added: [], removed: [], repeated: [], outsideChanged: false, specMd: "different", ...over } },
});
const FULL = compared({
  changed: [item("CSV-02", "QUANDO escolho o separador ENTÃO usa o escolhido", 6, 7), item("CSV-03", "QUANDO há cabeçalho ENTÃO vai na primeira linha", 8, 9)],
  added: [item("CSV-04", "QUANDO salvo ENTÃO o nome leva a data", null, 10)],
  removed: [item("CSV-05", "QUANDO exporto em XLSX ENTÃO gera a planilha", 12, null)],
  repeated: [{ id: "CSV-09", repeatedIn: ["after"], before: [at(14)], after: [at(15), at(21)] }],
  outsideChanged: true,
});

/** The comparison as "Escolher cópias" opens it. */
async function show(right = feat): Promise<HTMLElement> {
  render(<CompareView />);
  await act(async () => useCompare.getState().show(5, main, right));
  return screen.getByRole("region", { name: "Requisitos" });
}
const buttons = (region: HTMLElement) => within(region).getAllByRole("button");
const tabStops = (region: HTMLElement) => buttons(region).filter((b) => b.tabIndex === 0);

beforeEach(() => {
  files = {
    10: { "spec.md": "antes\n", "tasks.md": "- [ ] T1\n" },
    11: { "spec.md": "depois\n", "tasks.md": "- [x] T1\n" },
    12: { "spec.md": "outra\n" },
    13: { "spec.md": "outra\n" },
  };
  compare = () => FULL;
  called.length = 0;
  goToPoint.mockClear();
});
afterEach(() => {
  act(() => useCompare.getState().close());
  cleanup();
  act(() => setLocale("pt-BR"));
});

describe("summary by requirement", () => {
  it("lists changed, new and removed with their counts, above the files (DIF-01)", async () => {
    const region = await show();
    expect(within(region).getByText("2 alterados · 1 novo · 1 removido")).toBeTruthy();
    const group = (name: string) => within(within(region).getByRole("list", { name })).getAllByRole("button").map((b) => b.textContent);
    expect(group("Alterados")).toEqual(["CSV-02QUANDO escolho o separador ENTÃO usa o escolhido", "CSV-03QUANDO há cabeçalho ENTÃO vai na primeira linha"]);
    expect(group("Novos")).toEqual(["CSV-04QUANDO salvo ENTÃO o nome leva a data"]);
    expect(group("Removidos")).toEqual(["CSV-05QUANDO exporto em XLSX ENTÃO gera a planilha"]);
    const list = screen.getByRole("list", { name: "Arquivos das duas cópias" });
    expect(region.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // The two branches and the summary scroll together with the files.
    const scroller = list.closest(".overflow-y-auto");
    expect(scroller?.contains(region)).toBe(true);
    expect(scroller?.textContent).toContain("main");
    expect(scroller?.textContent).toContain("feat/acme-142-csv");
    expect(list.className).not.toContain("overflow");
  });

  it("only shows the groups and counts that have something", async () => {
    compare = () => compared({ added: [item("CSV-04", "novo", null, 10)] });
    const region = await show();
    expect(within(region).getByText("1 novo")).toBeTruthy();
    expect(within(region).getAllByRole("list")).toHaveLength(1);
  });

  it("names a repeated id and its copy, and does not count it (DIF-05)", async () => {
    const region = await show();
    const row = within(within(region).getByRole("list", { name: "Não comparados" })).getByRole("button");
    expect(row.textContent).toBe("CSV-09: id repetido em feat/acme-142-csv");
    fireEvent.click(row);
    await waitFor(() => expect(goToPoint).toHaveBeenLastCalledWith({ after: 21 }));
  });

  it("names both copies when the id repeats in both, and never says nothing changed", async () => {
    compare = () => compared({ repeated: [{ id: "CSV-09", repeatedIn: ["before", "after"], before: [at(1), at(2)], after: [at(3), at(4)] }] }, null);
    const region = await show(detached);
    expect(within(region).getByText("CSV-09: id repetido em main, HEAD destacada")).toBeTruthy();
    expect(within(region).getByText("Nenhum requisito comparado mudou.")).toBeTruthy();
    expect(region.textContent).not.toContain("Nenhum requisito mudou");
  });

  it("compares the pair chosen, in its order, and again when the pair changes", async () => {
    const pairs: number[][] = [];
    compare = (before, after) => {
      pairs.push([before, after]);
      return after === 12 ? compared({ removed: [item("CSV-01", "um", 3, null)] }, "fix/csv") : FULL;
    };
    await show();
    await act(async () => useCompare.getState().show(5, other, main));
    await act(async () => useCompare.getState().show(5, main, other));
    expect(pairs).toEqual([[10, 11], [12, 10], [10, 12]]);
    expect(within(screen.getByRole("region", { name: "Requisitos" })).getByText("1 removido")).toBeTruthy();
  });

  it("drops the answer of a pair that is no longer on screen", async () => {
    let late!: (d: RequirementDiff) => void;
    compare = (_b, after) => (after === 11 ? new Promise((r) => (late = r)) : compared({ added: [item("CSV-04", "novo", null, 1)] }));
    render(<CompareView />);
    await act(async () => void useCompare.getState().show(5, main, feat));
    expect(screen.getByText("Lendo os requisitos…")).toBeTruthy();
    // The files do not wait for the summary.
    await waitFor(() => expect(within(screen.getByRole("list", { name: "Arquivos das duas cópias" })).getAllByRole("button")).toHaveLength(2));
    await act(async () => useCompare.getState().show(5, main, other));
    await act(async () => late(FULL));
    expect(screen.getByText("1 novo")).toBeTruthy();
  });

  it("only reads (DIF-07)", async () => {
    const region = await show();
    for (const b of buttons(region)) fireEvent.click(b);
    expect(new Set(called)).toEqual(new Set(["getSpec", "readFile", "compareRequirements"]));
  });

  it("speaks English", async () => {
    await show();
    act(() => setLocale("en"));
    cleanup();
    render(<CompareView />);
    const region = screen.getByRole("region", { name: "Requirements" });
    expect(within(region).getByText("2 changed · 1 new · 1 removed")).toBeTruthy();
    expect(within(region).getByText("There are changes outside the requirements.")).toBeTruthy();
    expect(within(region).getByText("CSV-09: duplicate id in feat/acme-142-csv")).toBeTruthy();
  });
});

describe("going to the diff (DIF-03)", () => {
  it("opens spec.md at the item, keeps the focus on it and marks it", async () => {
    files[10]!["a.md"] = "1\n";
    files[11]!["a.md"] = "2\n";
    const region = await show();
    expect(await screen.findByLabelText("Diferenças em a.md")).toBeTruthy();
    const changed = within(region).getByRole("button", { name: /^CSV-03/ });
    changed.focus();
    fireEvent.click(changed);
    expect(await screen.findByLabelText("Diferenças em spec.md")).toBeTruthy();
    await waitFor(() => expect(goToPoint).toHaveBeenLastCalledWith({ after: 9 }));
    expect(changed.getAttribute("aria-current")).toBe("true");
    expect(document.activeElement).toBe(changed);
    // A removed one exists only before.
    const removed = within(region).getByRole("button", { name: /^CSV-05/ });
    fireEvent.click(removed);
    await waitFor(() => expect(goToPoint).toHaveBeenLastCalledWith({ before: 12 }));
    expect(buttons(region).filter((b) => b.getAttribute("aria-current") === "true")).toEqual([removed]);
  });

  it("goes back to the same item when asked again", async () => {
    const region = await show();
    const row = within(region).getByRole("button", { name: /^CSV-04/ });
    fireEvent.click(row);
    await waitFor(() => expect(goToPoint).toHaveBeenCalledTimes(1));
    fireEvent.click(row);
    await waitFor(() => expect(goToPoint).toHaveBeenCalledTimes(2));
  });

  it("is one Tab stop, with arrows, Home and End; Tab goes on to the files", async () => {
    const region = await show();
    const all = buttons(region);
    expect(all.map((b) => b.textContent?.slice(0, 6))).toEqual(["CSV-02", "CSV-03", "CSV-04", "CSV-05", "CSV-09", "Ver sp"]);
    expect(tabStops(region)).toEqual([all[0]]);
    const press = (key: string) => fireEvent.keyDown(document.activeElement as HTMLElement, { key });
    all[0]!.focus();
    press("ArrowDown");
    press("ArrowDown");
    expect(document.activeElement).toBe(all[2]);
    expect(tabStops(region)).toEqual([all[2]]);
    press("End");
    expect(document.activeElement).toBe(all[5]);
    press("Home");
    expect(document.activeElement).toBe(all[0]);
    // The arrows only move the focus: nothing was opened.
    expect(goToPoint).not.toHaveBeenCalled();
    expect(all.some((b) => b.hasAttribute("aria-current"))).toBe(false);
    for (const file of within(screen.getByRole("list", { name: "Arquivos das duas cópias" })).getAllByRole("button")) expect(file.tabIndex).toBe(0);
  });

  it("choosing a file leaves the item", async () => {
    const region = await show();
    fireEvent.click(within(region).getByRole("button", { name: /^CSV-04/ }));
    fireEvent.click(within(screen.getByRole("list", { name: "Arquivos das duas cópias" })).getByRole("button", { name: /tasks\.md/ }));
    expect(buttons(region).some((b) => b.hasAttribute("aria-current"))).toBe(false);
    expect(useCompare.getState().selected).toBe("tasks.md");
  });
});

describe("what is not in the lists (DIF-04, DIF-06)", () => {
  it.each<[string, Partial<RequirementChanges>, string, boolean]>([
    ["only the rest of spec.md changed", { outsideChanged: true }, "Nenhum requisito mudou.Há mudanças fora dos requisitos.Ver spec.md", true],
    ["only spaces or the order changed", { specMd: "layoutOnly" }, "Nenhum requisito mudou. O spec.md só difere em espaços, linhas em branco ou na ordem dos critérios.Ver spec.md", true],
    ["spec.md is the same", { specMd: "identical" }, "Nenhum requisito mudou. O spec.md é igual nas duas.", false],
  ])("%s", async (_, changes, text, opens) => {
    compare = () => compared(changes);
    const region = await show();
    expect(region.textContent).toBe(`Requisitos${text}`);
    // The other files may differ: the copies are never called equal.
    expect(region.textContent).not.toMatch(/cópias (são )?iguais/);
    if (!opens) return;
    act(() => useCompare.getState().select("tasks.md"));
    fireEvent.click(within(region).getByRole("button", { name: "Ver spec.md" }));
    expect(useCompare.getState().selected).toBe("spec.md");
  });

  it.each<[string, RequirementDiff["outcome"], string]>([
    ["missing", { kind: "notRead", unread: [{ side: "after", branch: "feat/acme-142-csv", problem: "missing" }] }, "Sem spec.md em feat/acme-142-csv: não há o que comparar por requisito."],
    ["unreadable", { kind: "notRead", unread: [{ side: "before", branch: "main", problem: "unreadable" }] }, "Não foi possível ler o spec.md em main."],
    ["outside", { kind: "notRead", unread: [{ side: "after", branch: null, problem: "outsideWorktree" }] }, "O spec.md em HEAD destacada aponta para fora da worktree e não foi lido."],
    [
      "both",
      { kind: "notRead", unread: [{ side: "before", branch: "main", problem: "missing" }, { side: "after", branch: "fix/csv", problem: "unreadable" }] },
      "Sem spec.md em main: não há o que comparar por requisito.Não foi possível ler o spec.md em fix/csv.",
    ],
    ["no ids", { kind: "noIds" }, "O spec.md não tem ids de requisito."],
  ])("says why it cannot compare (%s) and the line diff goes on", async (_, outcome, text) => {
    compare = () => ({ beforeBranch: "main", afterBranch: null, outcome });
    const region = await show();
    expect(region.textContent).toBe(`Requisitos${text}`);
    expect(within(region).queryByRole("button")).toBeNull();
    fireEvent.click(within(screen.getByRole("list", { name: "Arquivos das duas cópias" })).getByRole("button", { name: /tasks\.md/ }));
    expect(await screen.findByLabelText("Diferenças em tasks.md")).toBeTruthy();
  });

  it("a comparison that fails says so and the files stay", async () => {
    compare = () => Promise.reject({ code: "index_busy", message: "busy" });
    const region = await show();
    expect(region.textContent).not.toContain("Lendo");
    expect(region.textContent).not.toContain("Nenhum requisito");
    expect(region.querySelector("details, summary, span")).not.toBeNull();
    expect(within(screen.getByRole("list", { name: "Arquivos das duas cópias" })).getAllByRole("button")).toHaveLength(2);
  });
});
