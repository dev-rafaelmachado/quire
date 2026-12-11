// @vitest-environment jsdom
// Keyboard in the sidebar (B4b): KSB-01 to KSB-04.
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { InstanceSummary, ProjectSummary, SpecSummary } from "../../lib/ipc";
import { setLocale } from "../../lib/i18n";
import { tipOf } from "../../ui/tooltip.testing";
import { useProblems } from "../problems/store";
import { useNavigation } from "../navigation/store";
import { Sidebar } from "./Sidebar";
import { useWorkspace } from "./store";

function instance(id: number, title: string, progress: [number, number] | null): InstanceSummary {
  return {
    id,
    path: `/ws/acme/.specs/features/s${id}`,
    repoRoot: "/ws/acme",
    branch: "main",
    kind: "checkout",
    mtimeMs: 1,
    sameAsDefault: true,
    contentHash: "h",
    title,
    status: null,
    issueUrl: null,
    progress,
  };
}

function spec(id: number, key: string, title: string, progress: [number, number] | null): SpecSummary {
  return { id, folder: `${key.toLowerCase()}-folder`, issueKey: key, instances: [instance(id, `${key} — ${title}`, progress)], defaultIndex: 0, versionsBadge: null };
}

const s1 = spec(1, "ACME-101", "Tokens de serviço", [2, 4]);
const s2 = spec(2, "ACME-102", "Limite de taxa", [3, 3]);
const s3 = spec(3, "ACME-103", "Fila de eventos", null);
const s4 = spec(4, "ACME-201", "Faturas", [0, 2]);
const gateway: ProjectSummary = { id: 1, key: "/ws/acme_gateway/.git", name: "acme_gateway", alias: null, preset: "generic", suggestedPreset: null, gitWarning: null, specs: [s1, s2, s3] };
const billing: ProjectSummary = { id: 2, key: "/ws/acme_billing/.git", name: "acme_billing", alias: null, preset: "generic", suggestedPreset: null, gitWarning: null, specs: [s4] };

const focused = () => document.activeElement as HTMLElement;
const press = (key: string, el: Element = focused()) => fireEvent.keyDown(el, { key });
const specButton = (name: string) => screen.getByRole("button", { name: new RegExp(`^${name}`) });
const header = (name: string) => screen.getByRole("button", { name: new RegExp(`^(Recolher|Expandir) ${name}$`) });

