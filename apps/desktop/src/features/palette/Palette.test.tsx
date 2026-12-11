// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { tipOf } from "../../ui/tooltip.testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ProjectSummary, SpecSummary } from "../../lib/ipc";

const search = vi.fn();
vi.mock("../../lib/ipc", () => ({
  asCmdError: (e: unknown) => e,
  commands: { search: (...a: unknown[]) => search(...a), getSpec: async () => null },
  events: {},
}));

const { Palette, usePaletteShortcut } = await import("./Palette");
const { usePalette } = await import("./store");
const { useWorkspace } = await import("../workspace/store");
const { useEditor } = await import("../editor/store");
const { useUnsaved } = await import("../unsaved/store");
const { useSearch } = await import("../search/store");
const { useTheme } = await import("../../app/theme");
const { useContent } = await import("./content");

const spec = (id: number, folder: string, key: string, title: string): SpecSummary => ({
  id,
  folder,
  issueKey: key,
  instances: [{ id: id * 10, path: "/p", repoRoot: "/r", branch: "main", kind: "checkout", mtimeMs: 1, sameAsDefault: true, contentHash: "h", title: `${key} — ${title}`, status: null, issueUrl: null, progress: null }],
  defaultIndex: 0,
  versionsBadge: null,
});
const projects: ProjectSummary[] = [
  { id: 1, key: "k", name: "acme_gateway", alias: null, preset: "exban", suggestedPreset: null, gitWarning: null, specs: [spec(1, "acme-142-service-tokens", "ACME-142", "Tokens de serviço"), spec(2, "acme-170-rate-limit", "ACME-170", "Limite de taxa por cliente")] },
];

function Harness() {
  usePaletteShortcut();
  return (
    <>
      <div contentEditable data-testid="editor" />
      <Palette />
    </>
  );
}

beforeEach(() => {
  search.mockReset();
  search.mockResolvedValue({ truncated: false, terms: [], groups: [] });
  useContent.getState().clear();
  usePalette.setState({ open: false, query: "", recent: [] });
  useWorkspace.setState({ projects, selectedSpecId: null, prefsOpen: false });
  useEditor.setState({ dirty: false, buffer: null, mode: "read" });
  useUnsaved.setState({ pending: null });
  useSearch.setState({ open: false, text: "", results: null, terms: [] });
});
afterEach(cleanup);