beforeEach(() => {
  setLocale("pt-BR");
  useNavigation.setState({ back: [], forward: [] });
  useWorkspace.setState({
    projects: [gateway, billing],
    loaded: true,
    error: null,
    text: "",
    status: "all",
    collapsed: {},
    selectedSpecId: null,
    prefsOpen: false,
    highlight: null,
    config: null,
    scan: null,
  });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("sidebar keyboard (KSB-01)", () => {
  it("has a single tab stop in the list, on the open spec when there is one", () => {
    render(<Sidebar />);
    const items = [...document.querySelectorAll<HTMLElement>("[data-sidebar-item]")];
    expect(items).toHaveLength(6);
    expect(items.filter((el) => el.tabIndex === 0)).toEqual([header("acme_gateway")]);
    cleanup();
    useWorkspace.setState({ selectedSpecId: 2 });
    render(<Sidebar />);
    const stops = [...document.querySelectorAll<HTMLElement>("[data-sidebar-item]")].filter((el) => el.tabIndex === 0);
    expect(stops).toEqual([specButton("ACME-102")]);
  });

  it("moves with ↑/↓ through headers and specs, and Home/End go to the ends", () => {
    render(<Sidebar />);
    header("acme_gateway").focus();
    press("ArrowDown");
    expect(focused()).toBe(specButton("ACME-101"));
    press("ArrowDown");
    press("ArrowDown");
    press("ArrowDown");
    expect(focused()).toBe(header("acme_billing"));
    press("ArrowUp");
    expect(focused()).toBe(specButton("ACME-103"));
    press("End");
    expect(focused()).toBe(specButton("ACME-201"));
    // No wrap at the ends.
    press("ArrowDown");
    expect(focused()).toBe(specButton("ACME-201"));
    press("Home");
    expect(focused()).toBe(header("acme_gateway"));
    // The tab stop follows the focus.
    press("ArrowDown");
    expect(specButton("ACME-101").tabIndex).toBe(0);
    expect(header("acme_gateway").tabIndex).toBe(-1);
  });

  it("collapses with ← and expands with →; ← on a spec goes to its project, → on an open project to its first spec", () => {
    render(<Sidebar />);
    specButton("ACME-102").focus();
    press("ArrowLeft");
    expect(focused()).toBe(header("acme_gateway"));
    press("ArrowLeft");
    expect(useWorkspace.getState().collapsed).toEqual({ [gateway.key]: true });
    expect(screen.queryByText("Limite de taxa")).toBeNull();
    expect(focused()).toBe(header("acme_gateway"));
    expect(focused().getAttribute("aria-expanded")).toBe("false");
    // Collapsed, ↓ skips its specs.
    press("ArrowDown");
    expect(focused()).toBe(header("acme_billing"));
    press("ArrowUp");
    press("ArrowRight");
    expect(useWorkspace.getState().collapsed).toEqual({});
    expect(focused()).toBe(header("acme_gateway"));
    press("ArrowRight");
    expect(focused()).toBe(specButton("ACME-101"));
  });

  it("opens the focused spec with Enter, as a step of the history", () => {
    render(<Sidebar />);
    specButton("ACME-102").focus();
    press("Enter");
    expect(useWorkspace.getState().selectedSpecId).toBe(2);
    expect(useNavigation.getState().back).toHaveLength(1);
    expect(specButton("ACME-102").getAttribute("aria-current")).toBe("true");
  });

  it("acts only on the list: keys in the filter or elsewhere move nothing", () => {
    render(<Sidebar />);
    const filter = screen.getByLabelText("Filtrar specs");
    filter.focus();
    press("ArrowDown");
    press("End");
    press("Enter");
    expect(focused()).toBe(filter);
    fireEvent.keyDown(document.body, { key: "ArrowDown" });
    fireEvent.keyDown(window, { key: "ArrowLeft" });
    expect(focused()).toBe(filter);
    expect(useWorkspace.getState().collapsed).toEqual({});
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    // With a modifier the keys stay with the app's own shortcuts (Alt+← goes back).
    specButton("ACME-101").focus();
    fireEvent.keyDown(focused(), { key: "ArrowLeft", altKey: true });
    fireEvent.keyDown(focused(), { key: "ArrowDown", ctrlKey: true });
    expect(focused()).toBe(specButton("ACME-101"));
  });

  it("keeps 'Precisa de mim' and the filters ahead of the list in the tab order", () => {
    render(<Sidebar />);
    const order = [...document.querySelectorAll<HTMLElement>("button, input")].filter((el) => el.tabIndex === 0);
    expect(order[0]).toBe(screen.getByRole("button", { name: "Precisa de mim" }));
    expect(order[1]).toBe(screen.getByLabelText("Filtrar specs"));
    expect(order.indexOf(header("acme_gateway"))).toBeGreaterThan(order.indexOf(screen.getByLabelText("Filtrar specs")));
  });
});

describe("focused item removed by the watcher (KSB-02)", () => {
  const reload = (projects: ProjectSummary[]) => act(() => useWorkspace.setState({ projects }));

  it("goes to the next visible sibling, else the previous one", () => {
    render(<Sidebar />);
    specButton("ACME-102").focus();
    reload([{ ...gateway, specs: [s1, s3] }, billing]);
    expect(focused()).toBe(specButton("ACME-103"));
    reload([{ ...gateway, specs: [s1] }, billing]);
    expect(focused()).toBe(specButton("ACME-101"));
    expect(focused().tabIndex).toBe(0);
  });

  it("goes to the next project when the focused one disappears with its specs", () => {
    render(<Sidebar />);
    header("acme_gateway").focus();
    reload([billing]);
    expect(focused()).toBe(header("acme_billing"));
  });

  it("goes to the control of the empty list when nothing is left", () => {
    useWorkspace.setState({ text: "acme-201" });
    render(<Sidebar />);
    specButton("ACME-201").focus();
    reload([gateway, { ...billing, specs: [] }]);
    expect(screen.getByText("Nenhuma spec com esse filtro")).toBeTruthy();
    expect(focused()).toBe(screen.getByRole("button", { name: "Limpar filtro" }));
    cleanup();
    useWorkspace.setState({ text: "", projects: [billing] });
    render(<Sidebar />);
    header("acme_billing").focus();
    reload([]);
    expect(focused()).toBe(screen.getByRole("button", { name: "Abrir Preferências" }));
  });

  it("leaves the focus alone when it is somewhere else", () => {
    render(<Sidebar />);
    specButton("ACME-102").focus();
    const filter = screen.getByLabelText("Filtrar specs");
    filter.focus();
    reload([{ ...gateway, specs: [s1, s3] }, billing]);
    expect(focused()).toBe(filter);
  });
});

describe("filter with an empty list (KSB-03)", () => {
  it("says so and clears the text and state filters, with the focus back on the text filter", () => {
    useWorkspace.setState({ text: "zzz", status: "done" });
    render(<Sidebar />);
    expect(screen.getByText("Nenhuma spec com esse filtro")).toBeTruthy();
    expect(document.querySelectorAll("[data-sidebar-item]")).toHaveLength(0);
    const clear = screen.getByRole("button", { name: "Limpar filtro" });
    expect(clear.hasAttribute("title")).toBe(false);
    fireEvent.click(clear);
    expect(useWorkspace.getState().text).toBe("");
    expect(useWorkspace.getState().status).toBe("all");
    expect(screen.queryByText("Nenhuma spec com esse filtro")).toBeNull();
    expect(focused()).toBe(screen.getByLabelText("Filtrar specs"));
    expect(specButton("ACME-101")).toBeTruthy();
  });

  it("is in English too", () => {
    setLocale("en");
    useWorkspace.setState({ status: "done", text: "acme-101" });
    render(<Sidebar />);
    expect(screen.getByText("No spec with this filter")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Clear filter" })).toBeTruthy();
  });
});

describe("focus visible and announced (KSB-04)", () => {
  it("names each spec with key, title and state, and marks the open one with aria-current", () => {
    useWorkspace.setState({ selectedSpecId: 1 });
    render(<Sidebar />);
    const open = screen.getByRole("button", { name: "ACME-101 Tokens de serviço, Em andamento" });
    expect(open.getAttribute("aria-current")).toBe("true");
    expect(screen.getByRole("button", { name: "ACME-102 Limite de taxa, Concluído" }).getAttribute("aria-current")).toBeNull();
    expect(screen.getByRole("button", { name: "ACME-103 Fila de eventos, Sem tarefas" })).toBeTruthy();
    // The rest of the row (progress) is its description.
    expect(screen.getByRole("button", { name: "ACME-101 Tokens de serviço, Em andamento", description: /Progresso: 2 de 4 tarefas/ })).toBe(open);
  });

  it("describes the problems of a row, with the app tooltip on its badge", () => {
    useProblems.setState({ counts: { 1: { instanceId: 1, specId: 1, errors: 1, warnings: 0 } } });
    try {
      render(<Sidebar />);
      const row = screen.getByRole("button", { name: "ACME-101 Tokens de serviço, Em andamento", description: /1 erro e 0 avisos de estrutura/ });
      expect(tipOf(within(row).getByRole("img", { name: "1 erro e 0 avisos de estrutura" }))).toBe("1 erro e 0 avisos de estrutura");
    } finally {
      useProblems.setState({ counts: {} });
    }
  });

  it("names a spec without an issue key by its folder", () => {
    useWorkspace.setState({ projects: [{ ...billing, specs: [{ ...s4, issueKey: null, instances: [{ ...s4.instances[0]!, title: null }] }] }] });
    render(<Sidebar />);
    expect(screen.getByRole("button", { name: "acme-201-folder, Pendente" })).toBeTruthy();
  });

  it("scrolls the list, and only it, to bring the focused item into view", () => {
    const intoView = vi.spyOn(Element.prototype, "scrollIntoView");
    render(<Sidebar />);
    const list = document.querySelector<HTMLElement>("[data-sidebar-list]")!;
    // A 100 px list; each item 40 px tall, laid out from the list's top as it scrolls.
    Object.defineProperty(list, "clientHeight", { value: 100, configurable: true });
    vi.spyOn(list, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 272, 100));
    const items = [...document.querySelectorAll<HTMLElement>("[data-sidebar-item]")];
    items.forEach((el, i) => vi.spyOn(el, "getBoundingClientRect").mockImplementation(() => new DOMRect(0, i * 40 - list.scrollTop, 272, 40)));
    header("acme_gateway").focus();
    expect(list.scrollTop).toBe(0);
    press("End");
    // The last item (200 to 240) ends at the list's bottom.
    expect(list.scrollTop).toBe(140);
    press("ArrowUp");
    expect(list.scrollTop).toBe(140);
    press("Home");
    expect(list.scrollTop).toBe(0);
    expect(intoView).not.toHaveBeenCalled();
  });

  it("draws the focus ring inside the row, where the scrolling list does not clip it", () => {
    render(<Sidebar />);
    for (const el of document.querySelectorAll("[data-sidebar-item]")) expect(el.className).toContain("focus-visible:-outline-offset-2");
  });
});