describe("command palette (CMD-01..05)", () => {
  it("Ctrl+K opens it from inside the editor, with the focus in the field", () => {
    render(<Harness />);
    const editor = screen.getByTestId("editor");
    editor.focus();
    fireEvent.keyDown(editor, { key: "k", ctrlKey: true });
    const input = screen.getByRole("combobox", { name: "Comando, spec ou / para buscar no conteúdo" });
    expect(document.activeElement).toBe(input);
    expect(screen.getByRole("dialog", { name: "Paleta de comandos" })).toBeTruthy();
    expect(input.getAttribute("aria-controls")).toBe("palette-list");
  });

  it("matches loosely and runs the choice by keyboard only", async () => {
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    const input = screen.getByRole("combobox");
    fireEvent.change(input, { target: { value: "ldt" } });
    const options = screen.getAllByRole("option");
    expect(options[0]?.textContent).toContain("ACME-170");
    expect(options[0]?.getAttribute("aria-selected")).toBe("true");
    expect(input.getAttribute("aria-activedescendant")).toBe("palette-opt-0");
    fireEvent.keyDown(input, { key: "Enter" });
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBe(2));
    expect(usePalette.getState().open).toBe(false);
  });

  it("arrows move, Esc closes, and recent items come first with an empty field", () => {
    usePalette.setState({ recent: ["theme"] });
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    const input = screen.getByRole("combobox");
    expect(screen.getAllByRole("option")[0]?.textContent).toContain("Alternar tema");
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(screen.getAllByRole("option")[1]?.getAttribute("aria-selected")).toBe("true");
    fireEvent.keyDown(input, { key: "ArrowUp" });
    const before = useTheme.getState().theme;
    fireEvent.keyDown(input, { key: "Enter" });
    expect(useTheme.getState().theme).not.toBe(before);
    act(() => usePalette.getState().setOpen(true));
    fireEvent.keyDown(screen.getByRole("combobox"), { key: "Escape" });
    expect(usePalette.getState().open).toBe(false);
  });

  it("searches the content after the slash, in the same panel (CMD-03)", async () => {
    search.mockResolvedValue({
      truncated: false,
      terms: ["integra"],
      groups: [{ specId: 1, folder: "acme-142-service-tokens", issueKey: "ACME-142", title: null, projectId: 1, project: "acme_gateway", hits: [{ instanceId: 10, file: "spec.md", heading: "Problema", line: 9, snippet: "\u0002integra\u0003ções", branch: null }] }],
    });
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "/integra" } });
    await waitFor(() => expect(search).toHaveBeenCalledWith(expect.objectContaining({ text: "integra" })));
    const group = await screen.findByRole("group", { name: "ACME-142 · Tokens de serviço · acme_gateway" });
    expect(group.textContent).toContain("spec.md · Problema");
    expect(screen.getByRole("listbox", { name: "Resultados da busca" })).toBeTruthy();
    fireEvent.keyDown(screen.getByRole("combobox"), { key: "Enter" });
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBe(1));
  });

  it("lists the way back to 'Precisa de mim' with its shortcut and runs it (A2b)", async () => {
    useWorkspace.setState({ selectedSpecId: 2, prefsOpen: false });
    useSearch.setState({ open: true });
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "precisa" } });
    const option = screen.getAllByRole("option")[0] as HTMLElement;
    expect(option.textContent).toContain("Ir para Precisa de mim");
    expect(option.textContent).toContain("Alt+Home");
    fireEvent.keyDown(screen.getByRole("combobox"), { key: "Enter" });
    await waitFor(() => expect(useWorkspace.getState().selectedSpecId).toBeNull());
    expect(useSearch.getState().open).toBe(false);
  });

  it("gives the title the room: a long project is cut first, in the middle, and read whole (RL-17)", async () => {
    const long = "lng-platform-observability-ingestion-monorepo";
    useWorkspace.setState({ projects: [{ ...projects[0]!, alias: long }] });
    search.mockResolvedValue({
      truncated: false,
      terms: ["integra"],
      groups: [{ specId: 1, folder: "acme-142-service-tokens", issueKey: "ACME-142", title: null, projectId: 1, project: long, hits: [{ instanceId: 10, file: "spec.md", heading: "Problema", line: 9, snippet: "\u0002integra\u0003ções", branch: null }] }],
    });
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "acme142" } });
    const option = screen.getAllByRole("option")[0] as HTMLElement;
    const title = within(option).getByText("ACME-142 Tokens de serviço");
    const place = option.querySelector<HTMLElement>("[data-place]") as HTMLElement;
    // The title grows and truncates; the project never takes more than 20 characters.
    expect(title.className.split(" ")).toEqual(expect.arrayContaining(["min-w-0", "flex-1", "truncate"]));
    expect(place.className.split(" ")).toContain("flex-none");
    const shown = place.querySelector("[aria-hidden=true]")?.textContent ?? "";
    expect(shown).toBe("lng-platfo…-monorepo");
    expect(Array.from(shown).length).toBeLessThanOrEqual(20);
    // The whole name: in the app's tooltip and in the option's accessible text.
    expect(tipOf(place)).toBe(long);
    expect(place.querySelector(".sr-only")?.textContent).toBe(long);
    expect(option.textContent).toContain(long);

    // A short name stays whole, with no tooltip of its own.
    useWorkspace.setState({ projects });
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "acme170" } });
    expect(screen.getAllByRole("option")[0]?.querySelector("[data-place]")).toBeNull();
    expect(screen.getAllByRole("option")[0]?.textContent).toContain("acme_gateway");

    // The heading of a group of snippets cuts the project the same way; its group names it whole.
    useWorkspace.setState({ projects: [{ ...projects[0]!, alias: long }] });
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "/integra" } });
    const group = await screen.findByRole("group", { name: `ACME-142 · Tokens de serviço · ${long}` });
    expect(group.querySelector("[data-place] [aria-hidden=true]")?.textContent).toBe("lng-platfo…-monorepo");
  });

  it("shows a spec's snippet group like its row: same icon, key in the same type", async () => {
    search.mockResolvedValue({
      truncated: false,
      terms: ["tokens"],
      groups: [{ specId: 1, folder: "acme-142-service-tokens", issueKey: "ACME-142", title: null, projectId: 1, project: "acme_gateway", hits: [{ instanceId: 10, file: "spec.md", heading: "Problema", line: 9, snippet: "\u0002tokens\u0003 de serviço", branch: null }] }],
    });
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "tokens" } });
    const group = await screen.findByRole("group", { name: "ACME-142 · Tokens de serviço · acme_gateway" });
    const heading = group.querySelector("[data-section-heading]") as HTMLElement;
    const row = screen.getAllByRole("option").find((o) => o.textContent?.includes("ACME-142 Tokens de serviço")) as HTMLElement;
    // Both lead with the document icon; the key is no longer a blue code chip in the heading.
    expect(heading.querySelector("svg")?.getAttribute("class")).toBe(row.querySelector("svg")?.getAttribute("class"));
    const key = within(heading).getByText("ACME-142");
    expect(key.className).not.toMatch(/font-code|text-acc/);
  });

  it("navigating with unsaved changes asks first (CMD-05)", () => {
    useEditor.setState({ dirty: true, buffer: { instanceId: 1, name: "spec.md", savedText: "", base: "1-a", format: { bom: false, eol: "lf", mixed: false, finalNewline: true }, readOnly: false, locked: null } });
    render(<Harness />);
    act(() => usePalette.getState().setOpen(true));
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "acme170" } });
    fireEvent.keyDown(screen.getByRole("combobox"), { key: "Enter" });
    expect(useWorkspace.getState().selectedSpecId).toBeNull();
    expect(useUnsaved.getState().pending).not.toBeNull();
  });
});
